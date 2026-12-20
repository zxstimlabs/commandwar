use std::sync::Arc;

use cw_math::{Checksum, Fx, Rng, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::cohesion::Cohesion;
use warcomputer::modifiers::{Attack, Effects, Party, Situation, effects};
use warcomputer::{Aspect, Losses, MoraleState, morale_cap};

use crate::data::{Era, Formation, FormationId, LinkId, LoadError, Rect, Scenario, UnitType, UnitTypeId};
use crate::map::Map;
use crate::picture::{ContactId, Picture, Report};

/// Battle time per tick. The host decides how many ticks to run per real second.
pub const TICK_SECS: Fx = Fx::ONE;
/// Spotting is refreshed every this many ticks.
pub const SPOT_EVERY: u32 = 3;
/// Height of a standing man, used as the target height for line of sight.
pub const TARGET_HEIGHT: Fx = Fx::from_int(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnitId(pub u32);

impl UnitId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SideId(pub u8);

impl SideId {
    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub fn bit(self) -> u8 {
        1 << self.0
    }
}

/// What a unit is trying to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Order {
    /// Stand fast and fire at enemies in range.
    Hold,
    /// March to a point, then hold.
    Move { to: Vec2 },
    /// Close with an enemy contact: shooters to their engage range, cavalry to
    /// contact. Out of sight, the block marches to where it was last seen.
    Attack { target: ContactId },
}

/// What a messenger carries between the general and a unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Message {
    /// To the unit: replaces its order.
    Order(Order),
    /// To the unit: take up this formation, then carry on with the current order.
    Form(FormationId),
    /// From the unit, to the general.
    Report(Box<Report>),
}

impl Message {
    pub fn to_general(&self) -> bool {
        matches!(self, Message::Report(_))
    }
}

/// Why a unit left the battle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Gone {
    /// Too few men left to fight as a unit.
    Shattered,
    /// Routed off the map.
    Fled,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unit {
    pub id: UnitId,
    pub side: SideId,
    pub name: String,
    pub kind: UnitTypeId,
    pub pos: Vec2,
    /// Unit vector.
    pub facing: Vec2,
    pub men: u32,
    pub start_men: u32,
    pub morale: Fx,
    pub state: MoraleState,
    /// Disorder and fatigue.
    pub cohesion: Cohesion,
    /// How often this unit has broken. Each rout lowers the morale it can recover to.
    pub times_routed: u8,
    pub gone: Option<Gone>,
    pub order: Order,
    pub losses: Losses,
    /// Tick of the last casualty or shock suffered.
    pub last_hit: Option<u32>,
    /// Tick the unit last moved or turned (guns need time to unlimber).
    pub still_since: u32,
    pub moving: bool,
    pub fire_target: Option<UnitId>,
    pub melee_with: Option<UnitId>,
    /// How it stands; `None` for types with no formations.
    pub formation: Option<FormationId>,
    /// Tick it finishes taking up its formation. Until then it stands and can't fire.
    pub formed_at: u32,
    /// Bit per side that currently sees this unit (its own side always does).
    pub spotted_by: u8,
    /// Missiles left per man; `None` when the supply is effectively unlimited.
    pub ammo: Option<Fx>,
    /// The tick it last sent its general a report.
    pub last_report: u32,
    /// Something worth reporting has happened since.
    pub report_due: bool,
    /// The order to acknowledge in its next report, by the tick it was sent.
    pub ack_due: Option<u32>,
    /// The enemy blocks it has its side's best view of, refreshed with spotting:
    /// (block index, distance, how far it could see that block, its skill).
    pub(crate) sighted: Vec<(u32, Fx, Fx, Fx)>,
    /// The enemy blocks it saw when it last reported.
    pub(crate) reported: Vec<UnitId>,
}

impl Unit {
    pub fn active(&self) -> bool {
        self.gone.is_none()
    }

    /// In the battle and not running away.
    pub fn fighting(&self) -> bool {
        self.gone.is_none() && self.state != MoraleState::Routing
    }

    pub fn seen_by(&self, side: SideId) -> bool {
        self.spotted_by & side.bit() != 0
    }

