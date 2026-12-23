//! One tick of battle. Everything is computed from the state at the start of the
//! tick and applied together afterwards, so the order units are processed in never
//! changes the outcome. All randomness is drawn in unit-id order from the world's
//! own generator.

use cw_math::{Fx, Vec2};
use warcomputer::cohesion::{Activity, surprise_shock};
use warcomputer::intel::blur;
use warcomputer::modifiers::Attack;
use warcomputer::movement::{climb_factor, gives_up_pursuit, rout_speed};
use warcomputer::outcome::{army_holds, points_winner, shattered};
use warcomputer::reactions::{Happening, On, Relation};
use warcomputer::weather::build_up;
use warcomputer::{
    Aspect, ChargeInput, Combatant, FireInput, MoraleState, RecoveryInput, ShockInput, casualty_shock, charge_shock,
    direct_shock, morale_state, recover, resolve_fire, resolve_melee, resolve_pursuit, rout_contagion, split_hits,
    split_pursuit,
};

use crate::directive::{Directive, Trigger};
use crate::event::{EndReason, Event};
use crate::footprint::Footprint;
use crate::picture::Source;
use crate::world::{
    Gone, LeaderId, Message, Order, Phase, Post, SPOT_EVERY, SideId, TARGET_HEIGHT, TICK_SECS, Unit, UnitId, World,
};

/// What a unit means to do this tick.
#[derive(Clone, Copy, Debug)]
struct Intent {
    /// Position at the end of the tick.
    dest: Vec2,
    /// Direction it wants to face.
    face: Option<Vec2>,
    /// Moving or wheeling: can't fire, and guns must set up again.
    busy: bool,
    /// Running away: turns instantly and ignores facing.
    fleeing: bool,
    /// Charging home or fleeing, rather than marching: it tires faster.
    running: bool,
}

impl Intent {
    fn stay(pos: Vec2, face: Option<Vec2>) -> Intent {
        Intent { dest: pos, face, busy: false, fleeing: false, running: false }
    }

    fn busy(pos: Vec2, face: Option<Vec2>) -> Intent {
        Intent { busy: true, ..Intent::stay(pos, face) }
    }

    /// Wheel where it stands until it faces `facing`, then stand.
    fn face(u: &Unit, facing: Vec2) -> Intent {
        if u.facing.dot(facing) < FACED { Intent::busy(u.pos, Some(facing)) } else { Intent::stay(u.pos, None) }
    }
}

/// A blow landing on a unit this tick.
#[derive(Clone, Copy, Debug)]
struct Hit {
    target: usize,
    casualties: u32,
    captured: u32,
    weapon_shock: Fx,
    aspect: Aspect,
    attacker_elevation: Fx,
    /// Extra morale damage not tied to casualties (a charge striking home).
    direct_shock: Fx,
    /// The target's side hadn't seen the attacker.
    unseen: bool,
}

/// cos(45°): a unit must face within 45° of its march direction before it steps off.
const MARCH_ALIGNED: Fx = Fx::from_raw(3_037_000_500);
const HALF_PI: Fx = Fx::from_raw(6_746_518_852);
/// How far off the straight line a blocked unit edges round an obstacle (45°).
const OBLIQUE: Fx = Fx::from_raw(3_373_259_426);
/// A march order counts as done within this distance of its goal.
const ARRIVED: Fx = Fx::from_int(5);
/// cos(1°): a unit wheeling to an ordered facing has reached it.
const FACED: Fx = Fx::from_raw(4_294_313_152);
/// A unit closing up to whatever is in its way takes no step shorter than this.
const LEAST_STEP: Fx = Fx::ONE;
/// How far a block eases away from another it overlaps each tick.
const EASE_APART: Fx = Fx::from_int(2);
/// Overlaps up to this are let be: easing them out would only set crowded
/// blocks jostling.
const SNUG: Fx = Fx::ONE;
/// A step that brings a block less than this nearer another is never in the
/// way: rounding and the slightest wheel would otherwise lock touching blocks.
const NUDGE: Fx = Fx::ratio(1, 10);

impl World {
    /// Advances the battle by one tick (`TICK_SECS` of battle time). Does nothing
    /// before the battle starts or after it ends.
    pub fn step(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if self.phase != Phase::Battle {
            return events;
        }
        let drills = self.drills_known();
        self.tick += 1;
        self.update_weather(&mut events);
        self.deliver_couriers(&mut events);
        self.fire_triggers(&mut events);
        self.move_generals();
        if self.tick.is_multiple_of(SPOT_EVERY) {
            self.update_spotting();
            self.fire_drills();
        }
        let intents: Vec<Intent> = (0..self.units.len()).map(|i| self.plan(i)).collect();
        let mut hits = Vec::new();
        self.resolve_fire(&intents, &mut hits);
        self.resolve_contact(&mut hits, &mut events);
        self.apply_moves(&intents, &mut events);
        self.ease_apart();
        self.apply_hits(&hits);
        self.update_cohesion(&intents);
        self.update_morale(&mut events);
        self.send_reports();
        self.drill_news(&drills, &mut events);
        self.react(&events);
        self.run_hooks(&mut events);
        self.check_end(&mut events);
        events
    }

    /// The era's reactions to this tick's events: in the order things happened,
    /// each event's in key order. What they do sets off nothing more this tick.
    fn react(&mut self, events: &[Event]) {
        if self.era.reactions.is_empty() {
            return;
        }
        let era = self.era.clone();
        let none: &[String] = &[];
        for event in events {
            let (on, subject, target, weather) = match *event {
                Event::MoraleChanged { unit, to: MoraleState::Routing, .. } => (On::Routs, Some(unit), None, None),
                Event::Charge { unit, target, .. } => (On::Charges, Some(unit), Some(target), None),
                Event::UnitLost { unit, .. } => (On::Lost, Some(unit), None, None),
                Event::WeatherChanged { weather } => (On::WeatherTurns, None, None, Some(era.weather(weather))),
                _ => continue,
            };
            let happening = Happening {
                on,
                subject: subject.map_or([none, none], |u| self.tags_of(u)),
                target: target.map_or([none, none], |u| self.tags_of(u)),
                weather: weather.map_or([none, none], |w| [std::slice::from_ref(&w.key), &w.tags[..]]),
            };
            let (from, side) = match subject {
                Some(s) => (Some(self.unit(s).pos), Some(self.unit(s).side)),
                None => (None, None),
            };
            let reactions: Vec<_> = era.reactions.iter().filter(|r| r.reacts_to(&happening)).collect();
            for effect in reactions.iter().flat_map(|r| &r.effects) {
                let reached: Vec<usize> = (0..self.units.len())
                    .filter(|&i| {
                        let b = &self.units[i];
                        let relation = if Some(b.id) == subject {
                            Relation::Subject
                        } else if Some(b.id) == target {
                            Relation::Target
                        } else if Some(b.side) == side {
                            Relation::Friend
                        } else {
                            Relation::Enemy
                        };
                        let distance = from.map_or(Fx::ZERO, |p| p.distance(b.pos));
                        b.active() && effect.reaches(relation, self.tags_of(b.id), distance)
                    })
                    .collect();
                for i in reached {
                    let cap = self.morale_cap(self.units[i].id);
                    let u = &mut self.units[i];
                    let c = &mut u.cohesion;
                    (u.morale, c.disorder, c.fatigue) = effect.apply(u.morale, c.disorder, c.fatigue, cap);
                }
            }
        }
    }

