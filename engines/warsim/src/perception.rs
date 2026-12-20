//! What one side knows: its own army in full and its picture of the enemy.
//! WarBrain, the AI engine, works from this alone, so it plays under the same fog
//! of war as a human.

use cw_math::{Fx, Vec2};
use warcomputer::MoraleState;
use warcomputer::cohesion::Cohesion;

use crate::data::{Era, FormationId, Rect, UnitTypeId};
use crate::map::Map;
use crate::picture::ContactId;
use crate::world::{Order, Phase, SideId, UnitId, World};

#[derive(Clone, Debug)]
pub struct OwnUnit {
    pub id: UnitId,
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
    /// A courier is riding to this unit with a new order.
    pub order_pending: bool,
    pub in_melee: bool,
    /// Missiles left per man; `None` when unlimited.
    pub ammo: Option<Fx>,
}

/// An enemy contact as the side last saw it.
#[derive(Clone, Debug)]
pub struct SeenEnemy {
    pub id: ContactId,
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
    /// The tick it was last seen.
    pub seen: u32,
    /// Seen this moment.
    pub in_sight: bool,
    /// Unconfirmed for so long it may be anywhere.
    pub lost: bool,
}

#[derive(Clone, Debug)]
pub struct Perception<'a> {
    pub side: SideId,
    pub tick: u32,
    pub phase: Phase,
    pub era: &'a Era,
    /// The terrain is common knowledge (the general has a map).
    pub map: &'a Map,
    pub general: Vec2,
    pub own_zone: Rect,
    /// The scenario's hint for how eagerly to attack, 0..1.
    pub aggression: Option<Fx>,
    /// Where each enemy side deployed. Known before the battle starts.
    pub enemy_zones: Vec<Rect>,
    pub own: Vec<OwnUnit>,
    /// Every enemy contact the side has, lost ones included. Blocks that have
    /// left the battle are gone from it: everyone sees an army melt away.
    pub enemies: Vec<SeenEnemy>,
    /// The battle's weather, ground and light, for modifiers.
    pub conditions: &'a [String],
}

impl World {
    pub fn perceive(&self, side: SideId) -> Perception<'_> {
        let s = self.side(side);
        let own = self
            .units
            .iter()
            .filter(|u| u.side == side && u.active())
            .map(|u| OwnUnit {
                id: u.id,
                kind: u.kind,
                pos: u.pos,
                facing: u.facing,
                elevation: self.map.height_at(u.pos),
                men: u.men,
                start_men: u.start_men,
                morale: u.morale,
                state: u.state,
                cohesion: u.cohesion,
                order: u.order,
                formation: u.formation,
                order_pending: self.pending_orders(u.id).next().is_some(),
                in_melee: u.melee_with.is_some(),
                ammo: u.ammo,
            })
            .collect();
        let enemies = self
            .picture(side)
            .contacts
            .iter()
            .filter(|c| self.unit(c.unit).active())
            .map(|c| SeenEnemy {
                id: c.id,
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
                in_sight: self.unit(c.unit).seen_by(side),
                lost: c.lost_at(self.tick, self),
            })
            .collect();
        Perception {
            side,
            tick: self.tick,
            phase: self.phase,
            era: &self.era,
            map: &self.map,
            general: s.general,
            own_zone: s.deploy_zone,
            aggression: s.aggression,
            enemy_zones: self.sides.iter().filter(|o| o.id != side).map(|o| o.deploy_zone).collect(),
            own,
            enemies,
            conditions: &self.conditions,
        }
    }
}
