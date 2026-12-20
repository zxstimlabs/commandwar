use std::fmt;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::links::{Route, Transmission, transmit};

use crate::data::{FormationId, Link};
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
                    Phase::Battle => events.push(self.send(side, unit, Message::Order(order))),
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
                    Phase::Battle => events.push(self.send(side, unit, Message::Form(formation))),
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

    /// The unit is `side`'s. Once the battle runs, its general may not know a
    /// block has left the field: the order goes, and is lost.
    fn check_own_unit(&self, side: SideId, unit: UnitId) -> Result<(), CommandError> {
        let u = self.units.get(unit.index()).ok_or(CommandError::UnknownUnit)?;
        if u.side != side {
            return Err(CommandError::NotYourUnit);
        }
        let known_gone = self.picture(side).own.get(&unit).is_some_and(|e| e.gone.is_some());
        if known_gone || (self.phase != Phase::Battle && !u.active()) {
            return Err(CommandError::UnitGone);
        }
        Ok(())
    }

    fn check_order(&self, side: SideId, order: &Order) -> Result<(), CommandError> {
        match *order {
            Order::Hold => Ok(()),
            Order::Move { to } if self.map.in_bounds(to) => Ok(()),
            Order::Move { .. } => Err(CommandError::OffMap),
            Order::Attack { target } => match self.picture(side).unit_of(target) {
                Some(t) if self.unit(t).active() => Ok(()),
                _ => Err(CommandError::BadTarget),
            },
        }
    }

    /// Sends a message from the general to a unit over the first of the unit's
    /// links that gets through.
    fn send(&mut self, side: SideId, unit: UnitId, message: Message) -> Event {
        let from = self.sides[side.index()].general;
        let era = self.era.clone();
        for &link in &self.unit_type(unit).link_ids.clone() {
            let route = self.route(side, from, unit, era.link(link));
            if let Transmission::Sent { secs, captured } = transmit(era.link(link), &route, &mut self.rng) {
                // He expects word back within twice the ride, and a little more.
                let expect_by = self.tick + secs * 2 + whole(self.era.rules.command.report_gap) + 30;
                self.pictures[side.index()].unacked.insert(unit, (self.tick, expect_by));
                self.couriers.push(Courier {
                    id: self.next_courier,
                    side,
                    unit,
                    message,
                    from,
                    sent: self.tick,
                    arrives: self.tick + secs,
                    link,
                    // Taken halfway along the road.
                    captured_at: captured.then_some(self.tick + secs / 2),
                });
                self.next_courier += 1;
                return Event::OrderSent { side, unit, eta: secs, link };
            }
        }
        Event::OrderNotSent { side, unit }
    }

    /// Measures a message's route between the general at `from` and `unit` for
    /// `link`: only what the link can be stopped by.
    pub(crate) fn route(&self, side: SideId, from: Vec2, unit: UnitId, link: &Link) -> Route {
        let to = self.unit(unit).pos;
        let command = &self.era.rules.command;
        let line_of_sight = link.needs_line_of_sight
            && self.map.line_of_sight(from, command.general_eye, to, self.unit_type(unit).eye_height);
        let enemies = || self.units.iter().filter(|u| u.side != side && u.fighting());
        let exposure = if link.capture_risk > Fx::ZERO && !link.instant {
            // Share of points along the road within reach of an enemy block.
            let near = command.capture_distance;
            let samples = (from.distance(to) / 100).floor_int().clamp(1, 32);
            let exposed = (0..=samples)
                .filter(|&k| {
                    let p = from.lerp(to, Fx::from_int(k) / samples);
                    enemies().any(|e| e.pos.distance_sq(p) <= near * near)
                })
                .count();
            Fx::from_int(exposed as i64) / (samples + 1)
        } else {
            Fx::ZERO
        };
        let jamming = if !link.instant {
            Fx::ZERO
        } else {
            enemies()
                .filter_map(|e| self.era.unit_type(e.kind).jammer.map(|j| (e.pos, j)))
                .filter(|(p, j)| p.distance_sq(from) <= j.radius * j.radius || p.distance_sq(to) <= j.radius * j.radius)
                .map(|(_, j)| j.power)
                .max()
                .unwrap_or(Fx::ZERO)
        };
        Route { distance: from.distance(to), line_of_sight, exposure, jamming }
    }
}

fn whole(secs: Fx) -> u32 {
    secs.round_int().clamp(0, i64::from(u32::MAX / 4)) as u32
}