    fn deliver_couriers(&mut self, events: &mut Vec<Event>) {
        let tick = self.tick;
        let (arrived, riding): (Vec<_>, Vec<_>) = self.couriers.drain(..).partition(|c| c.arrives <= tick);
        self.couriers = riding;
        for c in arrived {
            if c.captured_at.is_some() {
                // Taken on the road: nothing arrives, and no one says so.
                events.push(Event::MessageCaptured { side: c.side, unit: c.unit(), leader: c.leader() });
                continue;
            }
            match (c.message, c.to) {
                (Message::Report(report), to) => self.receive_report(to, c.from, *report, c.link, events),
                (Message::Directive(d), Post::Leader(l)) => {
                    self.take_directive(l, d, c.sent);
                    events.push(Event::DirectiveReceived { side: c.side, leader: l });
                }
                (Message::Signal(signal), Post::Leader(l)) => self.leaders[l.index()].heard.push((signal, c.sent)),
                (message, Post::Unit(unit)) => self.deliver_to_unit(&c.from, unit, message, c.sent, events),
                _ => {}
            }
        }
    }

    /// An order, formation change or new command reaches a block from `from`.
    fn deliver_to_unit(&mut self, from: &Post, unit: UnitId, message: Message, sent: u32, events: &mut Vec<Event>) {
        let from = *from;
        let side = self.side_of(from);
        let target_gone = match message {
            Message::Order(Order::Attack { target }) => {
                self.picture_of(from).unit_of(target).is_none_or(|t| !self.units[t.index()].active())
            }
            _ => false,
        };
        let form_secs = match message {
            Message::Form(f) => self.era.formation(f).form_secs,
            _ => Fx::ZERO,
        };
        // Only someone above the block in the chain is obeyed: a commander it has
        // been taken from no longer is.
        let obeys = self.unit(unit).fighting() && !target_gone && self.commands(from, Post::Unit(unit));
        if !obeys {
            events.push(Event::OrderLost { side, unit });
            return;
        }
        let from_leader = match from {
            Post::Leader(l) => Some(l),
            _ => None,
        };
        let tick = self.tick;
        let cohesion_rules = &self.era.rules.cohesion;
        let u = &mut self.units[unit.index()];
        match message {
            Message::Order(order) => {
                u.order = order;
                u.order_by = from;
                // An order from above its own commander takes it under the sender.
                u.leader = from_leader;
            }
            Message::Form(f) if u.formation != Some(f) => {
                u.formation = Some(f);
                u.formed_at = tick + whole_secs(form_secs);
                u.cohesion.re_form(cohesion_rules);
            }
            Message::Attach(to) => u.leader = to,
            Message::Drill(drill) => {
                u.drill = drill.map(|d| *d);
                u.drill_fired = false;
            }
            _ => {}
        }
        u.ack_due = Some(sent);
        u.report_due = true;
        events.push(Event::OrderReceived { side, unit });
    }

    /// Commander `l` receives a directive sent at tick `sent`.
    pub(crate) fn take_directive(&mut self, l: LeaderId, d: Directive, sent: u32) {
        let leader = &mut self.leaders[l.index()];
        match d.trigger {
            None => {
                leader.directive = Some(d);
                leader.waiting.clear();
            }
            Some(_) => leader.waiting.push((d, sent)),
        }
        leader.ack_due = Some(sent);
        leader.report_due = true;
    }

    /// Commanders take up the waiting directives whose triggers have fired.
    pub(crate) fn fire_triggers(&mut self, events: &mut Vec<Event>) {
        for l in 0..self.leaders.len() {
            let leader = &self.leaders[l];
            let fired: Vec<usize> = (0..leader.waiting.len())
                .filter(|&k| {
                    let (d, sent) = &leader.waiting[k];
                    match d.trigger {
                        None => true,
                        Some(Trigger::At { tick }) => self.tick >= tick,
                        Some(Trigger::Signal { signal }) => {
                            leader.heard.iter().any(|&(s, at)| s == signal && at >= *sent)
                        }
                        Some(Trigger::EnemyNear { at, radius }) => leader.picture.contacts.iter().any(|c| {
                            !c.ended && !c.lost_at(self.tick, self) && c.pos.distance_sq(at) <= radius * radius
                        }),
                    }
                })
                .collect();
            if fired.is_empty() {
                continue;
            }
            // The last of them to be listed is the one he carries out.
            let leader = &mut self.leaders[l];
            let latest = leader.waiting[fired[fired.len() - 1]].0;
            for &k in fired.iter().rev() {
                leader.waiting.remove(k);
            }
            leader.directive = Some(latest);
            leader.report_due = true;
            events.push(Event::DirectiveStarted { side: leader.side, leader: leader.id });
        }
    }

    fn move_generals(&mut self) {
        let speed = self.era.rules.command.general_speed;
        for s in &mut self.sides {
            if let Some(to) = s.general_target {
                s.general = s.general.move_towards(to, speed * TICK_SECS);
                if s.general == to {
                    s.general_target = None;
                }
            }
        }
        for l in &mut self.leaders {
            if let Some(to) = l.riding_to {
                l.pos = l.pos.move_towards(to, speed * TICK_SECS);
                if l.pos == to {
                    l.riding_to = None;
                }
            }
        }
    }

