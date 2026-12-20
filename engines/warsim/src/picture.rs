//! Each side's picture of the battle: what its general believes, as opposed to
//! the truth WarSim holds. Enemy blocks appear as contacts with ids of their own,
//! estimated positions and strengths and guessed types, so nothing a side is
//! shown reveals an enemy block's true identity.

use std::collections::BTreeMap;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::MoraleState;
use warcomputer::intel::{aged_error, estimate, lost};

use crate::data::{FormationId, UnitTypeId};
use crate::world::{SideId, UnitId, World};

/// An enemy contact, numbered by the side that sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ContactId(pub u32);

impl ContactId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// What a side believes about one enemy block, as of its last sighting.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Contact {
    pub id: ContactId,
    /// The block it really is. Never shown to the side.
    pub(crate) unit: UnitId,
    /// The type it is taken for, and how sure the observer was.
    pub kind: UnitTypeId,
    pub confidence: Fx,
    /// Where it was judged to stand, give or take `error` metres.
    pub pos: Vec2,
    pub error: Fx,
    pub facing: Vec2,
    /// Its strength, judged as a range.
    pub men_low: u32,
    pub men_high: u32,
    pub state: MoraleState,
    pub formation: Option<FormationId>,
    /// The tick it was last seen.
    pub seen: u32,
    /// How this observer misjudges this block, fixed when first seen so repeated
    /// sightings drift smoothly instead of jumping about: a direction for the
    /// position error, a lean for the strength (-1..1), and a type it may be
    /// mistaken for.
    bias: Vec2,
    bias_men: Fx,
    misread: Option<UnitTypeId>,
}

impl Contact {
    /// Its area of uncertainty at `tick`: it may have moved since.
    pub fn error_at(&self, tick: u32, world: &World) -> Fx {
        aged_error(self.error, Fx::from_int(i64::from(tick.saturating_sub(self.seen))), &world.era.rules.intel)
    }

    /// Unconfirmed for so long that it may be anywhere.
    pub fn lost_at(&self, tick: u32, world: &World) -> bool {
        lost(Fx::from_int(i64::from(tick.saturating_sub(self.seen))), &world.era.rules.intel)
    }

    /// The middle of its judged strength.
    pub fn men(&self) -> u32 {
        (self.men_low + self.men_high) / 2
    }
}

/// One side's picture.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Picture {
    /// Indexed by `ContactId`.
    pub contacts: Vec<Contact>,
    of_unit: BTreeMap<UnitId, ContactId>,
}

impl Picture {
    pub fn contact(&self, id: ContactId) -> Option<&Contact> {
        self.contacts.get(id.index())
    }

    /// The block a contact really is: for WarSim, and for hosts showing the truth
    /// once the battle is over.
    pub fn unit_of(&self, id: ContactId) -> Option<UnitId> {
        self.contact(id).map(|c| c.unit)
    }

    /// The contact a side has for an enemy block, if it has seen it.
    pub fn contact_of(&self, unit: UnitId) -> Option<ContactId> {
        self.of_unit.get(&unit).copied()
    }
}

impl World {
    pub fn picture(&self, side: SideId) -> &Picture {
        &self.pictures[side.index()]
    }

    /// `side` sees enemy block `j`, `distance` metres from its best observer,
    /// which could see it out to `sight` metres with `skill`.
    pub(crate) fn observe(&mut self, side: SideId, j: usize, distance: Fx, sight: Fx, skill: Fx) {
        let est = estimate(distance, sight, skill, &self.era.rules.intel);
        let u = &self.units[j];
        let id = match self.pictures[side.index()].contact_of(u.id) {
            Some(id) => id,
            None => {
                let rng = &mut self.intel_rng;
                let bias = Vec2::new(rng.range(-Fx::ONE, Fx::ONE), rng.range(-Fx::ONE, Fx::ONE));
                let bias_men = rng.range(-Fx::ONE, Fx::ONE);
                // A type sharing its first tag that it might be taken for.
                let tag = self.era.unit_type(u.kind).tags.first();
                let similar: Vec<UnitTypeId> = (0..self.era.unit_types.len())
                    .map(|k| UnitTypeId(k as u16))
                    .filter(|&k| k != u.kind && self.era.unit_type(k).tags.first() == tag)
                    .collect();
                let misread = (!similar.is_empty() && rng.chance(Fx::HALF))
                    .then(|| similar[(rng.next_u32() as usize) % similar.len()]);
                let picture = &mut self.pictures[side.index()];
                let id = ContactId(picture.contacts.len() as u32);
                picture.of_unit.insert(u.id, id);
                picture.contacts.push(Contact {
                    id,
                    unit: u.id,
                    kind: u.kind,
                    confidence: Fx::ONE,
                    pos: u.pos,
                    error: Fx::ZERO,
                    facing: u.facing,
                    men_low: u.men,
                    men_high: u.men,
                    state: u.state,
                    formation: u.formation,
                    seen: self.tick,
                    bias,
                    bias_men,
                    misread,
                });
                id
            }
        };
        let u = &self.units[j];
        let c = &mut self.pictures[side.index()].contacts[id.index()];
        let men = Fx::from_int(i64::from(u.men));
        let judged = men + men * c.bias_men * est.strength_spread * Fx::HALF;
        let count = |v: Fx| v.round_int().clamp(0, i64::from(u32::MAX)) as u32;
        c.kind = match c.misread {
            Some(other) if est.type_confidence < Fx::ratio(8, 10) => other,
            _ => u.kind,
        };
        c.confidence = est.type_confidence;
        c.pos = u.pos + c.bias * est.position_error;
        c.error = est.position_error;
        c.facing = u.facing;
        c.men_low = count(judged - judged * est.strength_spread);
        c.men_high = count(judged + judged * est.strength_spread).max(c.men_low);
        c.state = u.state;
        c.formation = u.formation;
        c.seen = self.tick;
    }
}
