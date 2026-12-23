//! Pictures of the battle: what a general, or one of his commanders, believes,
//! as opposed to the truth WarSim holds. Enemy blocks appear as contacts with ids
//! of their own, estimated positions and strengths and guessed types, so nothing
//! a side is shown reveals an enemy block's true identity. The side's own blocks
//! and commanders are in the fog too: each is known as of its last report, or
//! live while the picture's holder can see it himself.
//!
//! A contact is one block, told apart from its neighbours by a clear enough
//! sighting, or a group seen only from afar: blocks standing close together,
//! seemingly some number of them, which can't be attacked until someone tells
//! them apart (`IntelRules::resolve`). Behind the contacts the
//! picture keeps what it judged of each enemy block, which nothing shows.

use std::collections::BTreeMap;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::cohesion::Cohesion;
use warcomputer::intel::{Estimate, aged_error, count, estimate, lost, resolves};
use warcomputer::{IntelRules, MoraleState};

use crate::data::{FormationId, LinkId, ReportDef, UnitTypeId};
use crate::directive::Directive;
use crate::drill::DrillStatus;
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

/// Where a contact's latest news came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// The picture's holder saw it himself.
    Seen,
    /// A block's or a commander's report.
    Report,
    /// The briefing, before the battle began.
    Briefing,
}

/// What a side believes about one enemy block, or a group of blocks it can't
/// tell apart, as of its latest news.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Contact {
    pub id: ContactId,
    /// The blocks it really is: one when told apart. Never shown to the side.
    pub(crate) units: Vec<UnitId>,
    /// A group not told apart: how many blocks it seems to hold, always a
    /// range. `None` for one block, which alone can be attacked.
    pub blocks: Option<(u32, u32)>,
    /// The type it is taken for, and how sure the observer was. For a group,
    /// the type most of it is taken for, less sure the more mixed it seems.
    pub kind: UnitTypeId,
    pub confidence: Fx,
    /// Where it was judged to stand, give or take `error` metres.
    pub pos: Vec2,
    pub error: Fx,
    /// Zero when unknown: a briefing, or a group facing several ways.
    pub facing: Vec2,
    /// Its strength, judged as a range.
    pub men_low: u32,
    pub men_high: u32,
    pub state: MoraleState,
    pub formation: Option<FormationId>,
    /// The tick it was last seen.
    pub seen: u32,
    /// How old that news already was when the battle began, in seconds: a
    /// briefing's age. Its age at `tick` is `tick − seen + before`.
    pub before: u32,
    pub source: Source,
    /// The tick its latest news reached the picture's holder.
    pub arrived: u32,
    /// The group it was told apart from, or split away from.
    pub from: Option<ContactId>,
    /// Told apart into blocks, or its blocks have gone to other contacts: no
    /// longer part of the picture.
    pub ended: bool,
    /// Which way this holder misjudges a group's count, −1..1.
    lean: Fx,
}

impl Contact {
    /// Its area of uncertainty at `tick`: it may have moved since.
    pub fn error_at(&self, tick: u32, world: &World) -> Fx {
        aged_error(self.error, Fx::from_int(i64::from(tick.saturating_sub(self.seen))), &world.era.rules.intel)
    }

    /// Unconfirmed for so long that it may be anywhere. A briefing's age
    /// counts from the start of the battle: its error already allows for it.
    pub fn lost_at(&self, tick: u32, world: &World) -> bool {
        lost(Fx::from_int(i64::from(tick.saturating_sub(self.seen))), &world.era.rules.intel)
    }

    /// How old its news is at `tick`, in seconds.
    pub fn age_at(&self, tick: u32) -> u32 {
        tick.saturating_sub(self.seen).saturating_add(self.before)
    }

    /// The middle of its judged strength.
    pub fn men(&self) -> u32 {
        (self.men_low + self.men_high) / 2
    }

    /// A group of blocks not told apart.
    pub fn is_group(&self) -> bool {
        self.blocks.is_some()
    }
}

/// What a picture's holder judged of one enemy block at its latest news. A
/// contact is made from these.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Track {
    kind: UnitTypeId,
    confidence: Fx,
    pos: Vec2,
    error: Fx,
    facing: Vec2,
    men_low: u32,
    men_high: u32,
    state: MoraleState,
    formation: Option<FormationId>,
    seen: u32,
    before: u32,
    source: Source,
    arrived: u32,
    /// How loosely it was judged: `Estimate::strength_spread`.
    spread: Fx,
    /// How this observer misjudges this block, fixed when first seen so repeated
    /// sightings drift smoothly instead of jumping about: a direction for the
    /// position error, a lean for the strength (-1..1), and a type it may be
    /// mistaken for.
    bias: Vec2,
    bias_men: Fx,
    misread: Option<UnitTypeId>,
}

