//! Drills: a block's standing order to take up a formation by itself when it
//! sees a certain enemy, such as opening its ranks for elephants. A drill is
//! set beforehand and outlasts new orders until it fires, which it does once. It
//! is judged on what the block sees for itself, so the block can mistake what
//! it sees. Its general learns that it fired only from the block's next report,
//! or by watching it happen.

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::MoraleState;
use warcomputer::intel::estimate;

use crate::data::{FormationId, UnitTypeId};
use crate::event::Event;
use crate::step::whole_secs;
use crate::world::{Order, SideId, TARGET_HEIGHT, UnitId, World};

/// When the block sees `when`, it takes up `form`, then does `then`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Drill {
    pub when: Cue,
    /// The formation it takes up: one its type knows.
    pub form: FormationId,
    /// What it does once formed: a move or a guard, such as rallying on a
    /// standard. It holds when left out.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub then: Option<Order>,
}

/// What sets a drill off: an enemy the block sees for itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Cue {
    /// Tags of the type the block takes the enemy for, any of which will do:
    /// `["elephant"]`. Any enemy at all when empty.
    #[serde(default)]
    pub sees: Vec<String>,
    /// Only once the enemy is on the block's side of the line from the first
    /// point to the second, between them.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub across: Option<(Vec2, Vec2)>,
    /// Only within this many metres of the block.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional, type = "number"))]
    pub within: Option<Fx>,
}

/// What a general or commander knows of a block's drill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrillStatus {
    #[default]
    None,
    Armed,
    Fired,
}

impl World {
    /// Blocks armed with drills fire those whose cues they see. On each
    /// sighting pass. A block routing or locked hand to hand doesn't drill,
    /// and stays armed.
    pub(crate) fn fire_drills(&mut self) {
        let armed: Vec<usize> = (0..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                u.drill.is_some() && u.fighting() && u.state != MoraleState::Routing && u.melee_with.is_none()
            })
            .collect();
        for i in armed {
            if (0..self.units.len()).any(|j| self.cued(i, j)) {
                self.fire_drill(i);
            }
        }
    }

    /// Block `i` sees enemy block `j` as its drill's cue.
    fn cued(&self, i: usize, j: usize) -> bool {
        let (u, e) = (&self.units[i], &self.units[j]);
        let Some(cue) = u.drill.as_ref().map(|d| &d.when) else { return false };
        if e.side == u.side || !e.active() {
            return false;
        }
        let t = self.era.unit_type(u.kind);
        let conceal = self.era.terrain(self.map.terrain_at(e.pos)).conceal;
        let range = self.sight(t.sight * conceal);
        let d2 = u.pos.distance_sq(e.pos);
        if d2 > range * range || cue.within.is_some_and(|w| d2 > w * w) {
            return false;
        }
        if cue.across.is_some_and(|(from, to)| !crossed(from, to, u.pos, e.pos))
            || !self.map.line_of_sight(u.pos, t.eye_height, e.pos, TARGET_HEIGHT)
        {
            return false;
        }
        if cue.sees.is_empty() {
            return true;
        }
        let est = estimate(d2.sqrt(), range, t.scouting, &self.era.rules.intel);
        let kind = self.taken_for(u.id, j, est.type_confidence);
        self.era.unit_type(kind).tags.iter().any(|tag| cue.sees.contains(tag))
    }

    /// The type block `observer` takes enemy block `j` for, when it is this
    /// sure of it. Unsure, it may take it for another type sharing its first
    /// tag: each block always the same one, for each enemy, in each battle.
    fn taken_for(&self, observer: UnitId, j: usize, confidence: Fx) -> UnitTypeId {
        let e = &self.units[j];
        if confidence >= Fx::ratio(8, 10) {
            return e.kind;
        }
        let tag = self.era.unit_type(e.kind).tags.first();
        let similar: Vec<UnitTypeId> = (0..self.era.unit_types.len())
            .map(|k| UnitTypeId(k as u16))
            .filter(|&k| k != e.kind && self.era.unit_type(k).tags.first() == tag)
            .collect();
        let mut mix = (u64::from(observer.0) << 32 | u64::from(e.id.0)) ^ self.salt;
        mix = (mix ^ (mix >> 31)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        mix ^= mix >> 29;
        match similar.is_empty() || mix & 1 == 0 {
            true => e.kind,
            false => similar[(mix >> 1) as usize % similar.len()],
        }
    }

    /// Block `i` carries out its drill: takes up its formation, then its
    /// order, and has news for its next report.
    fn fire_drill(&mut self, i: usize) {
        let era = self.era.clone();
        let tick = self.tick;
        let u = &mut self.units[i];
        let Some(drill) = u.drill.take() else { return };
        u.drill_fired = true;
        if u.formation != Some(drill.form) {
            u.formation = Some(drill.form);
            u.formed_at = tick + whole_secs(era.formation(drill.form).form_secs);
            u.cohesion.re_form(&era.rules.cohesion);
        }
        u.order = drill.then.unwrap_or(Order::Hold);
        u.report_due = true;
    }

    /// What each side's general knows of his blocks' drills, leaving out
    /// those he knows of none.
    pub(crate) fn drills_known(&self) -> Vec<(SideId, UnitId, DrillStatus)> {
        self.pictures
            .iter()
            .enumerate()
            .flat_map(|(s, p)| p.own.iter().map(move |(&u, e)| (SideId(s as u8), u, e.drill)))
            .filter(|&(_, _, d)| d != DrillStatus::None)
            .collect()
    }

    /// News of drills that reached a general since `before`: an armed drill
    /// now known to have fired, or to have been cleared.
    pub(crate) fn drill_news(&self, before: &[(SideId, UnitId, DrillStatus)], events: &mut Vec<Event>) {
        for &(side, unit, was) in before {
            let now = self.pictures[side.index()].own.get(&unit).map_or(DrillStatus::None, |e| e.drill);
            if was == DrillStatus::Armed && now != DrillStatus::Armed {
                events.push(Event::DrillReported { side, unit, fired: now == DrillStatus::Fired });
            }
        }
    }
}

/// `enemy` stands on `block`'s side of the line from `from` to `to`, or on it,
/// between its ends.
fn crossed(from: Vec2, to: Vec2, block: Vec2, enemy: Vec2) -> bool {
    let d = to - from;
    let along = (enemy - from).dot(d);
    if d == Vec2::ZERO || along < Fx::ZERO || along > d.dot(d) {
        return false;
    }
    let (mine, theirs) = (d.cross(block - from), d.cross(enemy - from));
    mine.is_zero() || theirs.is_zero() || mine.is_negative() == theirs.is_negative()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_a_line_means_coming_over_to_the_block_between_its_ends() {
        let (from, to) = (Vec2::from_int(0, 100), Vec2::from_int(200, 100));
        let block = Vec2::from_int(100, 300);
        assert!(!crossed(from, to, block, Vec2::from_int(100, 50)), "still beyond it");
        assert!(crossed(from, to, block, Vec2::from_int(100, 150)), "over it");
        assert!(crossed(from, to, block, Vec2::from_int(100, 100)), "on it");
        assert!(!crossed(from, to, block, Vec2::from_int(400, 150)), "past its end");
        assert!(crossed(to, from, block, Vec2::from_int(100, 150)), "either way along");
    }
}