    /// Has thrown or shot everything it carried.
    pub fn out_of_ammo(&self) -> bool {
        self.ammo.is_some_and(|a| a <= Fx::ZERO)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Side {
    pub id: SideId,
    pub name: String,
    pub color: String,
    /// Where the army's general is. Orders ride out from here.
    pub general: Vec2,
    pub general_target: Option<Vec2>,
    pub deploy_zone: Rect,
    pub ready: bool,
    /// The scenario's hint for how eagerly an AI should lead this army.
    pub aggression: Option<Fx>,
}

/// A message on its way from the general to a unit, over one of the pack's links.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Courier {
    pub id: u32,
    pub side: SideId,
    pub unit: UnitId,
    pub message: Message,
    pub from: Vec2,
    pub sent: u32,
    pub arrives: u32,
    pub link: LinkId,
    /// The enemy takes the messenger at this tick, and the message never arrives.
    pub captured_at: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Phase {
    /// Placing troops and giving opening orders. Time is stopped.
    Deployment,
    Battle,
    Ended {
        winner: Option<SideId>,
    },
}

/// The whole state of one battle. Deterministic: the same scenario, seed and
/// commands always produce the same world, bit for bit, on every platform.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub era: Arc<Era>,
    pub map: Arc<Map>,
    pub name: String,
    pub description: String,
    /// The era as players read it (the scenario's `era`).
    pub era_name: String,
    /// The battle's weather, ground and light (the scenario's `conditions`).
    pub conditions: Vec<String>,
    pub sides: Vec<Side>,
    /// Indexed by `UnitId`. Units are never removed; see `Unit::gone`.
    pub units: Vec<Unit>,
    pub couriers: Vec<Courier>,
    /// What each side believes, indexed by `SideId`.
    pub pictures: Vec<Picture>,
    pub phase: Phase,
    /// Battle ticks elapsed (seconds of battle time).
    pub tick: u32,
    pub max_ticks: u32,
    pub(crate) next_courier: u32,
    pub(crate) rng: Rng,
    /// Draws for how observers misjudge what they see. Kept apart from `rng` so
    /// that what each side believes never changes how blows fall.
    pub(crate) intel_rng: Rng,
}

impl World {
    /// Loads the scenario `scenario` from merged War Pack content. `section`
    /// returns one of the content's sections as RON text (see `cw-pack`); WarSim
    /// reads `rules`, `weapons`, `blocks`, `terrain` and `scenarios`.
    pub fn load(section: impl Fn(&str) -> Option<String>, scenario: &str, seed: u64) -> Result<World, LoadError> {
        let era = Era::load(&section)?;
        let scenarios: std::collections::BTreeMap<String, Box<ron::value::RawValue>> = crate::data::parse_ron(
            "scenarios",
            &section("scenarios").ok_or_else(|| LoadError("the packs have no `scenarios` section".into()))?,
        )?;
        let src = scenarios.get(scenario).ok_or_else(|| LoadError(format!("no scenario named {scenario}")))?;
        let scenario = Scenario::from_ron(src.get_ron(), &era)
            .map_err(|e| LoadError(format!("scenarios.{scenario}: {}", e.0.trim_start_matches("scenario: "))))?;
        Ok(World::new(era, scenario, seed))
    }

    pub fn new(era: Era, scenario: Scenario, seed: u64) -> World {
        let mut map = scenario.map;
        map.obstruction = era.terrain.iter().map(|t| t.obstruction).collect();
        let def = scenario.def;
        let mut sides = Vec::new();
        let mut units = Vec::new();
        for (s, sd) in def.sides.iter().enumerate() {
            let side = SideId(s as u8);
            sides.push(Side {
                id: side,
                name: sd.name.clone(),
                color: sd.color.clone(),
                general: sd.general,
                general_target: None,
                deploy_zone: sd.deploy_zone,
                ready: false,
                aggression: sd.aggression,
            });
            for ud in &sd.units {
                let kind = era.unit_type_id(&ud.kind).expect("validated by Scenario::compile");
                let t = era.unit_type(kind);
                units.push(Unit {
                    id: UnitId(units.len() as u32),
                    side,
                    name: ud.name.clone(),
                    kind,
                    pos: ud.pos,
                    facing: ud.facing.normalize_or_zero(),
                    men: t.men,
                    start_men: t.men,
                    morale: t.morale,
                    state: MoraleState::Steady,
                    cohesion: Cohesion { disorder: Fx::ZERO, fatigue: ud.fatigue },
                    times_routed: 0,
                    gone: None,
                    order: Order::Hold,
                    losses: Losses::default(),
                    last_hit: None,
                    still_since: 0,
                    moving: false,
                    fire_target: None,
                    melee_with: None,
                    formation: t.formation_ids.first().copied(),
                    formed_at: 0,
                    spotted_by: side.bit(),
                    ammo: t.weapon.and_then(|w| era.weapon(w).ammo),
                    last_report: 0,
                    report_due: false,
                    ack_due: None,
                    sighted: Vec::new(),
                    reported: Vec::new(),
                });
            }
        }
        let mut world = World {
            era: Arc::new(era),
            map: Arc::new(map),
            name: def.name,
            description: def.description,
            era_name: def.era,
            conditions: def.conditions,
            sides,
            units,
            couriers: Vec::new(),
            pictures: vec![Picture::default(); def.sides.len()],
            phase: Phase::Deployment,
            tick: 0,
            max_ticks: def.max_minutes.saturating_mul(60),
            next_courier: 0,
            rng: Rng::new(seed, 0),
            intel_rng: Rng::new(seed, 7),
        };
        world.update_spotting();
        world
    }