    /// Recomputes which units each side can see, from every unit, commander and
    /// general, taking hills, woods, towns and concealment into account. The
    /// general and each commander see live what they can see themselves; what
    /// blocks see goes into their next report. Before the battle, the whole
    /// side's view is live for all of them.
    pub fn update_spotting(&mut self) {
        let mut spotted: Vec<u8> = self.units.iter().map(|u| u.side.bit()).collect();
        let era = self.era.clone();
        let command = &era.rules.command;
        let general_skill = era.rules.intel.general_skill;
        let live = self.phase != Phase::Battle;
        // (holder, enemy block, distance, sight against it, skill, source): what
        // the general and the commanders see themselves, or hear of in camp.
        let mut seen_by_holders: Vec<(Post, usize, Fx, Fx, Fx, Source)> = Vec::new();
        // (side, enemy block, distance, sight, skill, observing block): each side's
        // best view from its blocks.
        let mut seen_by_blocks: Vec<(SideId, usize, Fx, Fx, Fx, usize)> = Vec::new();
        for side in &self.sides {
            let holders: Vec<(Post, Vec2)> = std::iter::once((Post::General(side.id), side.general))
                .chain(self.leaders.iter().filter(|l| l.side == side.id).map(|l| (Post::Leader(l.id), l.pos)))
                .collect();
            let observers: Vec<(Vec2, Fx, Fx, Fx, usize)> = self
                .units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.side == side.id && u.active())
                .map(|(i, u)| {
                    let t = self.era.unit_type(u.kind);
                    (u.pos, t.eye_height, t.sight, t.scouting, i)
                })
                .collect();
            for (j, target) in self.units.iter().enumerate() {
                if target.side == side.id || !target.active() {
                    continue;
                }
                let conceal = self.era.terrain(self.map.terrain_at(target.pos)).conceal;
                let mut seen = false;
                // The general and the commanders.
                let range = self.sight(command.general_sight * conceal);
                let mut best_holder: Option<(Fx, Post, Fx)> = None;
                for &(post, pos) in &holders {
                    let d2 = pos.distance_sq(target.pos);
                    if d2 > range * range
                        || !self.map.line_of_sight(pos, command.general_eye, target.pos, TARGET_HEIGHT)
                    {
                        continue;
                    }
                    let distance = d2.sqrt();
                    seen = true;
                    if live {
                        let b = blur(distance, range, general_skill);
                        if best_holder.is_none_or(|(seen, ..)| b < seen) {
                            best_holder = Some((b, post, distance));
                        }
                    } else {
                        seen_by_holders.push((post, j, distance, range, general_skill, Source::Seen));
                    }
                }
                // The blocks: the best view, checking line of sight only for a
                // better one. Hand to hand, every detail is plain.
                let fighting = target.melee_with.filter(|m| self.units[m.index()].side == side.id);
                let mut best = fighting.map(|m| (Fx::ZERO, Fx::ZERO, Fx::ONE, Fx::ONE, m.index()));
                for &(pos, eye, sight, skill, observer) in &observers {
                    let range = self.sight(sight * conceal);
                    let d2 = pos.distance_sq(target.pos);
                    if d2 > range * range {
                        continue;
                    }
                    let distance = d2.sqrt();
                    let b = blur(distance, range, skill);
                    if best.is_some_and(|(seen, ..)| seen <= b) {
                        continue;
                    }
                    if self.map.line_of_sight(pos, eye, target.pos, TARGET_HEIGHT) {
                        best = Some((b, distance, range, skill, observer));
                    }
                }
                if let Some((b, distance, range, skill, observer)) = best {
                    seen = true;
                    if live {
                        // Before the battle, everyone in the side's camp hears of it.
                        if best_holder.is_none_or(|(h, ..)| b < h) {
                            for &(post, _) in &holders {
                                seen_by_holders.push((post, j, distance, range, skill, Source::Report));
                            }
                            best_holder = None;
                        }
                    } else {
                        seen_by_blocks.push((side.id, j, distance, range, skill, observer));
                    }
                }
                if let Some((_, seer, distance)) = best_holder {
                    for &(post, _) in &holders {
                        let source = if post == seer { Source::Seen } else { Source::Report };
                        seen_by_holders.push((post, j, distance, range, general_skill, source));
                    }
                }
                if seen {
                    spotted[j] |= side.id.bit();
                }
            }
        }
        for (u, bits) in self.units.iter_mut().zip(spotted) {
            u.spotted_by = bits;
            u.sighted.clear();
        }
        for l in &mut self.leaders {
            l.sighted.clear();
        }
        for (_, j, distance, range, skill, observer) in seen_by_blocks {
            self.units[observer].sighted.push((j as u32, distance, range, skill));
        }
        for (holder, j, distance, range, skill, source) in seen_by_holders {
            let o = self.observation(j, distance, range, skill, false);
            self.observe(holder, &o, source);
            if let Post::Leader(l) = holder
                && !live
            {
                self.leaders[l.index()].sighted.push((j as u32, distance, range, skill));
            }
        }
        // The side's own blocks and commanders: all of them before the battle,
        // and then those each holder can see himself.
        let holders: Vec<Post> = (0..self.sides.len())
            .map(|s| Post::General(SideId(s as u8)))
            .chain(self.leaders.iter().map(|l| Post::Leader(l.id)))
            .collect();
        for holder in holders {
            let side = self.side_of(holder);
            let from = self.pos_of(holder);
            let sees = |pos: Vec2, eye: Fx| {
                let sight = self.sight(command.general_sight * self.era.terrain(self.map.terrain_at(pos)).conceal);
                live || (from.distance_sq(pos) <= sight * sight
                    && self.map.line_of_sight(from, command.general_eye, pos, eye))
            };
            let units: Vec<UnitId> = self
                .units
                .iter()
                .filter(|u| u.side == side && (live || u.active()) && sees(u.pos, TARGET_HEIGHT))
                .map(|u| u.id)
                .collect();
            let leaders: Vec<LeaderId> = self
                .leaders
                .iter()
                .filter(|l| l.side == side && (Post::Leader(l.id) == holder || sees(l.pos, command.general_eye)))
                .map(|l| l.id)
                .collect();
            for u in units {
                self.learn_own(holder, u, self.snapshot(u));
            }
            for l in leaders {
                self.learn_leader(holder, l, self.leader_snapshot(l));
            }
        }
    }

    /// The enemy block unit `i`'s attack order is aimed at, if its side can see it.
    fn attack_target(&self, i: usize) -> Option<usize> {
        let u = &self.units[i];
        let Order::Attack { target } = u.order else { return None };
        let j = self.picture_of(u.order_by).unit_of(target)?.index();
        let e = &self.units[j];
        (e.active() && e.seen_by(u.side)).then_some(j)
    }

    /// Map cells `side`'s general can see for himself, one byte per cell; before
    /// the battle, those the whole side can see. For drawing fog of war.
    pub fn visible_cells(&self, side: SideId) -> Vec<u8> {
        let s = self.side(side);
        let command = &self.era.rules.command;
        let mut observers = vec![(s.general, command.general_eye, self.sight(command.general_sight))];
        let live = self.phase != Phase::Battle;
        for u in self.units.iter().filter(|u| live && u.side == side && u.active()) {
            let t = self.era.unit_type(u.kind);
            observers.push((u.pos, t.eye_height, self.sight(t.sight)));
        }
        self.map.viewshed(&observers, TARGET_HEIGHT)
    }

    fn nearest_enemy(&self, i: usize, filter: impl Fn(usize) -> bool) -> Option<(usize, Fx)> {
        let u = &self.units[i];
        let mut best: Option<(usize, Fx)> = None;
        for (j, e) in self.units.iter().enumerate() {
            if e.side == u.side || !e.active() || !filter(j) {
                continue;
            }
            let d = u.pos.distance_sq(e.pos);
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((j, d));
            }
        }
        best.map(|(j, d)| (j, d.sqrt()))
    }

    fn plan(&self, i: usize) -> Intent {
        let u = &self.units[i];
        if !u.active() {
            return Intent::stay(u.pos, None);
        }
        let t = self.era.unit_type(u.kind);
        if u.state == MoraleState::Routing {
            return self.plan_rout(i);
        }
        if u.melee_with.is_some() {
            // Locked hand to hand: no wheeling about, which would swing its ends
            // into or away from the enemy.
            return Intent::stay(u.pos, None);
        }
        if self.tick < u.formed_at {
            // Taking up a new formation: it stands, and can't shoot.
            return Intent::busy(u.pos, None);
        }
        let pace = self.formation_of(u.id).map_or(Fx::ONE, |f| f.speed)
            * u.cohesion.speed_factor(&self.era.rules.cohesion)
            * self.effects(None, u.id, None, false).speed;
        match u.order {
            Order::Hold => Intent::stay(u.pos, self.auto_face(i)),
            Order::Move { to, facing } => {
                if let Some(f) = facing
                    && u.pos.distance_sq(to) <= ARRIVED * ARRIVED
                {
                    // There: wheel to the facing it was given.
                    return Intent::face(u, f);
                }
                if !u.state.will_advance() && self.toward_enemy(i, to) {
                    return Intent::stay(u.pos, self.auto_face(i));
                }
                self.plan_march(i, to, t.speed * pace, None)
            }
            Order::Attack { target } => {
                let Some(j) = self.attack_target(i) else {
                    // Out of sight: march to where it was last seen.
                    return match self.picture_of(u.order_by).contact(target) {
                        Some(c) if u.state.will_advance() && u.pos.distance(c.pos) > ARRIVED => {
                            self.plan_march(i, c.pos, t.speed * pace, None)
                        }
                        _ => Intent::stay(u.pos, self.auto_face(i)),
                    };
                };
                self.plan_close(i, j, pace)
            }
            Order::Guard { at, facing, .. } => {
                if let Some(j) = self.intruder(i) {
                    return self.plan_close(i, j, pace);
                }
                if u.pos.distance_sq(at) <= ARRIVED * ARRIVED {
                    // At its post.
                    return match facing {
                        Some(f) => Intent::face(u, f),
                        None => Intent::stay(u.pos, self.auto_face(i)),
                    };
                }
                if !u.state.will_advance() && self.toward_enemy(i, at) {
                    return Intent::stay(u.pos, self.auto_face(i));
                }
                self.plan_march(i, at, t.speed * pace, None)
            }
        }
    }

    /// Close with enemy block `j`: shooters to their engage range, the rest
    /// until the footprints all but touch, charging at the last if they can.
    fn plan_close(&self, i: usize, j: usize, pace: Fx) -> Intent {
        let u = &self.units[i];
        let t = self.era.unit_type(u.kind);
        let tgt = &self.units[j];
        let to_target = tgt.pos - u.pos;
        if !u.state.will_advance() {
            return Intent::stay(u.pos, Some(to_target));
        }
        let engage = self.engage_range(i);
        if engage > Fx::ZERO {
            // Shooters stand off at their engage range, centre to centre.
            if to_target.length() <= engage {
                return Intent::stay(u.pos, Some(to_target));
            }
            let dest = tgt.pos - to_target.normalize_or_zero() * (engage - Fx::from_int(5));
            return self.plan_march(i, dest, t.speed * pace, Some(j));
        }
        let gap = self.gap(i, j);
        if gap <= self.least_gap(i, j) {
            return Intent::stay(u.pos, Some(to_target));
        }
        let charging = t.charge_speed.is_some() && gap <= t.charge_distance();
        let speed = match t.charge_speed {
            Some(c) if charging => c,
            _ => t.speed,
        } * pace;
        let aim = if self.era.rules.movement.keep_ranks { self.approach(i, tgt) } else { tgt.pos };
        Intent { running: charging, ..self.plan_march(i, aim, speed, Some(j)) }
    }

    fn approach(&self, i: usize, tgt: &Unit) -> Vec2 {
        let u = &self.units[i];
        let to_target = tgt.pos - u.pos;
        // Formed ranks fight along their frontage. Steering every block at
        // the centre of its target folds a line inwards and offers its flanks.
        // Keep closing in the current file if the target already spans it,
        // or if another visible front stands immediately across the approach.
        let here = self.footprint(u.id);
        let across = |e: &Unit| e.fighting() && here.across_front(&self.footprint(e.id));
        let forward = to_target.dot(u.facing);
        let in_file = across(tgt)
            || (forward > to_target.cross(u.facing).abs()
                && self.units.iter().enumerate().any(|(k, e)| {
                    e.side != u.side && e.seen_by(u.side) && across(e) && self.within(i, k, here.half_width * 2)
                }));
        if in_file { u.pos + u.facing * forward } else { tgt.pos }
    }

    /// The enemy block unit `i` is ordered to close with: its attack's target,
    /// or whoever intrudes on the post it guards.
    fn close_target(&self, i: usize) -> Option<usize> {
        match self.units[i].order {
            Order::Attack { .. } => self.attack_target(i),
            Order::Guard { .. } => self.intruder(i),
            _ => None,
        }
    }

    /// The enemy block that unit `i`, guarding a post, goes out to meet: of
    /// those its side sees within the guarded radius of the post (footprint to
    /// post), the nearest to it. Routing troops are let go.
    fn intruder(&self, i: usize) -> Option<usize> {
        let u = &self.units[i];
        let Order::Guard { at, radius, .. } = u.order else { return None };
        let mut best: Option<(usize, Fx)> = None;
        for (j, e) in self.units.iter().enumerate() {
            if e.side == u.side || !e.fighting() || !e.seen_by(u.side) {
                continue;
            }
            let footprint = self.footprint(e.id);
            let near = radius + footprint.reach();
            if e.pos.distance_sq(at) > near * near {
                continue;
            }
            let d = footprint.nearest(at).distance(at);
            if d <= radius && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((j, d));
            }
        }
        best.map(|(j, _)| j)
    }

    /// How far off unit `i` stands to fight its target: its type's engage range, or
    /// zero (hand to hand) once its missiles are spent.
    fn engage_range(&self, i: usize) -> Fx {
        let u = &self.units[i];
        if u.out_of_ammo() { Fx::ZERO } else { self.era.unit_type(u.kind).engage_range }
    }

    /// Whether marching to `to` brings unit `i` closer to the nearest enemy.
    fn toward_enemy(&self, i: usize, to: Vec2) -> bool {
        let u = &self.units[i];
        match self.nearest_enemy(i, |j| self.units[j].fighting()) {
            Some((j, _)) => (to - u.pos).dot(self.units[j].pos - u.pos) > Fx::ZERO,
            None => true,
        }
    }

    /// Wheel towards the nearest visible enemy in weapon range if none is in front.
    fn auto_face(&self, i: usize) -> Option<Vec2> {
        let u = &self.units[i];
        let w = self.era.unit_type(u.kind).weapon?;
        if u.out_of_ammo() {
            return None;
        }
        let range = self.era.weapon(w).max_range();
        let in_front = |j: usize| self.struck_on(u.id, self.units[j].pos) == Aspect::Front;
        let visible = |j: usize| self.units[j].fighting() && self.units[j].seen_by(u.side);
        let (j, dist) = self.nearest_enemy(i, visible)?;
        if dist > range || in_front(j) {
            return None;
        }
        // A closer threat on a wing does not make the whole firing line
        // turn away from an opponent still bearing down on its front.
        if self.era.rules.movement.keep_ranks
            && self.units.iter().enumerate().any(|(k, e)| {
                e.side != u.side && visible(k) && u.pos.distance_sq(e.pos) <= range * range && in_front(k)
            })
        {
            return None;
        }
        Some(self.units[j].pos - u.pos)
    }

    /// March towards `to`, edging round whoever is in the way, or else closing up
    /// to them. `target`, the unit being attacked, is closed with head on.
    fn plan_march(&self, i: usize, to: Vec2, speed: Fx, target: Option<usize>) -> Intent {
        let u = &self.units[i];
        let dir = (to - u.pos).normalize_or_zero();
        if dir == Vec2::ZERO {
            return Intent::stay(u.pos, None);
        }
        // Dress the last few paces of a drawn rank without turning the
        // entire block sideways, then back again. Keep obstacle checks.
        let ranks = self.era.rules.movement.keep_ranks;
        let dressing = ranks
            && matches!(u.order, Order::Move { facing: Some(f), .. } if u.facing.dot(f) >= FACED)
            && u.pos.distance(to) <= self.frontage(u.id) / 2;
        if !dressing && u.facing.dot(dir) < MARCH_ALIGNED {
            // Wheel before stepping off.
            return Intent::busy(u.pos, Some(dir));
        }
        let go = |dest: Vec2| Intent { dest, ..Intent::busy(u.pos, (!dressing).then_some(dir)) };
        // Straight on if the way is clear.
        let straight = self.step_towards(u.pos, to, speed);
        let Some(j) = self.in_the_way(i, straight) else { return go(straight) };
        // Else edge round whoever is in the way on the side away from it,
        // obliquely, then by a sidestep along it; only on that side, or a block
        // hemmed in on both would dither between them. Its target it closes with.
        // Do not orbit an occupied destination or slide around the enemy
        // rank in front to get at a more distant target.
        let may_detour = !ranks
            || (!dressing
                && self.units[j].side == u.side
                && self.footprint(u.id).at(to).gap(&self.footprint(self.units[j].id)) >= Fx::ZERO);
        if may_detour && Some(j) != target {
            let dist = u.pos.distance(to);
            let away = if dir.cross(self.units[j].pos - u.pos) > Fx::ZERO { -Fx::ONE } else { Fx::ONE };
            for angle in [OBLIQUE, HALF_PI] {
                let heading = rotate(dir, angle * away);
                let dest = self.step_towards(u.pos, u.pos + heading * dist, speed);
                if self.in_the_way(i, dest).is_none() {
                    return go(dest);
                }
            }
        }
        // Close up as near as it may.
        let room = self.room(i, straight);
        if room >= LEAST_STEP {
            return go(u.pos.move_towards(straight, room));
        }
        Intent::stay(u.pos, None)
    }

    /// The signed gap between units `i` and `j`'s footprints.
    fn gap(&self, i: usize, j: usize) -> Fx {
        self.footprint(self.units[i].id).gap(&self.footprint(self.units[j].id))
    }

    /// Whether units `i` and `j` are within `limit` of each other, footprint to
    /// footprint.
    fn within(&self, i: usize, j: usize, limit: Fx) -> bool {
        let (a, b) = (self.footprint(self.units[i].id), self.footprint(self.units[j].id));
        let clear = a.reach() + b.reach() + limit;
        a.center.distance_sq(b.center) <= clear * clear && a.gap(&b) <= limit
    }

    /// How near unit `i` may come to unit `j` on the march: friends never step
    /// into each other, and an enemy may be closed to half the hand-to-hand gap.
    fn least_gap(&self, i: usize, j: usize) -> Fx {
        if self.units[i].side == self.units[j].side { Fx::ZERO } else { self.era.rules.combat.melee_gap / 2 }
    }

    /// The formed units that might stand in the way of unit `i` stepping to
    /// `dest`, each with the gap between them now, their footprint and the least
    /// gap `i` keeps from them. Left out: those too far off for the step to
    /// matter, and routing troops.
    fn obstacles(&self, i: usize, dest: Vec2) -> impl Iterator<Item = (usize, Fx, Footprint, Fx)> + '_ {
        let u = &self.units[i];
        let here = self.footprint(u.id);
        let reach = here.reach() + u.pos.distance(dest);
        (0..self.units.len()).filter_map(move |j| {
            let o = &self.units[j];
            if j == i || !o.fighting() {
                return None;
            }
            let theirs = self.footprint(o.id);
            let least = self.least_gap(i, j);
            let clear = reach + theirs.reach() + least;
            if o.pos.distance_sq(u.pos) > clear * clear {
                return None;
            }
            Some((j, here.gap(&theirs), theirs, least))
        })
    }

    /// The first unit that stepping to `dest` brings unit `i` nearer than it may
    /// come.
    fn in_the_way(&self, i: usize, dest: Vec2) -> Option<usize> {
        let there = self.footprint(self.units[i].id).at(dest);
        self.obstacles(i, dest)
            .find(|&(_, now, theirs, least)| {
                let after = there.gap(&theirs);
                after < least && after < now - NUDGE
            })
            .map(|(j, ..)| j)
    }

    /// How far unit `i` may step towards `dest` before it comes as near anyone as
    /// it may: only half the room there is towards a unit on the move, which may
    /// be closing too.
    fn room(&self, i: usize, dest: Vec2) -> Fx {
        let there = self.footprint(self.units[i].id).at(dest);
        let mut room = self.units[i].pos.distance(dest);
        for (j, now, theirs, least) in self.obstacles(i, dest) {
            if there.gap(&theirs) < now {
                let free = (now - least).max(Fx::ZERO);
                room = room.min(if self.units[j].moving { free / 2 } else { free });
            }
        }
        room
    }

    /// Formed blocks that overlap (a rout, a wheel or a change of formation left
    /// them so) ease apart, each away from the other's centre by at most
    /// `EASE_APART` a tick. Enemies in contact stay in contact.
    fn ease_apart(&mut self) {
        let n = self.units.len();
        let mut push = vec![Vec2::ZERO; n];
        let footprints: Vec<Footprint> = self.units.iter().map(|u| self.footprint(u.id)).collect();
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (&self.units[i], &self.units[j]);
                if !a.fighting() || !b.fighting() {
                    continue;
                }
                let (fa, fb) = (&footprints[i], &footprints[j]);
                let clear = fa.reach() + fb.reach();
                if a.pos.distance_sq(b.pos) > clear * clear {
                    continue;
                }
                let overlap = -fa.gap(fb) - SNUG;
                // The one on the move gives way to one standing still; between
                // friends, one locked hand to hand never does.
                let friends = a.side == b.side;
                let gives_way = |x: &Unit, y: &Unit| (!friends || x.melee_with.is_none()) && (x.moving || !y.moving);
                let (free_a, free_b) = (gives_way(a, b), gives_way(b, a));
                if overlap <= Fx::ZERO || !(free_a || free_b) {
                    continue;
                }
                let away = match (a.pos - b.pos).normalize_or_zero() {
                    v if v == Vec2::ZERO => a.facing.perp(),
                    v => v,
                };
                let share = if free_a && free_b { overlap / 2 } else { overlap };
                let step = away * share.min(EASE_APART);
                if free_a {
                    push[i] += step;
                }
                if free_b {
                    push[j] -= step;
                }
            }
        }
        let bounds = self.map.bounds();
        for (u, p) in self.units.iter_mut().zip(push) {
            if p != Vec2::ZERO {
                let p = if p.length() > EASE_APART { p.normalize_or_zero() * EASE_APART } else { p };
                u.pos = bounds.clamp(u.pos + p);
            }
        }
    }

    /// The weather turns when a change is due, and the ground covers build up or
    /// fade.
    fn update_weather(&mut self, events: &mut Vec<Event>) {
        while let Some(&(at, to)) = self.weather_to_come.first()
            && at <= self.tick
        {
            self.weather_to_come.remove(0);
            if self.weather != Some(to) {
                self.turn_weather(to);
                events.push(Event::WeatherChanged { weather: to });
            }
        }
        let era = self.era.clone();
        let builds = self.weather.map(|w| &era.weather(w).builds_by_cover);
        for (i, level) in self.ground.iter_mut().enumerate() {
            let b = builds.map_or(Fx::ZERO, |b| b[i]);
            *level = build_up(*level, b, era.ground[i].fades_per_hour, TICK_SECS);
        }
    }

    /// Where a unit marching at `speed` from `from` towards `to` gets this tick,
    /// slowed by the ground and by climbing.
    fn step_towards(&self, from: Vec2, to: Vec2, speed: Fx) -> Vec2 {
        let terrain = self.era.terrain(self.map.terrain_at(from));
        let ground = terrain.move_mult * self.going(terrain);
        let base = speed * ground * TICK_SECS;
        let probe = from.move_towards(to, base);
        let run = from.distance(probe);
        let climb = self.map.height_at(probe) - self.map.height_at(from);
        let mut step = base;
        if climb > Fx::ZERO && run > Fx::ZERO {
            step = base * climb_factor(climb, run, &self.era.rules.movement);
        }
        from.move_towards(to, step)
    }

    fn plan_rout(&self, i: usize) -> Intent {
        let u = &self.units[i];
        let t = self.era.unit_type(u.kind);
        let home = self.sides[u.side.index()].deploy_zone.center();
        let mut dir = (home - u.pos).normalize_or_zero();
        if let Some((j, dist)) = self.nearest_enemy(i, |j| self.units[j].fighting())
            && dist < self.era.rules.morale.safe_distance * 2
        {
            dir = (dir + (u.pos - self.units[j].pos).normalize_or_zero()).normalize_or_zero();
        }
        if dir == Vec2::ZERO || (home.distance(u.pos) < Fx::from_int(50) && !self.enemy_near(i)) {
            return Intent { fleeing: true, ..Intent::busy(u.pos, None) };
        }
        let speed = rout_speed(t.speed, t.charge_speed, &self.era.rules.movement)
            * u.cohesion.speed_factor(&self.era.rules.cohesion);
        let ground = self.era.terrain(self.map.terrain_at(u.pos)).move_mult;
        let dest = u.pos + dir * (speed * ground * TICK_SECS);
        Intent { dest, fleeing: true, running: true, ..Intent::busy(u.pos, Some(dir)) }
    }

    fn enemy_near(&self, i: usize) -> bool {
        let safe = self.era.rules.morale.safe_distance;
        self.nearest_enemy(i, |j| self.units[j].fighting()).is_some_and(|(_, d)| d < safe)
    }

    fn resolve_fire(&mut self, intents: &[Intent], hits: &mut Vec<Hit>) {
        let rules = &self.era.rules;
        let mut targets = vec![None; self.units.len()];
        let mut spent = vec![Fx::ZERO; self.units.len()];
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if !u.fighting() || u.melee_with.is_some() || u.out_of_ammo() {
                continue;
            }
            let t = self.era.unit_type(u.kind);
            let Some(wid) = t.weapon else { continue };
            let weapon = self.era.weapon(wid);
            // Javelins and pila are thrown on the run; everything else needs to halt.
            if !weapon.on_the_move
                && (intents[i].busy || Fx::from_int(i64::from(self.tick - u.still_since)) < t.setup_secs)
            {
                continue;
            }
            let range = weapon.max_range();
            let can_hit = |j: usize| {
                let e = &self.units[j];
                e.side != u.side
                    && e.active()
                    && e.seen_by(u.side)
                    && u.pos.distance_sq(e.pos) <= range * range
                    && self.struck_on(u.id, e.pos) == Aspect::Front
            };
            let fire_target = || u.fire_target.map(|t| t.index()).filter(|&j| can_hit(j));
            let preferred = match u.order {
                Order::Attack { .. } => self.attack_target(i).filter(|&j| can_hit(j)),
                Order::Guard { .. } => self.intruder(i).filter(|&j| can_hit(j)).or_else(fire_target),
                _ => fire_target(),
            };
            let Some(j) = preferred.or_else(|| self.nearest_enemy(i, can_hit).map(|(j, _)| j)) else {
                continue;
            };
            let e = &self.units[j];
            let unseen = !u.seen_by(e.side);
            let fx = self.effects(Some(Attack::Fire), u.id, Some(e.id), unseen && self.calm(e.id));
            let input = FireInput {
                weapon,
                men: u.men,
                range: u.pos.distance(e.pos),
                seconds: TICK_SECS,
                effectiveness: u.state.effectiveness(&rules.morale)
                    * u.cohesion.fire_factor(&rules.cohesion)
                    * fx.lethality,
                height_diff: self.map.height_at(u.pos) - self.map.height_at(e.pos),
                target_cover: self.era.terrain(self.map.terrain_at(e.pos)).cover,
                target_armor: self.era.unit_type(e.kind).armor,
                target_density: self.era.unit_type(e.kind).density
                    * self.formation_of(e.id).map_or(Fx::ONE, |f| f.density),
            };
            targets[i] = Some(UnitId(j as u32));
            spent[i] = weapon.rate_per_min * TICK_SECS / 60;
            let casualties = resolve_fire(&input, rules, &mut self.rng);
            if casualties > 0 {
                hits.push(Hit {
                    target: j,
                    casualties,
                    captured: 0,
                    weapon_shock: weapon.shock * fx.shock,
                    aspect: self.struck_on(e.id, u.pos),
                    attacker_elevation: self.map.height_at(u.pos),
                    direct_shock: Fx::ZERO,
                    unseen,
                });
            }
        }
        for ((u, t), used) in self.units.iter_mut().zip(targets).zip(spent) {
            u.fire_target = t;
            if let Some(a) = &mut u.ammo {
                *a = (*a - used).max(Fx::ZERO);
            }
        }
    }

    /// Charges, melee and pursuit.
    fn resolve_contact(&mut self, hits: &mut Vec<Hit>, events: &mut Vec<Event>) {
        let rules = self.era.rules.clone();
        let melee_gap = rules.combat.melee_gap;
        let n = self.units.len();

        // Break off melees that no longer hold.
        for i in 0..n {
            if let Some(m) = self.units[i].melee_with {
                let (u, o) = (&self.units[i], &self.units[m.index()]);
                if !u.fighting() || !o.fighting() || self.gap(i, m.index()) > melee_gap * 2 {
                    self.units[i].melee_with = None;
                }
            }
        }

        // New contacts from units closing in, and pursuit of routing targets.
        for i in 0..n {
            let u = &self.units[i];
            let Some(j) = self.close_target(i) else { continue };
            let t = self.era.unit_type(u.kind);
            if !u.fighting() || self.engage_range(i) > Fx::ZERO || u.melee_with.is_some() {
                continue;
            }
            let e = &self.units[j];
            if !e.active() || !self.within(i, j, melee_gap) {
                continue;
            }
            if e.state == MoraleState::Routing {
                let power = self.effects(Some(Attack::Pursuit), u.id, Some(e.id), false).power;
                let captured =
                    resolve_pursuit(u.men, t.pursuit * power, e.men, TICK_SECS, &rules.combat, &mut self.rng);
                if captured > 0 {
                    hits.push(Hit {
                        target: j,
                        casualties: 0,
                        captured,
                        weapon_shock: Fx::ZERO,
                        aspect: Aspect::Rear,
                        attacker_elevation: self.map.height_at(u.pos),
                        direct_shock: Fx::ZERO,
                        unseen: false,
                    });
                }
                continue;
            }
            let aspect = self.struck_on(e.id, u.pos);
            let height_diff = self.map.height_at(u.pos) - self.map.height_at(e.pos);
            if u.moving && t.charge_impact > Fx::ZERO {
                let unseen = !u.seen_by(e.side);
                let fx = self.effects(Some(Attack::Charge), u.id, Some(e.id), unseen && self.calm(e.id));
                let shock = charge_shock(
                    &ChargeInput {
                        impact: t.charge_impact * fx.impact,
                        effectiveness: u.state.effectiveness(&rules.morale) * u.cohesion.melee_factor(&rules.cohesion),
                        height_diff,
                        struck_on: aspect,
                        defender_discipline: self.era.unit_type(e.kind).discipline,
                    },
                    &rules,
                ) * fx.shock;
                hits.push(Hit {
                    target: j,
                    casualties: 0,
                    captured: 0,
                    weapon_shock: Fx::ZERO,
                    aspect,
                    attacker_elevation: self.map.height_at(u.pos),
                    direct_shock: shock,
                    unseen,
                });
                events.push(Event::Charge { side: u.side, unit: u.id, target: e.id });
            }
            let (id, target) = (u.id, e.id);
            self.units[i].melee_with = Some(target);
            if self.units[j].melee_with.is_none() {
                self.units[j].melee_with = Some(id);
            }
        }

        // Anyone who comes to hand-to-hand range of an enemy fights it, ordered to
        // or not. Skirmishers stand off and are only caught by enemies closing in.
        for i in 0..n {
            let u = &self.units[i];
            if !u.fighting() || u.melee_with.is_some() || self.engage_range(i) > Fx::ZERO {
                continue;
            }
            let reach = |j: usize| self.units[j].fighting() && self.within(i, j, melee_gap);
            if let Some((j, _)) = self.nearest_enemy(i, reach) {
                let (id, other) = (u.id, self.units[j].id);
                self.units[i].melee_with = Some(other);
                if self.units[j].melee_with.is_none() {
                    self.units[j].melee_with = Some(id);
                }
            }
        }

        // Fight every engaged pair once.
        for i in 0..n {
            let Some(m) = self.units[i].melee_with else { continue };
            let j = m.index();
            if self.units[j].melee_with == Some(self.units[i].id) && j < i {
                continue; // fought when visiting j
            }
            let (fx_i, fx_j) = (
                self.effects(Some(Attack::Melee), self.units[i].id, Some(m), false),
                self.effects(Some(Attack::Melee), m, Some(self.units[i].id), false),
            );
            let combatant = |a: usize, b: usize, power: Fx| {
                let (u, o) = (&self.units[a], &self.units[b]);
                Combatant {
                    men: u.men,
                    melee: self.era.unit_type(u.kind).melee,
                    effectiveness: u.state.effectiveness(&rules.morale)
                        * u.cohesion.melee_factor(&rules.cohesion)
                        * power,
                    elevation: self.map.height_at(u.pos),
                    struck_on: self.struck_on(u.id, o.pos),
                    cover: self.era.terrain(self.map.terrain_at(u.pos)).cover,
                    armor: self.era.unit_type(u.kind).armor,
                }
            };
            let (a, b) = (combatant(i, j, fx_i.power), combatant(j, i, fx_j.power));
            let (on_a, on_b) = resolve_melee(&a, &b, TICK_SECS, &rules, &mut self.rng);
            for (target, casualties, struck, attacker, shock) in
                [(i, on_a, a, b, fx_j.shock), (j, on_b, b, a, fx_i.shock)]
            {
                if casualties > 0 {
                    hits.push(Hit {
                        target,
                        casualties,
                        captured: 0,
                        weapon_shock: rules.combat.melee_shock * shock,
                        aspect: struck.struck_on,
                        attacker_elevation: attacker.elevation,
                        direct_shock: Fx::ZERO,
                        unseen: false,
                    });
                }
            }
        }
    }

    fn apply_moves(&mut self, intents: &[Intent], events: &mut Vec<Event>) {
        let bounds = self.map.bounds();
        for (i, it) in intents.iter().enumerate() {
            let tick = self.tick;
            let turn_secs = self.era.unit_type(self.units[i].kind).turn_secs;
            let u = &mut self.units[i];
            if !u.active() {
                continue;
            }
            // resolve_contact can lock a new pair after the march was
            // planned. Neither may take one last step or wheel through it.
            if self.era.rules.movement.keep_ranks && u.melee_with.is_some() && !it.fleeing {
                u.moving = false;
                continue;
            }
            if let Some(face) = it.face {
                let before = u.facing;
                u.facing = if it.fleeing {
                    face.normalize_or_zero()
                } else {
                    turn_towards(u.facing, face, HALF_PI / turn_secs * TICK_SECS)
                };
                if u.facing != before {
                    u.still_since = tick;
                }
            }
            u.moving = it.dest != u.pos;
            if it.busy {
                u.still_since = tick;
            }
            if it.fleeing && !bounds.contains(it.dest) {
                u.gone = Some(Gone::Fled);
                u.melee_with = None;
                events.push(Event::UnitLost { side: u.side, unit: u.id, reason: Gone::Fled });
                u.report_due = true;
                continue;
            }
            u.pos = bounds.clamp(it.dest);
            // Arrived (or as close as it can get) and facing the way it was told:
            // stand fast.
            if let Order::Move { to, facing } = u.order
                && u.pos.distance_sq(to) <= ARRIVED * ARRIVED
                && facing.is_none_or(|f| u.facing.dot(f) >= FACED)
            {
                u.order = Order::Hold;
            }
        }
    }

    fn apply_hits(&mut self, hits: &[Hit]) {
        let rules = self.era.rules.clone();
        let mut order: Vec<usize> = (0..hits.len()).collect();
        order.sort_by_key(|&k| hits[k].target); // stable: keeps insertion order per target
        let men_at_start: Vec<u32> = self.units.iter().map(|u| u.men).collect();
        for k in order {
            let h = hits[k];
            let supported = self.supported(h.target);
            let u = &self.units[h.target];
            if !u.active() {
                continue;
            }
            let discipline = self.era.unit_type(u.kind).discipline;
            let height_advantage = self.map.height_at(u.pos) - h.attacker_elevation;
            let mut losses = split_hits(h.casualties.min(u.men), &rules.combat, &mut self.rng);
            let caught = h.captured.min(u.men - losses.total());
            losses.add(split_pursuit(caught, &rules.combat, &mut self.rng));
            let shock = casualty_shock(
                &ShockInput {
                    losses: losses.total(),
                    men_before: men_at_start[h.target],
                    weapon_shock: if h.captured > 0 { Fx::ONE } else { h.weapon_shock },
                    aspect: h.aspect,
                    supported,
                    height_advantage,
                    discipline,
                },
                &rules,
            ) + direct_shock(h.direct_shock, supported, &rules.morale);
            let calm =
                u.last_hit.is_none_or(|t| Fx::from_int(i64::from(self.tick - t)) >= rules.morale.calm_after_secs);
            let surprise =
                if h.unseen && calm { surprise_shock(discipline, &rules.cohesion, &rules.morale) } else { Fx::ZERO };
            let shock = u.cohesion.shock(shock + surprise, &rules.cohesion);
            let tick = self.tick;
            let u = &mut self.units[h.target];
            u.men -= losses.total();
            u.losses.add(losses);
            u.morale = (u.morale - shock).max(Fx::ZERO);
            u.last_hit = Some(tick);
        }
    }

    /// Disorder and fatigue after this tick's marching, running, fighting or rest.
    fn update_cohesion(&mut self, intents: &[Intent]) {
        let era = self.era.clone();
        let weather = self.weather.map(|w| &era.weather(w).def);
        let rules = &era.rules;
        let tick = self.tick;
        for (u, it) in self.units.iter_mut().zip(intents) {
            if !u.active() {
                continue;
            }
            let under_fire =
                u.last_hit.is_some_and(|h| Fx::from_int(i64::from(tick - h)) < rules.morale.calm_after_secs);
            let activity = if u.melee_with.is_some() {
                Activity::Fighting
            } else if u.moving && it.running {
                Activity::Running
            } else if u.moving {
                Activity::Marching
            } else if under_fire || u.fire_target.is_some() || it.busy {
                Activity::Standing
            } else {
                Activity::Resting
            };
            let floor = u.formation.map_or(Fx::ZERO, |f| self.era.formation(f).disorder);
            u.cohesion.update(activity, floor, TICK_SECS, weather, &rules.cohesion);
        }
    }

    /// A friendly fighting unit stands close by.
    fn supported(&self, i: usize) -> bool {
        let u = &self.units[i];
        let r = self.era.rules.morale.support_radius;
        self.units.iter().any(|o| o.id != u.id && o.side == u.side && o.fighting() && o.pos.distance_sq(u.pos) <= r * r)
    }

    fn update_morale(&mut self, events: &mut Vec<Event>) {
        let rules = self.era.rules.morale.clone();
        let outcome = self.era.rules.outcome.clone();
        let tick = self.tick;
        let mut newly_routed = Vec::new();
        for i in 0..self.units.len() {
            if !self.units[i].active() {
                continue;
            }
            let enemy_near = self.enemy_near(i);
            let u = &self.units[i];
            let general = self.sides[u.side.index()].general;
            let near = |p: Vec2| u.pos.distance_sq(p) <= rules.leader_radius * rules.leader_radius;
            // The general, or one of his commanders.
            let leader_near = near(general) || self.leaders.iter().any(|l| l.side == u.side && near(l.pos));
            let cap = self.morale_cap(u.id);
            let input = RecoveryInput {
                seconds: TICK_SECS,
                under_fire: u.last_hit.is_some_and(|h| Fx::from_int(i64::from(tick - h)) < rules.calm_after_secs),
                enemy_near,
                routing: u.state == MoraleState::Routing,
                leader_near,
                cap,
            };
            let morale = recover(u.morale, &input, &rules);
            let state = morale_state(morale, u.state == MoraleState::Routing, &rules);
            let shattered = shattered(u.men, u.start_men, &outcome);
            let u = &mut self.units[i];
            u.morale = morale;
            if state != u.state {
                events.push(Event::MoraleChanged { side: u.side, unit: u.id, from: u.state, to: state });
                u.report_due = true;
                if state == MoraleState::Routing {
                    newly_routed.push(i);
                    u.times_routed = u.times_routed.saturating_add(1);
                    u.melee_with = None;
                    u.fire_target = None;
                }
                if state == MoraleState::Routing || u.state == MoraleState::Routing {
                    u.order = Order::Hold;
                }
                u.state = state;
            }
            if shattered {
                u.gone = Some(Gone::Shattered);
                u.melee_with = None;
                events.push(Event::UnitLost { side: u.side, unit: u.id, reason: Gone::Shattered });
                u.report_due = true;
            }
        }

        // A rout is contagious.
        for &r in &newly_routed {
            let (side, pos) = (self.units[r].side, self.units[r].pos);
            let radius = rules.support_radius;
            for i in 0..self.units.len() {
                let discipline = self.era.unit_type(self.units[i].kind).discipline;
                let o = &mut self.units[i];
                if o.side == side && o.fighting() && i != r && o.pos.distance_sq(pos) <= radius * radius {
                    o.morale = (o.morale - rout_contagion(discipline, &rules)).max(Fx::ZERO);
                }
            }
        }

        // Drop links to units that are gone or broken.
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let melee_over = u.melee_with.is_some_and(|m| !self.units[m.index()].fighting());
            let target_gone = match u.order {
                Order::Attack { target } => match self.picture_of(u.order_by).unit_of(target) {
                    Some(unit) => {
                        let e = &self.units[unit.index()];
                        let tags = self.tags(u.id);
                        let searched = !e.seen_by(u.side)
                            && self
                                .picture_of(u.order_by)
                                .contact(target)
                                .is_some_and(|c| u.pos.distance(c.pos) <= ARRIVED);
                        // Formed infantry can't catch running men; it halts rather than chase.
                        !e.active()
                            || searched
                            || (e.state == MoraleState::Routing
                                && gives_up_pursuit(tags, u.pos.distance(e.pos), &self.era.rules.movement))
                    }
                    None => true,
                },
                _ => false,
            };
            if melee_over {
                self.units[i].melee_with = None;
            }
            if target_gone {
                self.units[i].order = Order::Hold;
            }
        }
    }

    fn check_end(&mut self, events: &mut Vec<Event>) {
        let rules = &self.era.rules.outcome;
        let fighting: Vec<bool> = self
            .sides
            .iter()
            .map(|s| {
                self.units.iter().any(|u| u.side == s.id && u.fighting())
                    && army_holds(self.fighting_share(s.id), rules)
            })
            .collect();
        let (winner, reason) = if fighting.iter().any(|f| !f) {
            let standing: Vec<SideId> = self.sides.iter().filter(|s| fighting[s.id.index()]).map(|s| s.id).collect();
            (if standing.len() == 1 { Some(standing[0]) } else { None }, EndReason::ArmyBroken)
        } else if self.tick >= self.max_ticks {
            (self.leader_on_points(), EndReason::TimeUp)
        } else {
            return;
        };
        self.phase = Phase::Ended { winner };
        events.push(Event::BattleEnded { winner, reason });
    }

    /// On time-out, the side keeping the largest share of its men in fighting units
    /// wins, unless the next is close behind.
    fn leader_on_points(&self) -> Option<SideId> {
        let shares: Vec<Fx> = self.sides.iter().map(|s| self.fighting_share(s.id)).collect();
        points_winner(&shares, &self.era.rules.outcome).map(|i| self.sides[i].id)
    }
}