impl Track {
    /// What a sighting `o`, judged as well as `est`, makes of the block.
    fn judge(&mut self, o: &Observation, est: &Estimate, source: Source, arrived: u32) {
        let men = Fx::from_int(i64::from(o.men));
        let judged = men + men * self.bias_men * est.strength_spread * Fx::HALF;
        let count = |v: Fx| v.round_int().clamp(0, i64::from(u32::MAX)) as u32;
        self.kind = match self.misread {
            Some(other) if est.type_confidence < Fx::ratio(8, 10) => other,
            _ => o.kind,
        };
        self.confidence = est.type_confidence;
        self.pos = o.pos + self.bias * est.position_error;
        self.error = est.position_error;
        self.facing = o.facing;
        self.men_low = count(judged - judged * est.strength_spread);
        self.men_high = count(judged + judged * est.strength_spread).max(self.men_low);
        self.state = o.state;
        self.formation = o.formation;
        self.seen = o.seen;
        self.before = 0;
        self.source = source;
        self.arrived = arrived;
        self.spread = est.strength_spread;
    }

    /// Newer news first: seen later, or as late but fresher, or heard later.
    fn newer(&self, other: &Track) -> bool {
        (self.seen, std::cmp::Reverse(self.before), self.arrived)
            > (other.seen, std::cmp::Reverse(other.before), other.arrived)
    }
}

/// A report in a side's briefing as it was given. It stays all battle, after
/// its contact has ended.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Briefing {
    /// The group it made in the side's pictures.
    pub contact: ContactId,
    /// Who it came from, and how old it was when the battle began, in seconds.
    pub by: String,
    pub age: u32,
    /// The type it gave, where, and give or take how far.
    pub kind: UnitTypeId,
    pub pos: Vec2,
    pub error: Fx,
    /// How many men it said, if it did.
    pub men: Option<(u32, u32)>,
    /// How many blocks the group seemed to hold.
    pub blocks: (u32, u32),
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
    /// Its drill: none, armed, or fired.
    #[serde(default)]
    pub drill: DrillStatus,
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
    /// The observer was fighting it, firing at it or under its fire: close
    /// enough to tell it apart, however far off.
    #[serde(default)]
    pub(crate) engaged: bool,
    /// The tick it was seen.
    pub(crate) seen: u32,
}

impl Observation {
    /// Close enough, or engaged, to tell the block apart from its neighbours.
    pub(crate) fn tells_apart(&self, rules: &IntelRules) -> bool {
        self.engaged || resolves(self.distance, self.sight, self.skill, rules)
    }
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
    /// Indexed by `ContactId`; ended ones included, so ids stay put.
    pub contacts: Vec<Contact>,
    /// The contact each enemy block seen is part of.
    of_unit: BTreeMap<UnitId, ContactId>,
    /// What was judged of each enemy block seen.
    #[serde(default)]
    tracks: BTreeMap<UnitId, Track>,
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

    /// The block a contact really is, if it is one block in the picture: for
    /// WarSim, and for hosts showing the truth once the battle is over.
    pub fn unit_of(&self, id: ContactId) -> Option<UnitId> {
        self.contact(id).filter(|c| !c.is_group() && !c.ended).map(|c| c.units[0])
    }

    /// The blocks a contact really is: one, or a group's.
    pub fn units_of(&self, id: ContactId) -> &[UnitId] {
        self.contact(id).map_or(&[], |c| &c.units[..])
    }

    /// The contact an enemy block is part of, if the side has seen it: the
    /// block alone, or a group it is in.
    pub fn contact_of(&self, unit: UnitId) -> Option<ContactId> {
        self.of_unit.get(&unit).copied()
    }