    pub fn unit(&self, id: UnitId) -> &Unit {
        &self.units[id.index()]
    }

    pub fn unit_type(&self, id: UnitId) -> &UnitType {
        self.era.unit_type(self.units[id.index()].kind)
    }

    pub fn side(&self, id: SideId) -> &Side {
        &self.sides[id.index()]
    }

    /// The highest morale `unit` can recover to: its type's morale, less a share for
    /// every time it has routed.
    pub fn morale_cap(&self, unit: UnitId) -> Fx {
        let u = self.unit(unit);
        morale_cap(self.era.unit_type(u.kind).morale, u32::from(u.times_routed), &self.era.rules.morale)
    }

    /// How the unit stands, if its type has formations.
    pub fn formation_of(&self, unit: UnitId) -> Option<&Formation> {
        self.unit(unit).formation.map(|f| self.era.formation(f))
    }

    /// Width of the unit's formation in metres.
    pub fn frontage(&self, unit: UnitId) -> Fx {
        let w = self.unit_type(unit).frontage;
        self.formation_of(unit).map_or(w, |f| w * f.frontage)
    }

    /// Depth of the unit's formation in metres.
    pub fn depth(&self, unit: UnitId) -> Fx {
        let d = self.unit_type(unit).depth;
        self.formation_of(unit).map_or(d, |f| d * f.depth)
    }

    /// The unit's type's tags, then its formation's.
    pub fn tags(&self, unit: UnitId) -> impl Iterator<Item = &str> {
        let formation = self.formation_of(unit).into_iter().flat_map(|f| f.tags.iter().map(String::as_str));
        self.unit_type(unit).tags().chain(formation)
    }

    /// Where a blow from `from` lands on `unit`. A formation that faces every way
    /// is struck on its front.
    pub fn struck_on(&self, unit: UnitId, from: Vec2) -> Aspect {
        if self.formation_of(unit).is_some_and(|f| f.all_round) {
            return Aspect::Front;
        }
        let u = self.unit(unit);
        Aspect::of(u.pos, u.facing, from)
    }

    /// `unit` as modifiers see it.
    fn party(&self, unit: UnitId) -> Party<'_> {
        let u = self.unit(unit);
        let formation = self.formation_of(unit);
        Party {
            tags: [&self.unit_type(unit).tags, formation.map_or(&[][..], |f| &f.tags[..])],
            formation: formation.map(|f| f.key.as_str()),
            terrain: &self.era.terrain(self.map.terrain_at(u.pos)).key,
            state: u.state,
        }
    }

    /// The modifiers' effects on a blow of kind `attack` from `attacker` on
    /// `target`, or with no attack, on `attacker` itself (its speed).
    pub fn effects(
        &self,
        attack: Option<Attack>,
        attacker: UnitId,
        target: Option<UnitId>,
        surprised: bool,
    ) -> Effects {
        if self.era.modifiers.is_empty() {
            return Effects::default();
        }
        let a = self.unit(attacker);
        let weapon = match attack {
            Some(Attack::Fire) => self.unit_type(attacker).weapon.map(|w| self.era.weapon_keys[w.0 as usize].as_str()),
            _ => None,
        };
        let s = Situation {
            attack,
            attacker: self.party(attacker),
            target: target.map(|t| self.party(t)),
            weapon,
            aspect: target.map_or(Aspect::Front, |t| self.struck_on(t, a.pos)),
            range: target.map_or(Fx::ZERO, |t| a.pos.distance(self.unit(t).pos)),
            surprised,
            conditions: &self.conditions,
        };
        effects(&self.era.modifiers, &s)
    }

