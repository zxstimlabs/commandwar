//! What a general or one of his commanders knows: his picture of his own army
//! and of the enemy. WarBrain, the AI engine, works from this alone, so it plays
//! under the same fog of war as a human.

use cw_math::{Fx, Vec2};
use warcomputer::MoraleState;
use warcomputer::cohesion::Cohesion;
use warcomputer::weather::GroundNow;

use crate::data::{Era, FormationId, Rect, UnitTypeId};
use crate::directive::Directive;
use crate::drill::DrillStatus;
use crate::map::Map;
use crate::picture::{ContactId, Source};
use crate::world::{LeaderId, Order, Phase, Post, SideId, UnitId, World};

/// One of the side's blocks, as last heard or seen.
#[derive(Clone, Debug)]
pub struct OwnUnit {
    pub id: UnitId,
    /// The command it was in; `None` for the general's own.
    pub leader: Option<LeaderId>,
    pub kind: UnitTypeId,
    pub pos: Vec2,
    pub facing: Vec2,
    pub elevation: Fx,
    pub men: u32,
    pub start_men: u32,
    pub morale: Fx,
    pub state: MoraleState,
    pub cohesion: Cohesion,
    pub order: Order,
    pub formation: Option<FormationId>,
    /// An order from this perception's holder has not yet been acknowledged, and
    /// is not yet overdue.
    pub order_pending: bool,
    pub in_melee: bool,
    /// Missiles left per man; `None` when unlimited.
    pub ammo: Option<Fx>,
    /// Its drill: none, armed, or fired.
    pub drill: DrillStatus,
    /// The tick all this was true.
    pub seen: u32,
}

/// An enemy contact as the side last saw it: one block, or a group not told
/// apart.
#[derive(Clone, Debug)]
pub struct SeenEnemy {
    pub id: ContactId,
    /// A group: how many blocks it seems to hold. `None` for one block, which
    /// alone can be attacked.
    pub blocks: Option<(u32, u32)>,
    /// The type it is taken for, and how sure the observer was.
    pub kind: UnitTypeId,
    pub confidence: Fx,
    /// Where it was judged to stand, give or take `error` metres now: the error
    /// grows while it goes unconfirmed.
    pub pos: Vec2,
    pub error: Fx,
    pub facing: Vec2,
    pub elevation: Fx,
    /// Its judged strength: the middle of `men_low..=men_high`.
    pub men: u32,
    pub men_low: u32,
    pub men_high: u32,
    pub state: MoraleState,
    /// How it stands: plain to see.
    pub formation: Option<FormationId>,
    /// The tick it was last seen, and how old that news already was when the
    /// battle began (a briefing's age, in seconds).
    pub seen: u32,
    pub before: u32,
    /// Where its latest news came from, and the tick that reached the holder.
    pub source: Source,
    pub arrived: u32,
    /// The group it was told apart from, or split away from.
    pub from: Option<ContactId>,
    /// Seen this moment.
    pub in_sight: bool,
    /// Unconfirmed for so long it may be anywhere.
    pub lost: bool,
}

/// One of the side's commanders, as last heard or seen.
#[derive(Clone, Debug)]
pub struct KnownLeader {
    pub id: LeaderId,
    pub name: String,
    /// The commander above him; `None` when he answers to the general.
    pub superior: Option<LeaderId>,
    pub pos: Vec2,
    /// The directive he was carrying out, and how many were waiting for triggers.
    pub directive: Option<Directive>,
    pub waiting: u8,
    pub seen: u32,
    /// A directive from this perception's holder is unacknowledged and not yet
    /// overdue.
    pub directive_pending: bool,
}

