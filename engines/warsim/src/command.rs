use std::fmt;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::links::{Route, Transmission, transmit};
use warcomputer::weather::signal_reach;

use crate::data::{FormationId, Link, LinkId, SignalId};
use crate::directive::{Directive, Trigger};
use crate::drill::Drill;
use crate::event::Event;
use crate::world::{Courier, LeaderId, Message, Order, Phase, Post, SideId, UnitId, World};

/// Everything a general or commander can do. Human players and the AI issue the
/// same commands, so the AI has no powers a player lacks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Command {
    /// Before the battle the order takes effect at once (the opening plan). During
    /// the battle a messenger carries it to the unit. A block in a command obeys
    /// anyone above it in the chain; an order from above its own commander takes
    /// it out of his hands until it is handed back (`Attach`).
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
    /// Move the general, or from a commander, the commander himself. Instant
    /// during deployment (inside the zone); during the battle he rides there.
    MoveGeneral { to: Vec2 },
    /// This side has finished deploying. The battle starts when every side is ready.
    Ready,
    /// A directive to a commander below the sender. Before the battle it takes
    /// effect at once; during it, a messenger carries it.
    Direct { leader: LeaderId, directive: Directive },
    /// Give a signal: every commander below the sender within reach of the
    /// signal's link hears it.
    Signal { signal: SignalId },
    /// Arm a block with a drill, or with `None` disarm it. Before the battle it
    /// takes effect at once; during it a messenger carries it. A drill outlasts
    /// new orders until it fires, which it does once, on what the block sees.
    Drill {
        unit: UnitId,
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        drill: Option<Drill>,
    },
    /// Put a block under a commander, or with `None`, under the general himself.
    /// The general only. During the battle it is a message to the block.
    Attach {
        unit: UnitId,
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        leader: Option<LeaderId>,
    },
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
    /// Only someone above in the chain of command can do that.
    NotUnderYou,
    /// No such signal, or no such commander.
    Unknown,
    /// An attack on a group not yet told apart into blocks.
    NotResolved,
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
            CommandError::NotUnderYou => "only someone above it in the chain of command can do that",
            CommandError::Unknown => "no such signal or commander",
            CommandError::NotResolved => "that is a group not yet told apart: close in to tell its blocks apart",
        })
    }
}

impl std::error::Error for CommandError {}

impl World {
    /// Applies a command from `side`'s general at the current tick. The host
    /// decides which side a command comes from (the local player, an AI, a
    /// network peer).
    pub fn apply(&mut self, side: SideId, cmd: &Command) -> Result<Vec<Event>, CommandError> {
        if side.index() >= self.sides.len() {
            return Err(CommandError::BadTarget);
        }
        self.apply_as(Post::General(side), cmd)
    }