    /// Hasn't been hit for long enough to count as out of the fight.
    pub fn calm(&self, unit: UnitId) -> bool {
        let u = self.unit(unit);
        u.last_hit.is_none_or(|t| Fx::from_int(i64::from(self.tick - t)) >= self.era.rules.morale.calm_after_secs)
    }

    /// Share of the side's starting men still in fighting units.
    pub fn fighting_share(&self, side: SideId) -> Fx {
        let (mut kept, mut start) = (0i64, 0i64);
        for u in self.units.iter().filter(|u| u.side == side) {
            start += i64::from(u.start_men);
            if u.fighting() {
                kept += i64::from(u.men);
            }
        }
        Fx::from_int(kept) / start.max(1)
    }

    pub fn elevation(&self, p: Vec2) -> Fx {
        self.map.height_at(p)
    }

    /// Orders still on their way to `unit`.
    pub fn pending_orders(&self, unit: UnitId) -> impl Iterator<Item = &Courier> {
        self.couriers.iter().filter(move |c| c.unit == unit && !c.message.to_general())
    }

    /// Where a courier is now, on its way between `from` and the unit or the
    /// general. A message over an instant link is already there, waiting out the
    /// link's delay.
    pub fn courier_pos(&self, c: &Courier) -> Vec2 {
        let to = if c.message.to_general() { self.side(c.side).general } else { self.unit(c.unit).pos };
        if self.era.link(c.link).instant {
            return to;
        }
        let span = c.arrives.saturating_sub(c.sent).max(1);
        let t = Fx::from_int(i64::from(self.tick.saturating_sub(c.sent))) / i64::from(span);
        c.from.lerp(to, t.clamp01())
    }

    /// Fingerprint of the whole battle state. Lockstep multiplayer peers compare
    /// these to detect a desync.
    pub fn checksum(&self) -> u64 {
        let mut h = Checksum::default();
        h.write_u64(u64::from(self.tick));
        h.write_u64(match self.phase {
            Phase::Deployment => 0,
            Phase::Battle => 1,
            Phase::Ended { winner } => 2 + winner.map_or(0, |s| u64::from(s.0) + 1),
        });
        for s in &self.sides {
            h.write_vec2(s.general);
        }
        for u in &self.units {
            h.write_vec2(u.pos);
            h.write_vec2(u.facing);
            h.write_u64(u64::from(u.men));
            h.write_fx(u.morale);
            h.write_u64(u.state as u64);
            h.write_u64(u64::from(u.times_routed));
            h.write_u64(u.gone.map_or(0, |g| g as u64 + 1));
            match u.order {
                Order::Hold => h.write_u64(0),
                Order::Move { to } => h.write_vec2(to),
                Order::Attack { target } => h.write_u64(u64::from(target.0) | 1 << 40),
            }
            h.write_u64(u64::from(u.spotted_by));
            h.write_fx(u.ammo.unwrap_or(Fx::from_int(-1)));
            // Written only when present, so battles without formations keep the
            // checksums they had before formations existed.
            if let Some(f) = u.formation {
                h.write_u64(u64::from(f.0) | u64::from(u.formed_at) << 8);
            }
            if u.cohesion != Cohesion::default() {
                h.write_fx(u.cohesion.disorder);
                h.write_fx(u.cohesion.fatigue);
            }
        }
        for c in &self.couriers {
            h.write_u64(u64::from(c.unit.0));
            h.write_u64(u64::from(c.arrives));
            // Written only when they can differ, so battles with one link and no
            // captures keep their checksums.
            if self.era.links.len() > 1 {
                h.write_u64(u64::from(c.link.0));
            }
            if let Some(t) = c.captured_at {
                h.write_u64(u64::from(t) | 1 << 40);
            }
        }
        h.write_u64(self.rng.fingerprint());
        h.finish()
    }
}