    /// The contact for an enemy block told apart from its neighbours.
    pub fn block_of(&self, unit: UnitId) -> Option<ContactId> {
        self.contact_of(unit).filter(|&c| self.unit_of(c).is_some())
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
            Order::Attack { .. } => match e.target.and_then(|t| self.block_of(t)) {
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
            drill: match (&u.drill, u.drill_fired) {
                (Some(_), _) => DrillStatus::Armed,
                (None, true) => DrillStatus::Fired,
                (None, false) => DrillStatus::None,
            },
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
    /// to `sight` metres with `skill`, sees of it now. `engaged`: the observer
    /// is fighting it, or under or giving its fire.
    pub(crate) fn observation(&self, j: usize, distance: Fx, sight: Fx, skill: Fx, engaged: bool) -> Observation {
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
            engaged,
            seen: self.tick,
        }
    }

    /// The holder of a picture learns of an enemy block from an observation,
    /// unless he has newer news of it.
    pub(crate) fn observe(&mut self, holder: Post, o: &Observation, source: Source) {
        let era = self.era.clone();
        let rules = &era.rules.intel;
        let est = estimate(o.distance, o.sight, o.skill, rules);
        if !self.picture_of(holder).tracks.contains_key(&o.unit) {
            let track = self.new_track(o.unit);
            self.picture_mut(holder).tracks.insert(o.unit, track);
        }
        let tick = self.tick;
        let apart = o.tells_apart(rules);
        let track = self.picture_mut(holder).tracks.get_mut(&o.unit).expect("just made");
        if track.seen > o.seen {
            // Older than what he has, but it may still tell the block apart:
            // a report from the block it was firing on, say.
            if apart {
                self.place(holder, o.unit, true);
            }
            return;
        }
        track.judge(o, &est, source, tick);
        self.place(holder, o.unit, apart);
    }

    /// `side`'s general and commanders learn their briefing: each report a
    /// group of the `units` it is about, judged only as the report says.
    pub(crate) fn brief(&mut self, side: SideId, reports: Vec<(Vec<UnitId>, ReportDef)>) {
        let general = Post::General(side);
        let era = self.era.clone();
        let rules = &era.rules.intel;
        let mut briefing = Vec::new();
        for (units, r) in reports {
            let n = units.len() as u32;
            let given = r.kind.as_deref().and_then(|k| era.unit_type_id(k));
            for (k, &u) in units.iter().enumerate() {
                let mut t = self.new_track(u);
                t.kind = given.unwrap_or(t.kind);
                t.confidence = Fx::ONE - rules.type_error;
                t.pos = r.pos;
                t.error = r.error;
                t.before = r.age;
                t.source = Source::Briefing;
                t.spread = rules.strength_error;
                (t.men_low, t.men_high) = match r.men {
                    // Shared out, so the group says what the report did.
                    Some((low, high)) => {
                        let part = |v: u32| v / n + u32::from((k as u32) < v % n);
                        (part(low), part(high))
                    }
                    // A block of that type at its usual strength, loosely.
                    None => {
                        let usual = Fx::from_int(i64::from(era.unit_type(t.kind).men));
                        let count = |v: Fx| v.round_int().clamp(0, i64::from(u32::MAX)) as u32;
                        (count(usual - usual * t.spread), count(usual + usual * t.spread))
                    }
                };
                self.picture_mut(general).tracks.insert(u, t);
            }
            let contact = self.new_contact(general, units, true, None);
            let c = &self.picture_of(general).contacts[contact.index()];
            briefing.push(Briefing {
                contact,
                by: r.by,
                age: r.age,
                kind: c.kind,
                pos: r.pos,
                error: r.error,
                men: r.men,
                blocks: c.blocks.expect("a group"),
            });
        }
        // His commanders start knowing what he does of the enemy.
        let picture = self.picture_of(general).clone();
        for l in self.leaders.iter_mut().filter(|l| l.side == side) {
            l.picture = picture.clone();
        }
        self.sides[side.index()].briefing = briefing;
    }

    /// A fresh track for an enemy block, with how this holder will misjudge it.
    fn new_track(&mut self, unit: UnitId) -> Track {
        let kind = self.unit(unit).kind;
        let rng = &mut self.intel_rng;
        let bias = Vec2::new(rng.range(-Fx::ONE, Fx::ONE), rng.range(-Fx::ONE, Fx::ONE));
        let bias_men = rng.range(-Fx::ONE, Fx::ONE);
        // A type sharing its first tag that it might be taken for.
        let tag = self.era.unit_type(kind).tags.first();
        let similar: Vec<UnitTypeId> = (0..self.era.unit_types.len())
            .map(|k| UnitTypeId(k as u16))
            .filter(|&k| k != kind && self.era.unit_type(k).tags.first() == tag)
            .collect();
        let misread =
            (!similar.is_empty() && rng.chance(Fx::HALF)).then(|| similar[(rng.next_u32() as usize) % similar.len()]);
        Track {
            kind,
            confidence: Fx::ONE,
            pos: self.unit(unit).pos,
            error: Fx::ZERO,
            facing: Vec2::ZERO,
            men_low: 0,
            men_high: 0,
            state: MoraleState::Steady,
            formation: None,
            seen: 0,
            before: 0,
            source: Source::Seen,
            arrived: 0,
            spread: Fx::ZERO,
            bias,
            bias_men,
            misread,
        }
    }

    /// Puts an enemy block whose track has news in the right contact: alone
    /// when this news tells it `apart`, else in a group with its neighbours. A
    /// block told apart stays alone until it is lost.
    fn place(&mut self, holder: Post, unit: UnitId, apart: bool) {
        let tick = self.tick;
        let current =
            self.picture_of(holder).contact_of(unit).filter(|c| !self.picture_of(holder).contacts[c.index()].ended);
        let Some(c) = current else {
            match apart {
                true => _ = self.new_contact(holder, vec![unit], false, None),
                false => self.join_group(holder, unit, None),
            }
            return;
        };
        let contact = &self.picture_of(holder).contacts[c.index()];
        if !contact.is_group() {
            if apart || !contact.lost_at(tick, self) {
                self.refresh(holder, c);
                return;
            }
            // Lost, and now seen again only from afar.
            self.picture_mut(holder).contacts[c.index()].ended = true;
            self.picture_mut(holder).of_unit.remove(&unit);
            self.join_group(holder, unit, None);
            return;
        }
        if apart {
            self.leave(holder, unit, c);
            self.new_contact(holder, vec![unit], false, Some(c));
        } else if self.strays(holder, unit, c) {
            self.leave(holder, unit, c);
            self.join_group(holder, unit, Some(c));
        }
        self.refresh(holder, c);
    }

    /// An enemy block seen from afar joins the nearest group of its army with a
    /// block within `group_gap` of it, or becomes a group of its own.
    fn join_group(&mut self, holder: Post, unit: UnitId, from: Option<ContactId>) {
        let gap = self.era.rules.intel.group_gap;
        let side = self.unit(unit).side;
        let picture = self.picture_of(holder);
        let at = picture.tracks[&unit].pos;
        let mut best: Option<(Fx, ContactId)> = None;
        for c in picture.contacts.iter().filter(|c| c.is_group() && !c.ended) {
            if c.units.first().is_none_or(|&u| self.unit(u).side != side) {
                continue;
            }
            for u in &c.units {
                let d = picture.tracks[u].pos.distance(at);
                if d <= gap && best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, c.id));
                }
            }
        }
        match best {
            Some((_, c)) => {
                let picture = self.picture_mut(holder);
                picture.contacts[c.index()].units.push(unit);
                picture.of_unit.insert(unit, c);
                self.refresh(holder, c);
            }
            None => _ = self.new_contact(holder, vec![unit], true, from),
        }
    }

    /// A group's block now stands more than `group_gap` from all the others.
    fn strays(&self, holder: Post, unit: UnitId, c: ContactId) -> bool {
        let gap = self.era.rules.intel.group_gap;
        let picture = self.picture_of(holder);
        let at = picture.tracks[&unit].pos;
        let mut others = picture.contacts[c.index()].units.iter().filter(|&&u| u != unit).peekable();
        others.peek().is_some() && others.all(|u| picture.tracks[u].pos.distance(at) > gap)
    }

    /// An enemy block leaves the contact it was in.
    fn leave(&mut self, holder: Post, unit: UnitId, c: ContactId) {
        let picture = self.picture_mut(holder);
        picture.contacts[c.index()].units.retain(|&u| u != unit);
        picture.of_unit.remove(&unit);
    }

    /// A new contact for `units`: a group, or one block told apart.
    pub(crate) fn new_contact(
        &mut self,
        holder: Post,
        units: Vec<UnitId>,
        group: bool,
        from: Option<ContactId>,
    ) -> ContactId {
        // Only a group has a count to misjudge, so battles where every block is
        // told apart draw what they always did.
        let lean = if group { self.intel_rng.range(-Fx::ONE, Fx::ONE) } else { Fx::ZERO };
        let picture = self.picture_mut(holder);
        let id = ContactId(picture.contacts.len() as u32);
        let t = &picture.tracks[&units[0]];
        picture.contacts.push(Contact {
            id,
            units: Vec::new(),
            blocks: group.then_some((1, 2)),
            kind: t.kind,
            confidence: t.confidence,
            pos: t.pos,
            error: t.error,
            facing: t.facing,
            men_low: t.men_low,
            men_high: t.men_high,
            state: t.state,
            formation: t.formation,
            seen: t.seen,
            before: t.before,
            source: t.source,
            arrived: t.arrived,
            from,
            ended: false,
            lean,
        });
        for &u in &units {
            picture.of_unit.insert(u, id);
        }
        picture.contacts[id.index()].units = units;
        self.refresh(holder, id);
        id
    }

    /// Makes a contact again from its blocks' tracks. A group loses blocks that
    /// have left the battle, and ends when none is left.
    pub(crate) fn refresh(&mut self, holder: Post, c: ContactId) {
        let era = self.era.clone();
        let active: Vec<bool> =
            self.picture_of(holder).contacts[c.index()].units.iter().map(|&u| self.unit(u).active()).collect();
        let picture = self.picture_mut(holder);
        let contact = &mut picture.contacts[c.index()];
        if contact.is_group() {
            let mut keep = active.iter();
            let gone: Vec<UnitId> =
                contact.units.iter().copied().filter(|_| !keep.next().copied().unwrap_or(true)).collect();
            contact.units.retain(|u| !gone.contains(u));
            for u in gone {
                picture.of_unit.remove(&u);
            }
        }
        let contact = &mut picture.contacts[c.index()];
        if contact.units.is_empty() {
            contact.ended = true;
            return;
        }
        let tracks: Vec<&Track> = contact.units.iter().map(|u| &picture.tracks[u]).collect();
        let latest = tracks.iter().copied().reduce(|a, b| if b.newer(a) { b } else { a }).expect("not empty");
        contact.seen = latest.seen;
        contact.before = latest.before;
        contact.source = latest.source;
        contact.arrived = latest.arrived;
        if !contact.is_group() {
            let t = tracks[0];
            contact.kind = t.kind;
            contact.confidence = t.confidence;
            contact.pos = t.pos;
            contact.error = t.error;
            contact.facing = t.facing;
            contact.men_low = t.men_low;
            contact.men_high = t.men_high;
            contact.state = t.state;
            contact.formation = t.formation;
            return;
        }
        let n = tracks.len() as i64;
        let share = Fx::ONE / n;
        let sum = tracks.iter().fold(Vec2::ZERO, |acc, t| acc + t.pos);
        contact.pos = Vec2::new(sum.x / n, sum.y / n);
        let pos = contact.pos;
        contact.error = tracks
            .iter()
            .map(|t| {
                let age = Fx::from_int(i64::from(latest.seen.saturating_sub(t.seen)));
                t.pos.distance(pos) + aged_error(t.error, age, &era.rules.intel)
            })
            .max()
            .expect("not empty");
        contact.men_low = tracks.iter().fold(0u32, |acc, t| acc.saturating_add(t.men_low));
        contact.men_high = tracks.iter().fold(0u32, |acc, t| acc.saturating_add(t.men_high));
        // The type most of it is taken for, the lowest id among equals.
        let mut kinds: BTreeMap<UnitTypeId, i64> = BTreeMap::new();
        for t in &tracks {
            *kinds.entry(t.kind).or_default() += 1;
        }
        let (kind, most) = kinds.iter().fold((latest.kind, 0), |best, (&k, &m)| if m > best.1 { (k, m) } else { best });
        contact.kind = kind;
        let sure = tracks.iter().fold(Fx::ZERO, |acc, t| acc + t.confidence * share);
        contact.confidence = sure * Fx::from_int(most) / n;
        // A group faces one way only if all of it does.
        let facing = tracks.iter().fold(Vec2::ZERO, |acc, t| acc + t.facing).normalize_or_zero();
        let aligned = facing != Vec2::ZERO && tracks.iter().all(|t| t.facing.dot(facing) >= Fx::ratio(9, 10));
        contact.facing = if aligned { facing } else { Vec2::ZERO };
        // It seems as steady as the steadiest of it.
        contact.state = tracks.iter().map(|t| t.state).min().expect("not empty");
        let first = tracks[0].formation;
        contact.formation = first.filter(|_| tracks.iter().all(|t| t.formation == first));
        let spread = tracks.iter().map(|t| t.spread).max().expect("not empty");
        contact.blocks = Some(count(n as u32, spread, contact.lean));
    }
}