#[derive(Clone, Debug)]
pub struct Perception<'a> {
    pub side: SideId,
    /// The commander this is for; `None` for the general.
    pub me: Option<LeaderId>,
    pub tick: u32,
    pub phase: Phase,
    pub era: &'a Era,
    /// The terrain is common knowledge (the general has a map).
    pub map: &'a Map,
    /// Where the holder stands: the general, or the commander.
    pub at: Vec2,
    /// A commander's directive; `None` for the general, or a commander without one.
    pub directive: Option<Directive>,
    /// The side's commanders, the holder among them.
    pub leaders: Vec<KnownLeader>,
    pub own_zone: Rect,
    /// The scenario's hint for how eagerly to attack, 0..1.
    pub aggression: Option<Fx>,
    /// Where each enemy side deployed. Known before the battle starts.
    pub enemy_zones: Vec<Rect>,
    pub own: Vec<OwnUnit>,
    /// Every enemy contact the side has, lost ones included. Blocks that have
    /// left the battle are gone from it: everyone sees an army melt away. Only
    /// a single block can be attacked; a group must be told apart first.
    pub enemies: Vec<SeenEnemy>,
    /// The battle's conditions, the weather's among them, for modifiers. Anyone
    /// can look at the sky.
    pub conditions: &'a [String],
    /// What lies on the ground, for modifiers.
    pub ground: GroundNow<'a>,
}

impl World {
    /// What `side`'s general knows.
    pub fn perceive(&self, side: SideId) -> Perception<'_> {
        self.perceive_as(Post::General(side))
    }

    /// What a general or commander knows.
    pub fn perceive_as(&self, post: Post) -> Perception<'_> {
        let side = self.side_of(post);
        let s = self.side(side);
        let picture = self.picture_of(post);
        let me = match post {
            Post::Leader(l) => Some(l),
            _ => None,
        };
        let own = picture
            .own
            .iter()
            .filter(|(_, e)| e.gone.is_none())
            .map(|(&id, e)| OwnUnit {
                id,
                leader: e.leader,
                kind: self.unit(id).kind,
                pos: e.pos,
                facing: e.facing,
                elevation: self.map.height_at(e.pos),
                men: e.men,
                start_men: self.unit(id).start_men,
                morale: e.morale,
                state: e.state,
                cohesion: e.cohesion,
                order: picture.order_of(e),
                formation: e.formation,
                order_pending: picture.awaiting(Post::Unit(id), self.tick),
                in_melee: e.in_melee,
                ammo: e.ammo,
                drill: e.drill,
                seen: e.seen,
            })
            .collect();
        let leaders = picture
            .leaders
            .iter()
            .map(|(&id, e)| KnownLeader {
                id,
                name: self.leader(id).name.clone(),
                superior: self.leader(id).superior,
                pos: e.pos,
                directive: e.directive,
                waiting: e.waiting,
                seen: e.seen,
                directive_pending: picture.awaiting(Post::Leader(id), self.tick),
            })
            .collect();
        let enemies = picture
            .contacts
            .iter()
            .filter(|c| !c.ended && c.units.iter().any(|&u| self.unit(u).active()))
            .map(|c| SeenEnemy {
                id: c.id,
                blocks: c.blocks,
                kind: c.kind,
                confidence: c.confidence,
                pos: c.pos,
                error: c.error_at(self.tick, self),
                facing: c.facing,
                elevation: self.map.height_at(c.pos),
                men: c.men(),
                men_low: c.men_low,
                men_high: c.men_high,
                state: c.state,
                formation: c.formation,
                seen: c.seen,
                before: c.before,
                source: c.source,
                arrived: c.arrived,
                from: c.from,
                in_sight: c.units.iter().any(|&u| self.unit(u).seen_by(side)),
                lost: c.lost_at(self.tick, self),
            })
            .collect();
        Perception {
            side,
            me,
            tick: self.tick,
            phase: self.phase,
            era: &self.era,
            map: &self.map,
            at: self.pos_of(post),
            directive: me.and_then(|l| self.leader(l).directive),
            leaders,
            own_zone: s.deploy_zone,
            aggression: s.aggression,
            enemy_zones: self.sides.iter().filter(|o| o.id != side).map(|o| o.deploy_zone).collect(),
            own,
            enemies,
            conditions: &self.conditions_now,
            ground: self.ground_now(),
        }
    }
}