    /// Applies a command from a general or one of his commanders.
    pub fn apply_as(&mut self, by: Post, cmd: &Command) -> Result<Vec<Event>, CommandError> {
        let leader = match by {
            Post::General(s) if s.index() < self.sides.len() => None,
            Post::Leader(l) if l.index() < self.leaders.len() => Some(l),
            _ => return Err(CommandError::BadTarget),
        };
        let side = self.side_of(by);
        let mut events = Vec::new();
        match *cmd {
            Command::Order { unit, order } => {
                self.check_under(by, unit)?;
                self.check_order(by, &order)?;
                let order = unit_facing(order);
                match self.phase {
                    Phase::Deployment => {
                        let u = &mut self.units[unit.index()];
                        u.order = order;
                        u.order_by = by;
                    }
                    Phase::Battle => {
                        let links = self.unit_type(unit).link_ids.clone();
                        events.push(match self.send(by, Post::Unit(unit), Message::Order(order), &links) {
                            Some((eta, link)) => Event::OrderSent { side, unit, eta, link, by: leader },
                            None => Event::OrderNotSent { side, unit, by: leader },
                        });
                    }
                    Phase::Ended { .. } => return Err(CommandError::WrongPhase),
                }
            }
            Command::Form { unit, formation } => {
                self.check_under(by, unit)?;
                if !self.unit_type(unit).formation_ids.contains(&formation) {
                    return Err(CommandError::UnknownFormation);
                }
                match self.phase {
                    Phase::Deployment => self.units[unit.index()].formation = Some(formation),
                    Phase::Battle => {
                        let links = self.unit_type(unit).link_ids.clone();
                        events.push(match self.send(by, Post::Unit(unit), Message::Form(formation), &links) {
                            Some((eta, link)) => Event::OrderSent { side, unit, eta, link, by: leader },
                            None => Event::OrderNotSent { side, unit, by: leader },
                        });
                    }
                    Phase::Ended { .. } => return Err(CommandError::WrongPhase),
                }
            }
            Command::Deploy { unit, pos, facing } => {
                if self.phase != Phase::Deployment {
                    return Err(CommandError::WrongPhase);
                }
                if leader.is_some() {
                    return Err(CommandError::NotUnderYou);
                }
                self.check_under(by, unit)?;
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
                    if !self.sides[side.index()].deploy_zone.contains(to) {
                        return Err(CommandError::OutsideDeployZone);
                    }
                    match leader {
                        None => self.sides[side.index()].general = to,
                        Some(l) => self.leaders[l.index()].pos = to,
                    }
                    self.update_spotting();
                }
                Phase::Battle => {
                    if !self.map.in_bounds(to) {
                        return Err(CommandError::OffMap);
                    }
                    match leader {
                        None => self.sides[side.index()].general_target = Some(to),
                        Some(l) => self.leaders[l.index()].riding_to = Some(to),
                    }
                }
                Phase::Ended { .. } => return Err(CommandError::WrongPhase),
            },
            Command::Ready => {
                if self.phase != Phase::Deployment {
                    return Err(CommandError::WrongPhase);
                }
                if leader.is_some() {
                    return Err(CommandError::NotUnderYou);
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
            Command::Direct { leader: to, directive } => {
                if to.index() >= self.leaders.len() {
                    return Err(CommandError::Unknown);
                }
                if !self.commands(by, Post::Leader(to)) {
                    return Err(CommandError::NotUnderYou);
                }
                self.check_directive(&directive)?;
                match self.phase {
                    Phase::Deployment => {
                        self.take_directive(to, directive, self.tick);
                        // His acknowledgement is that he was there when it was given.
                        self.leaders[to.index()].ack_due = None;
                        self.fire_triggers(&mut Vec::new());
                        let entry = self.leader_snapshot(to);
                        self.learn_leader(by, to, entry);
                    }
                    Phase::Battle => {
                        let links = self.era.command_links.clone();
                        events.push(match self.send(by, Post::Leader(to), Message::Directive(directive), &links) {
                            Some((eta, link)) => Event::DirectiveSent { side, leader: to, eta, link, by: leader },
                            None => Event::DirectiveNotSent { side, leader: to, by: leader },
                        });
                    }
                    Phase::Ended { .. } => return Err(CommandError::WrongPhase),
                }
            }
            Command::Signal { signal } => {
                if signal.index() >= self.era.signals.len() {
                    return Err(CommandError::Unknown);
                }
                if self.phase != Phase::Battle {
                    return Err(CommandError::WrongPhase);
                }
                let link = self.era.signal(signal).link;
                let below: Vec<LeaderId> =
                    self.leaders.iter().filter(|l| self.commands(by, Post::Leader(l.id))).map(|l| l.id).collect();
                for l in below {
                    // No acknowledgement is asked for: what is heard shows in what is done.
                    self.send_unasked(by, Post::Leader(l), Message::Signal(signal), &[link]);
                }
                events.push(Event::SignalGiven { side, signal, by: leader });
            }
            Command::Attach { unit, leader: to } => {
                if leader.is_some() {
                    return Err(CommandError::NotUnderYou);
                }
                self.check_under(by, unit)?;
                if to.is_some_and(|l| l.index() >= self.leaders.len() || self.leader(l).side != side) {
                    return Err(CommandError::Unknown);
                }
                match self.phase {
                    Phase::Deployment => {
                        self.units[unit.index()].leader = to;
                        self.update_spotting();
                    }
                    Phase::Battle => {
                        let links = self.unit_type(unit).link_ids.clone();
                        events.push(match self.send(by, Post::Unit(unit), Message::Attach(to), &links) {
                            Some((eta, link)) => Event::OrderSent { side, unit, eta, link, by: None },
                            None => Event::OrderNotSent { side, unit, by: None },
                        });
                    }
                    Phase::Ended { .. } => return Err(CommandError::WrongPhase),
                }
            }
            Command::Drill { unit, ref drill } => {
                self.check_under(by, unit)?;
                if let Some(d) = drill {
                    self.check_drill(by, unit, d)?;
                }
                let drill = drill.clone().map(|d| Drill { then: d.then.map(unit_facing), ..d });
                match self.phase {
                    Phase::Deployment => {
                        let u = &mut self.units[unit.index()];
                        u.drill = drill;
                        u.drill_fired = false;
                    }
                    Phase::Battle => {
                        let links = self.unit_type(unit).link_ids.clone();
                        let message = Message::Drill(drill.map(Box::new));
                        events.push(match self.send(by, Post::Unit(unit), message, &links) {
                            Some((eta, link)) => Event::OrderSent { side, unit, eta, link, by: leader },
                            None => Event::OrderNotSent { side, unit, by: leader },
                        });
                    }
                    Phase::Ended { .. } => return Err(CommandError::WrongPhase),
                }
            }
        }
        // With the clock stopped there is no next tick to refresh the
        // planning map after changing formation or giving opening orders.
        if self.phase == Phase::Deployment
            && matches!(cmd, Command::Form { .. } | Command::Order { .. } | Command::Drill { .. })
        {
            self.update_spotting();
        }
        Ok(events)
    }

    /// `unit` is on `by`'s side and, as far as `by` knows, below him. Once the
    /// battle runs, he may not know a block has left the field: the order goes,
    /// and is lost.
    fn check_under(&self, by: Post, unit: UnitId) -> Result<(), CommandError> {
        let u = self.units.get(unit.index()).ok_or(CommandError::UnknownUnit)?;
        if u.side != self.side_of(by) {
            return Err(CommandError::NotYourUnit);
        }
        let entry = self.picture_of(by).own.get(&unit);
        if let Post::Leader(l) = by {
            // A commander orders the blocks he believes are his, or his commanders'.
            let mine =
                entry.and_then(|e| e.leader).is_some_and(|k| k == l || self.commands(Post::Leader(l), Post::Leader(k)));
            if !mine {
                return Err(CommandError::NotUnderYou);
            }
        }
        let known_gone = entry.is_some_and(|e| e.gone.is_some());
        if known_gone || (self.phase != Phase::Battle && !u.active()) {
            return Err(CommandError::UnitGone);
        }
        Ok(())
    }

    fn check_order(&self, by: Post, order: &Order) -> Result<(), CommandError> {
        match *order {
            Order::Hold => Ok(()),
            Order::Move { to, .. } if self.map.in_bounds(to) => Ok(()),
            Order::Move { .. } => Err(CommandError::OffMap),
            Order::Attack { target } => match self.picture_of(by).unit_of(target) {
                Some(t) if self.unit(t).active() => Ok(()),
                None if self.picture_of(by).contact(target).is_some_and(|c| c.is_group() && !c.ended) => {
                    Err(CommandError::NotResolved)
                }
                _ => Err(CommandError::BadTarget),
            },
            Order::Guard { at, radius, .. } if self.map.in_bounds(at) && radius >= Fx::ZERO => Ok(()),
            Order::Guard { .. } => Err(CommandError::OffMap),
        }
    }

    /// A drill `unit` can carry out. Its order names no enemy: no one can know
    /// which it will meet.
    fn check_drill(&self, by: Post, unit: UnitId, d: &Drill) -> Result<(), CommandError> {
        if !self.unit_type(unit).formation_ids.contains(&d.form) {
            return Err(CommandError::UnknownFormation);
        }
        match d.then {
            Some(Order::Attack { .. }) => return Err(CommandError::BadTarget),
            Some(order) => self.check_order(by, &order)?,
            None => {}
        }
        let on_map = |p: Vec2| self.map.in_bounds(p);
        let line_ok = d.when.across.is_none_or(|(a, b)| on_map(a) && on_map(b) && a != b);
        if !line_ok || d.when.within.is_some_and(|w| w < Fx::ZERO) {
            return Err(CommandError::OffMap);
        }
        Ok(())
    }

    fn check_directive(&self, d: &Directive) -> Result<(), CommandError> {
        let on_map = |p: Vec2| self.map.in_bounds(p);
        let limit_ok = d.limit.is_none_or(|l| on_map(l.from) && on_map(l.to) && l.from != l.to);
        if !on_map(d.at) || d.width < Fx::ZERO || !limit_ok {
            return Err(CommandError::OffMap);
        }
        match d.trigger {
            Some(Trigger::Signal { signal }) if signal.index() >= self.era.signals.len() => Err(CommandError::Unknown),
            Some(Trigger::EnemyNear { at, radius }) if !on_map(at) || radius <= Fx::ZERO => Err(CommandError::OffMap),
            _ => Ok(()),
        }
    }

    /// Sends a message from `from` to `to` over the first of `links` that gets
    /// through, and waits for its acknowledgement: the travel time and the link,
    /// or `None` when none could.
    fn send(&mut self, from: Post, to: Post, message: Message, links: &[LinkId]) -> Option<(u32, LinkId)> {
        let (secs, link) = self.send_unasked(from, to, message, links)?;
        // He expects word back within twice the ride, and a little more.
        let (tick, expect_by) = (self.tick, self.tick + secs * 2 + whole(self.era.rules.command.report_gap) + 30);
        self.picture_mut(from).unacked.insert(to, (tick, expect_by));
        Some((secs, link))
    }

    /// Sends a message, expecting no acknowledgement.
    fn send_unasked(&mut self, from: Post, to: Post, message: Message, links: &[LinkId]) -> Option<(u32, LinkId)> {
        let era = self.era.clone();
        for &link in links {
            let route = self.route(from, to, era.link(link));
            if let Transmission::Sent { secs, captured } = transmit(era.link(link), &route, &mut self.rng) {
                self.couriers.push(Courier {
                    id: self.next_courier,
                    side: self.side_of(from),
                    from,
                    to,
                    message,
                    start: self.pos_of(from),
                    sent: self.tick,
                    arrives: self.tick + secs,
                    link,
                    // Taken halfway along the road.
                    captured_at: captured.then_some(self.tick + secs / 2),
                });
                self.next_courier += 1;
                return Some((secs, link));
            }
        }
        None
    }

    /// How high a post's eyes are: a block's type's, or a mounted officer's.
    fn eye_of(&self, post: Post) -> Fx {
        match post {
            Post::Unit(u) => self.unit_type(u).eye_height,
            _ => self.era.rules.command.general_eye,
        }
    }

    /// Measures the route between two posts for `link`: only what the link can be
    /// stopped by. Always measured from the officer's end towards a block.
    pub(crate) fn route(&self, a: Post, b: Post, link: &Link) -> Route {
        let (a, b) = if matches!(a, Post::Unit(_)) { (b, a) } else { (a, b) };
        let side = self.side_of(a);
        let (from, to) = (self.pos_of(a), self.pos_of(b));
        let command = &self.era.rules.command;
        // Flags and lamps reach no farther than one sees in this weather.
        let reach = signal_reach(link.range, self.weather_def());
        let line_of_sight = link.needs_line_of_sight
            && reach.is_none_or(|r| from.distance(to) <= r)
            && self.map.line_of_sight(from, self.eye_of(a), to, self.eye_of(b));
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
                .max(self.weather_def().map_or(Fx::ZERO, |w| w.interference))
        };
        Route { distance: from.distance(to), line_of_sight, exposure, jamming, going: self.courier_going() }
    }
}

fn whole(secs: Fx) -> u32 {
    secs.round_int().clamp(0, i64::from(u32::MAX / 4)) as u32
}

/// A move's or guard's facing as a unit vector, or none when it points nowhere,
/// as with `Deploy`.
fn unit_facing(order: Order) -> Order {
    let unit = |f: Option<Vec2>| f.map(Vec2::normalize_or_zero).filter(|f| *f != Vec2::ZERO);
    match order {
        Order::Move { to, facing } => Order::Move { to, facing: unit(facing) },
        Order::Guard { at, radius, facing } => Order::Guard { at, radius, facing: unit(facing) },
        other => other,
    }
}