/// Whole ticks to cover `secs`, rounded up.
pub(crate) fn whole_secs(secs: Fx) -> u32 {
    let t = secs / TICK_SECS;
    (t.floor_int() + i64::from(!t.fract().is_zero())).clamp(0, i64::from(u32::MAX / 2)) as u32
}

/// Rotates a unit vector by `angle` radians (small angles; Taylor series).
fn rotate(v: Vec2, angle: Fx) -> Vec2 {
    let a2 = angle * angle;
    let cos = Fx::ONE - a2 / 2 + a2 * a2 / 24;
    let sin = angle - a2 * angle / 6 + a2 * a2 * angle / 120;
    Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}

/// Rotates `facing` towards `goal` by at most `max_angle` radians. Pure fixed-point
/// (Taylor series), so it is identical on every platform.
fn turn_towards(facing: Vec2, goal: Vec2, max_angle: Fx) -> Vec2 {
    let goal = goal.normalize_or_zero();
    if goal == Vec2::ZERO {
        return facing;
    }
    let a = max_angle.min(HALF_PI);
    let a2 = a * a;
    let cos = Fx::ONE - a2 / 2 + a2 * a2 / 24;
    let sin = a - a2 * a / 6 + a2 * a2 * a / 120;
    if facing.dot(goal) >= cos {
        return goal;
    }
    let s = if facing.cross(goal) >= Fx::ZERO { sin } else { -sin };
    Vec2::new(facing.x * cos - facing.y * s, facing.x * s + facing.y * cos).normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_is_gradual_and_lands_on_goal() {
        let north = Vec2::from_int(0, -1);
        let east = Vec2::from_int(1, 0);
        let step = HALF_PI / 10; // 9° per tick
        let mut f = north;
        let mut ticks = 0;
        while f != east {
            f = turn_towards(f, east, step);
            ticks += 1;
            assert!(ticks <= 11, "never reached the goal");
        }
        assert!(ticks >= 10);
        // Turning clockwise on screen (y down): north → east passes through north-east.
        let half = turn_towards(north, east, HALF_PI / 2);
        assert!(half.x > Fx::ZERO && half.y < Fx::ZERO);
    }
}
