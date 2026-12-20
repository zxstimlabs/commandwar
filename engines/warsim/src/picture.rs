//! Pictures of the battle: what a general, or one of his commanders, believes,
//! as opposed to the truth WarSim holds. Enemy blocks appear as contacts with ids
//! of their own, estimated positions and strengths and guessed types, so nothing
//! a side is shown reveals an enemy block's true identity. The side's own blocks
//! and commanders are in the fog too: each is known as of its last report, or
//! live while the picture's holder can see it himself.

use std::collections::BTreeMap;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::MoraleState;
use warcomputer::cohesion::Cohesion;
use warcomputer::intel::{aged_error, estimate, lost};

use crate::data::{FormationId, LinkId, UnitTypeId};
use crate::directive::Directive;
use crate::world::{Gone, LeaderId, Order, Post, SideId, UnitId, World};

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

/// What a general or commander believes about one of his side's blocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnEntry {
    /// The command it was in; `None` for the general's own.
    pub leader: Option<LeaderId>,
    pub pos: Vec2,
    pub facing: Vec2,
    pub men: u32,
    pub morale: Fx,
    pub state: MoraleState,
    pub cohesion: Cohesion,
    pub formation: Option<FormationId>,
    /// The order it was carrying out; see `Picture::order_of`.
    pub(crate) order: Order,
    /// The block its attack order was aimed at, and the one it was firing at.
    pub(crate) target: Option<UnitId>,
    pub(crate) firing: Option<UnitId>,
    pub ammo: Option<Fx>,
    pub in_melee: bool,
    pub times_routed: u8,
    pub gone: Option<Gone>,
    /// The tick all this was true.
    pub seen: u32,
    /// The tick it reached the picture's holder.
    pub arrived: u32,
    /// The link its report came by; `None` when the holder saw it himself.
    pub by: Option<LinkId>,
}

/// What a general or commander believes about one of his side's commanders.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LeaderEntry {
    pub pos: Vec2,
    /// The directive he was carrying out, and how many were waiting.
    pub directive: Option<Directive>,
    pub waiting: u8,
    pub seen: u32,
    pub arrived: u32,
    pub by: Option<LinkId>,
}

/// What an observer saw of one enemy block, kept until it reaches the general.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub(crate) unit: UnitId,
    pub(crate) kind: UnitTypeId,
    pub(crate) pos: Vec2,
    pub(crate) facing: Vec2,
    pub(crate) men: u32,
    pub(crate) state: MoraleState,
    pub(crate) formation: Option<FormationId>,
    /// How far off the observer was, how far it could have seen this block, and
    /// its skill.
    pub(crate) distance: Fx,
    pub(crate) sight: Fx,
    pub(crate) skill: Fx,
    /// The tick it was seen.
    pub(crate) seen: u32,
}

/// A report to a superior: how the sender stands, what it sees of the enemy, the
/// order or directive it is acknowledging (by the tick that was sent), and, from
/// a commander, the news his own blocks and commanders sent him.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub own: Vec<(UnitId, OwnEntry)>,
    pub leaders: Vec<(LeaderId, LeaderEntry)>,
    pub sightings: Vec<Observation>,
    pub ack: Option<u32>,
}

/// What one general or commander believes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Picture {
    /// Indexed by `ContactId`.
    pub contacts: Vec<Contact>,
    of_unit: BTreeMap<UnitId, ContactId>,
    /// The side's own blocks, as last reported or seen.
    pub own: BTreeMap<UnitId, OwnEntry>,
    /// The side's commanders, as last reported or seen.
    pub leaders: BTreeMap<LeaderId, LeaderEntry>,
    /// Orders and directives sent and not yet acknowledged, by addressee: the
    /// tick each went out, and the tick by which an acknowledgement should be back.
    pub(crate) unacked: BTreeMap<Post, (u32, u32)>,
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

    /// An order or directive to `post` is on its way or unanswered, and not yet
    /// overdue.
    pub fn awaiting(&self, post: Post, tick: u32) -> bool {
        self.unacked.get(&post).is_some_and(|&(_, by)| tick <= by)
    }

    /// A block's order as this picture's holder would put it: an attack on an
    /// enemy he has no contact for reads as holding.
    pub fn order_of(&self, e: &OwnEntry) -> Order {
        match e.order {
            Order::Attack { .. } => match e.target.and_then(|t| self.contact_of(t)) {
                Some(target) => Order::Attack { target },
                None => Order::Hold,
            },
            order => order,
        }
    }

    /// The contact a block was firing at, if the holder has one for it.
    pub fn firing_at(&self, e: &OwnEntry) -> Option<ContactId> {
        e.firing.and_then(|t| self.contact_of(t))
    }
}

