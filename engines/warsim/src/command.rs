use std::fmt;

use cw_math::Vec2;
use serde::{Deserialize, Serialize};

use crate::data::FormationId;
use crate::event::Event;
use crate::world::{Courier, Message, Order, Phase, SideId, UnitId, World};

/// Everything a commander can do. Human players and the AI issue the same
/// commands, so the AI has no powers a player lacks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Command {
    /// Before the battle the order takes effect at once (the opening plan). During
    /// the battle a courier rides it from the general to the unit.
    Order { unit: UnitId, order: Order },
    /// Take up one of the formations the unit's type knows, then carry on with its
    /// order. Like an order, it rides by courier once the battle has started.
    Form { unit: UnitId, formation: FormationId },
    /// Place a unit inside the deployment zone. Deployment only.
    Deploy {
        unit: UnitId,
        pos: Vec2,
        #[cfg_attr(feature = "ts", ts(optional))]
        facing: Option<Vec2>,
    },
    /// Move the general. Instant during deployment (inside the zone); during the
    /// battle the general rides there.
    MoveGeneral { to: Vec2 },
    /// This side has finished deploying. The battle starts when every side is ready.
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandError {
    UnknownUnit,
    NotYourUnit,
    UnitGone,
    WrongPhase,
    OutsideDeployZone,
    OffMap,
    BadTarget,
    /// The unit's type doesn't know that formation.
    UnknownFormation,
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CommandError::UnknownUnit => "no such unit",
            CommandError::NotYourUnit => "that unit belongs to another side",
            CommandError::UnitGone => "that unit has left the battle",
            CommandError::WrongPhase => "not possible in this phase of the battle",
            CommandError::OutsideDeployZone => "must be inside your deployment zone",
            CommandError::OffMap => "that point is off the map",
            CommandError::BadTarget => "invalid target",
            CommandError::UnknownFormation => "that unit can't take up that formation",
        })
    }
}

impl std::error::Error for CommandError {}

impl World {
    /// Applies a command from `side` at the current tick. The host decides which side
    /// a command comes from (the local player, an AI, a network peer).
    pub fn apply(&mut self, side: SideId, cmd: &Command) -> Result<Vec<Event>, CommandError> {
        if side.index() >= self.sides.len() {
            return Err(CommandError::BadTarget);
        }
        let mut events = Vec::new();
        match *cmd {
            Command::Order { unit, order } => {
                self.check_own_unit(side, unit)?;
                self.check_order(side, &order)?;
                match self.phase {
                    Phase::Deployment => self.units[unit.index()].order = order,
                    Phase::Battle => {
                        let eta = self.send_courier(side, unit, Message::Order(order));
                        events.push(Event::OrderSent { side, unit, eta });
                    }
                    Phase::Ended { .. } => return Err(CommandError::WrongPhase),
                }
            }
            Command::Form { unit, formation } => {
                self.check_own_unit(side, unit)?;
                if !self.unit_type(unit).formation_ids.contains(&formation) {
                    return Err(CommandError::UnknownFormation);
                }
                match self.phase {
                    Phase::Deployment => self.units[unit.index()].formation = Some(formation),
                    Phase::Battle => {
                        let eta = self.send_courier(side, unit, Message::Form(formation));
                        events.push(Event::OrderSent { side, unit, eta });
                    }
                    Phase::Ended { .. } => return Err(CommandError::WrongPhase),
                }
            }
            Command::Deploy { unit, pos, facing } => {
                if self.phase != Phase::Deployment {
                    return Err(CommandError::WrongPhase);
                }
                self.check_own_unit(side, unit)?;
                if !self.sides[side.index()].deploy_zone.contains(pos) {
                    return Err(CommandError::OutsideDeployZone);
                }
                let u = &mut self.units[unit.index()];
                u.pos = pos;
                if let Some(f) = facing {
                    let f = f.normalize_or_zero();
                    if f != Vec2::ZERO {
                        u.facing = f;
                    }
                }
                self.update_spotting();
            }
            Command::MoveGeneral { to } => match self.phase {
                Phase::Deployment => {
                    let s = &mut self.sides[side.index()];
                    if !s.deploy_zone.contains(to) {
                        return Err(CommandError::OutsideDeployZone);
                    }
                    s.general = to;
                    self.update_spotting();
                }
                Phase::Battle => {
                    if !self.map.in_bounds(to) {
                        return Err(CommandError::OffMap);
                    }
                    self.sides[side.index()].general_target = Some(to);
                }
                Phase::Ended { .. } => return Err(CommandError::WrongPhase),
            },
            Command::Ready => {
                if self.phase != Phase::Deployment {
                    return Err(CommandError::WrongPhase);
                }
                if !self.sides[side.index()].ready {
                    self.sides[side.index()].ready = true;
                    events.push(Event::SideReady { side });
                }
                if self.sides.iter().all(|s| s.ready) {
                    self.phase = Phase::Battle;
                    self.update_spotting();
                    events.push(Event::BattleStarted);
                }
            }
        }
        Ok(events)
    }

    fn check_own_unit(&self, side: SideId, unit: UnitId) -> Result<(), CommandError> {
        let u = self.units.get(unit.index()).ok_or(CommandError::UnknownUnit)?;
        if u.side != side {
            return Err(CommandError::NotYourUnit);
        }
        if !u.active() {
            return Err(CommandError::UnitGone);
        }
        Ok(())
    }

    fn check_order(&self, side: SideId, order: &Order) -> Result<(), CommandError> {
        match *order {
            Order::Hold => Ok(()),
            Order::Move { to } if self.map.in_bounds(to) => Ok(()),
            Order::Move { .. } => Err(CommandError::OffMap),
            Order::Attack { target } => match self.units.get(target.index()) {
                Some(t) if t.side != side && t.active() => Ok(()),
                _ => Err(CommandError::BadTarget),
            },
        }
    }

    /// Dispatches a courier and returns its travel time in seconds.
    fn send_courier(&mut self, side: SideId, unit: UnitId, message: Message) -> u32 {
        let from = self.sides[side.index()].general;
        let dist = from.distance(self.units[unit.index()].pos);
        let secs = warcomputer::command::courier_secs(dist, &self.era.rules.command);
        self.couriers.push(Courier {
            id: self.next_courier,
            side,
            unit,
            message,
            from,
            sent: self.tick,
            arrives: self.tick + secs,
        });
        self.next_courier += 1;
        secs
    }
}
