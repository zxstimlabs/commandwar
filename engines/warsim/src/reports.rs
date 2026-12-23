//! Reports: how news travels up the chain of command. Each block reports to its
//! commander (or to the general, if it has none) at intervals, and sooner when it
//! has news: orders received, a change of heart, a new enemy in sight, leaving
//! the field. Each commander reports to his superior in turn, passing on what his
//! blocks told him and what he saw himself. Reports travel over links like
//! orders, and can be lost the same ways.

use cw_math::Fx;
use warcomputer::links::{Transmission, transmit};

use crate::data::LinkId;
use crate::event::Event;
use crate::picture::{Report, Source};
use crate::world::{Courier, LeaderId, Message, Post, World};

impl World {
    /// Sends the reports that are due.
    pub(crate) fn send_reports(&mut self) {
        let command = &self.era.rules.command;
        let every = secs(command.report_every);
        let gap = secs(command.report_gap);
        for i in 0..self.units.len() {
            let u = &self.units[i];
            // A block that has left the field gets one last word out.
            if !u.active() && !u.report_due {
                continue;
            }
            let since = self.tick.saturating_sub(u.last_report);
            let news = u.report_due || u.sighted.iter().any(|s| !u.reported.contains(&self.units[s.0 as usize].id));
            if since < every && !(news && since >= gap) {
                continue;
            }
            // Fighting it, or under or giving its fire, tells it apart.
            let engaged = |j: usize| {
                let e = &self.units[j];
                u.melee_with == Some(e.id) || u.fire_target == Some(e.id) || e.fire_target == Some(u.id)
            };
            let sightings = u
                .sighted
                .iter()
                .filter(|s| self.units[s.0 as usize].active())
                .map(|&(j, distance, sight, skill)| {
                    self.observation(j as usize, distance, sight, skill, engaged(j as usize))
                })
                .collect();
            let report =
                Report { own: vec![(u.id, self.snapshot(u.id))], leaders: Vec::new(), sightings, ack: u.ack_due };
            let id = u.id;
            let reported = u.sighted.iter().map(|s| self.units[s.0 as usize].id).collect();
            let u = &mut self.units[i];
            u.last_report = self.tick;
            u.report_due = false;
            u.ack_due = None;
            u.reported = reported;
            let links = self.unit_type(id).link_ids.clone();
            self.report(Post::Unit(id), report, &links);
        }
        for l in 0..self.leaders.len() {
            let leader = &self.leaders[l];
            let since = self.tick.saturating_sub(leader.last_report);
            if since < every && !(leader.report_due && since >= gap) {
                continue;
            }
            let last = leader.last_report;
            let picture = &leader.picture;
            // What reached him, or he saw, since he last reported.
            let own = picture.own.iter().filter(|(_, e)| e.arrived >= last).map(|(&u, e)| (u, e.clone())).collect();
            let id = LeaderId(l as u8);
            let mut leaders: Vec<_> = picture
                .leaders
                .iter()
                .filter(|&(&k, e)| k != id && e.arrived >= last)
                .map(|(&k, e)| (k, e.clone()))
                .collect();
            leaders.push((id, self.leader_snapshot(id)));
            let mut sightings: Vec<_> = leader
                .sighted
                .iter()
                .filter(|s| self.units[s.0 as usize].active())
                .map(|&(j, distance, sight, skill)| self.observation(j as usize, distance, sight, skill, false))
                .collect();
            // What his blocks told him of enemies he doesn't see himself, and
            // of those a block told apart when he can't.
            let rules = &self.era.rules.intel;
            let passed: Vec<_> = leader
                .passing_on
                .values()
                .filter(|o| match sightings.iter().find(|s| s.unit == o.unit) {
                    None => true,
                    Some(own) => o.tells_apart(rules) && !own.tells_apart(rules),
                })
                .cloned()
                .collect();
            sightings.extend(passed);
            let report = Report { own, leaders, sightings, ack: leader.ack_due };
            let leader = &mut self.leaders[l];
            leader.last_report = self.tick;
            leader.report_due = false;
            leader.ack_due = None;
            leader.passing_on.clear();
            let links = self.era.command_links.clone();
            self.report(Post::Leader(id), report, &links);
        }
    }

    /// Sends `report` from `from` to its superior over the first of `links` that
    /// gets through.
    fn report(&mut self, from: Post, report: Report, links: &[LinkId]) {
        let to = self.superior(from);
        let era = self.era.clone();
        for &link in links {
            let route = self.route(from, to, era.link(link));
            if let Transmission::Sent { secs, captured } = transmit(era.link(link), &route, &mut self.rng) {
                self.couriers.push(Courier {
                    id: self.next_courier,
                    side: self.side_of(from),
                    from,
                    to,
                    message: Message::Report(Box::new(report)),
                    start: self.pos_of(from),
                    sent: self.tick,
                    arrives: self.tick + secs,
                    link,
                    captured_at: captured.then_some(self.tick + secs / 2),
                });
                self.next_courier += 1;
                return;
            }
        }
    }

    /// A report from `from` reaches `to`.
    pub(crate) fn receive_report(
        &mut self,
        to: Post,
        from: Post,
        report: Report,
        link: LinkId,
        events: &mut Vec<Event>,
    ) {
        let Report { own, leaders, sightings, ack } = report;
        let tick = self.tick;
        let mut news = false;
        for (unit, mut entry) in own {
            let had = self.picture_of(to).own.get(&unit);
            news |= had.is_none_or(|e| e.state != entry.state || e.gone != entry.gone);
            entry.arrived = tick;
            entry.by = Some(link);
            self.learn_own(to, unit, entry);
        }
        for (leader, mut entry) in leaders {
            entry.arrived = tick;
            entry.by = Some(link);
            self.learn_leader(to, leader, entry);
        }
        for o in &sightings {
            // A block not seen before, or now told apart, is news.
            let seen = self.picture_of(to).contact_of(o.unit).is_some();
            let apart = self.picture_of(to).block_of(o.unit).is_some();
            self.observe(to, o, Source::Report);
            news |= !seen || (!apart && self.picture_of(to).block_of(o.unit).is_some());
        }
        if let Post::Leader(l) = to {
            let l = &mut self.leaders[l.index()];
            for o in sightings {
                if l.passing_on.get(&o.unit).is_none_or(|p| p.seen <= o.seen) {
                    l.passing_on.insert(o.unit, o);
                }
            }
            l.report_due |= news;
        }
        let Some(sent) = ack else { return };
        let unacked = &mut self.picture_mut(to).unacked;
        if unacked.get(&from).is_some_and(|&(last, _)| last <= sent) {
            unacked.remove(&from);
        }
        let side = self.side_of(to);
        let by = match to {
            Post::Leader(l) => Some(l),
            _ => None,
        };
        match from {
            Post::Unit(unit) => events.push(Event::OrderAcknowledged { side, unit, by }),
            Post::Leader(leader) => events.push(Event::DirectiveAcknowledged { side, leader, by }),
            Post::General(_) => {}
        }
    }
}

fn secs(s: Fx) -> u32 {
    s.round_int().clamp(1, i64::from(u32::MAX / 2)) as u32
}
