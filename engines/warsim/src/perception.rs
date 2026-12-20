//! What one side knows: its own army in full and only the enemies it can see.
//! WarBrain, the AI engine, works from this alone, so it plays under the same fog of war as
//! a human.

use cw_math::{Fx, Vec2};
use warcomputer::MoraleState;
use warcomputer::cohesion::Cohesion;

use crate::data::{Era, FormationId, Rect, UnitTypeId};
use crate::map::Map;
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

#[derive(Clone, Debug)]
pub struct SeenEnemy {
    pub id: UnitId,
    pub kind: UnitTypeId,
    pub pos: Vec2,
    pub facing: Vec2,
    pub elevation: Fx,
    pub men: u32,
    pub state: MoraleState,
    /// How it stands: plain to see.
    pub formation: Option<FormationId>,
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
    pub enemies: Vec<SeenEnemy>,
    /// The battle's weather, ground and light, for modifiers.
    pub conditions: &'a [String],
    /// Enemy units that have left the battle. Common knowledge: everyone sees an
    /// army melt away.
    pub departed: Vec<UnitId>,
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
            .units
            .iter()
            .filter(|u| u.side != side && u.active() && u.seen_by(side))
            .map(|u| SeenEnemy {
                id: u.id,
                kind: u.kind,
                pos: u.pos,
                facing: u.facing,
                elevation: self.map.height_at(u.pos),
                men: u.men,
                state: u.state,
                formation: u.formation,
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
            departed: self.units.iter().filter(|u| u.side != side && !u.active()).map(|u| u.id).collect(),
        }
    }
}