impl World {
    pub fn picture(&self, side: SideId) -> &Picture {
        &self.pictures[side.index()]
    }

    /// Block `unit` as it stands now, as its superiors would have it.
    pub(crate) fn snapshot(&self, unit: UnitId) -> OwnEntry {
        let u = self.unit(unit);
        let target = match u.order {
            Order::Attack { target } => self.picture_of(u.order_by).unit_of(target),
            _ => None,
        };
        OwnEntry {
            leader: u.leader,
            pos: u.pos,
            facing: u.facing,
            men: u.men,
            morale: u.morale,
            state: u.state,
            cohesion: u.cohesion,
            formation: u.formation,
            order: u.order,
            target,
            firing: u.fire_target,
            ammo: u.ammo,
            in_melee: u.melee_with.is_some(),
            times_routed: u.times_routed,
            gone: u.gone,
            seen: self.tick,
            arrived: self.tick,
            by: None,
        }
    }

    /// The holder of a picture learns how one of his side's blocks stood, unless
    /// he knows better.
    pub(crate) fn learn_own(&mut self, holder: Post, unit: UnitId, entry: OwnEntry) {
        let own = &mut self.picture_mut(holder).own;
        if own.get(&unit).is_none_or(|e| e.seen <= entry.seen) {
            own.insert(unit, entry);
        }
    }

    /// Commander `leader` as he stands now.
    pub(crate) fn leader_snapshot(&self, leader: LeaderId) -> LeaderEntry {
        let l = self.leader(leader);
        LeaderEntry {
            pos: l.pos,
            directive: l.directive,
            waiting: l.waiting.len().min(255) as u8,
            seen: self.tick,
            arrived: self.tick,
            by: None,
        }
    }

    /// The holder of a picture learns where one of his side's commanders stood,
    /// unless he knows better.
    pub(crate) fn learn_leader(&mut self, holder: Post, leader: LeaderId, entry: LeaderEntry) {
        let leaders = &mut self.picture_mut(holder).leaders;
        if leaders.get(&leader).is_none_or(|e| e.seen <= entry.seen) {
            leaders.insert(leader, entry);
        }
    }

    /// What an observer `distance` metres off, which could see enemy block `j` out
    /// to `sight` metres with `skill`, sees of it now.
    pub(crate) fn observation(&self, j: usize, distance: Fx, sight: Fx, skill: Fx) -> Observation {
        let u = &self.units[j];
        Observation {
            unit: u.id,
            kind: u.kind,
            pos: u.pos,
            facing: u.facing,
            men: u.men,
            state: u.state,
            formation: u.formation,
            distance,
            sight,
            skill,
            seen: self.tick,
        }
    }

    /// The holder of a picture learns of an enemy block from an observation,
    /// unless he has a newer sighting of it.
    pub(crate) fn observe(&mut self, holder: Post, o: &Observation) {
        let est = estimate(o.distance, o.sight, o.skill, &self.era.rules.intel);
        let u = o;
        let id = match self.picture_of(holder).contact_of(u.unit) {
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
                let picture = self.picture_mut(holder);
                let id = ContactId(picture.contacts.len() as u32);
                picture.of_unit.insert(u.unit, id);
                picture.contacts.push(Contact {
                    id,
                    unit: u.unit,
                    kind: u.kind,
                    confidence: Fx::ONE,
                    pos: u.pos,
                    error: Fx::ZERO,
                    facing: u.facing,
                    men_low: u.men,
                    men_high: u.men,
                    state: u.state,
                    formation: u.formation,
                    seen: u.seen,
                    bias,
                    bias_men,
                    misread,
                });
                id
            }
        };
        let c = &mut self.picture_mut(holder).contacts[id.index()];
        if c.seen > u.seen {
            return;
        }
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
        c.seen = u.seen;
    }
}
