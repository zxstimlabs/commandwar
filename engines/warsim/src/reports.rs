//! Reports: how a general learns what his own blocks are doing and what they
//! see. Each block reports at intervals, and sooner when it has news (orders
//! received, a change of heart, a new enemy in sight, leaving the field). Reports
//! travel over the block's links like orders, and can be lost the same ways.

use cw_math::Fx;
use warcomputer::links::{Transmission, transmit};

use crate::event::Event;
use crate::picture::Report;
use crate::world::{Courier, Message, SideId, UnitId, World};

impl World {
    /// Sends the reports that are due.
    pub(crate) fn send_reports(&mut self) {
        let command = &self.era.rules.command;
        let every = secs(command.report_every);
        let gap = secs(command.report_gap);
        let era = self.era.clone();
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
            let sightings = u
                .sighted
                .iter()
                .filter(|s| self.units[s.0 as usize].active())
                .map(|&(j, distance, sight, skill)| self.observation(j as usize, distance, sight, skill))
                .collect::<Vec<_>>();
            let report = Report { entry: self.snapshot(u.id), sightings, ack: u.ack_due };
            let (id, side, from) = (u.id, u.side, u.pos);
            let reported = u.sighted.iter().map(|s| self.units[s.0 as usize].id).collect();
            let u = &mut self.units[i];
            u.last_report = self.tick;
            u.report_due = false;
            u.ack_due = None;
            u.reported = reported;
            let to = self.side(side).general;
            for &link in &era.unit_type(self.unit(id).kind).link_ids {
                let route = self.route(side, to, id, era.link(link));
                if let Transmission::Sent { secs, captured } = transmit(era.link(link), &route, &mut self.rng) {
                    self.couriers.push(Courier {
                        id: self.next_courier,
                        side,
                        unit: id,
                        message: Message::Report(Box::new(report)),
                        from,
                        sent: self.tick,
                        arrives: self.tick + secs,
                        link,
                        captured_at: captured.then_some(self.tick + secs / 2),
                    });
                    self.next_courier += 1;
                    break;
                }
            }
        }
    }

    /// A report reaches `side`'s general.
    pub(crate) fn receive_report(
        &mut self,
        side: SideId,
        unit: UnitId,
        report: Report,
        link: crate::data::LinkId,
        events: &mut Vec<Event>,
    ) {
        let Report { mut entry, sightings, ack } = report;
        entry.arrived = self.tick;
        entry.by = Some(link);
        self.learn_own(unit, entry);
        for o in &sightings {
            self.observe(side, o);
        }
        if let Some(sent) = ack {
            let unacked = &mut self.pictures[side.index()].unacked;
            if unacked.get(&unit).is_some_and(|&(last, _)| last <= sent) {
                unacked.remove(&unit);
            }
            events.push(Event::OrderAcknowledged { side, unit });
        }
    }
}

fn secs(s: Fx) -> u32 {
    s.round_int().clamp(1, i64::from(u32::MAX / 2)) as u32
}
