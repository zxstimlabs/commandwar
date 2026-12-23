use std::sync::Arc;

use cw_math::{Checksum, Fx, Rng, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::cohesion::Cohesion;
use warcomputer::modifiers::{Attack, Effects, Party, Situation, effects};
use warcomputer::weather::{GroundNow, WeatherDef, sight, slowed};
use warcomputer::{Aspect, Losses, MoraleState, morale_cap};

use crate::data::{
    Era, Formation, FormationId, LinkId, LoadError, Rect, ReportDef, Scenario, SignalId, Terrain, UnitType, UnitTypeId,
    WeatherId,
};
use crate::directive::Directive;
use crate::drill::Drill;
use crate::footprint::Footprint;
use crate::map::Map;
use crate::picture::{Briefing, ContactId, Observation, Picture, Report};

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

/// A commander, by his place in `World::leaders`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LeaderId(pub u8);

impl LeaderId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A place in a side's chain of command: the general, one of his commanders, or
/// a block. Messages go from one post to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Post {
    General(SideId),
    Leader(LeaderId),
    Unit(UnitId),
}

/// What a unit is trying to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Order {
    /// Stand fast and fire at enemies in range.
    Hold,
    /// March to a point, then hold. With a facing, the block wheels to face that
    /// way once it gets there, and holds only then.
    Move {
        to: Vec2,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        facing: Option<Vec2>,
    },
    /// Close with an enemy contact: shooters to their engage range, cavalry to
    /// contact. Out of sight, the block marches to where it was last seen.
    Attack { target: ContactId },
    /// Guard a post: stand at `at`, facing `facing` if given, and go out to meet
    /// any enemy block its side sees within `radius` of it (footprint to post),
    /// the nearest first; then return. It lets routing enemies go. A standing
    /// order: it never turns into `Hold`.
    Guard {
        at: Vec2,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        radius: Fx,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        facing: Option<Vec2>,
    },
}

impl Order {
    /// March to `to` and hold, facing whichever way it arrives.
    pub fn move_to(to: Vec2) -> Order {
        Order::Move { to, facing: None }
    }
}

/// What a messenger carries along the chain of command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Message {
    /// To a block: replaces its order. From anyone above it but its own
    /// commander, it also takes the block under the sender.
    Order(Order),
    /// To a block: take up this formation, then carry on with the current order.
    Form(FormationId),
    /// To a block: report to and take orders from this commander, or the general.
    Attach(Option<LeaderId>),
    /// To a commander.
    Directive(Directive),
    /// To a block: arm it with this drill, or with `None` disarm it. Its order
    /// stays as it was.
    Drill(Option<Box<Drill>>),
    /// To a commander: a signal was given.
    Signal(SignalId),
    /// Up the chain, to the sender's superior.
    Report(Box<Report>),
}

impl Message {
    /// Goes up the chain rather than down it.
    pub fn is_report(&self) -> bool {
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
    /// The commander it reports to and takes orders from; `None` for the general.
    pub leader: Option<LeaderId>,
    /// Who gave its current order: an attack names a contact in his picture.
    pub order_by: Post,
    /// The drill it is armed with, if any, and whether its last one fired.
    #[serde(default)]
    pub drill: Option<Drill>,
    #[serde(default)]
    pub drill_fired: bool,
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
    /// The reports its general had before the battle, as they were given.
    #[serde(default)]
    pub briefing: Vec<Briefing>,
}

/// A commander and his command: the blocks and lesser commands under him. (The
/// glossary's command; `Command` in code names what a player sends.) He stands
/// on the map, sees what is around him, steadies troops near him, and is played
/// by WarBrain.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Leader {
    pub id: LeaderId,
    pub side: SideId,
    /// The scenario's key for the command.
    pub key: String,
    /// What players read.
    pub name: String,
    /// The commander above him; `None` when he answers to the general.
    pub superior: Option<LeaderId>,
    pub pos: Vec2,
    /// Where he is riding to.
    pub riding_to: Option<Vec2>,
    /// The directive he is carrying out.
    pub directive: Option<Directive>,
    /// Directives waiting for their triggers, with the tick each was sent.
    pub waiting: Vec<(Directive, u32)>,
    /// Signals he has heard, with the tick each was given.
    pub heard: Vec<(SignalId, u32)>,
    /// What he believes, from his own eyes and his blocks' reports.
    pub picture: Picture,
    /// The tick he last reported to his superior.
    pub last_report: u32,
    /// Something worth reporting has happened since.
    pub report_due: bool,
    /// The directive to acknowledge in his next report, by the tick it was sent.
    pub ack_due: Option<u32>,
    /// Like `Unit::sighted`: the enemy blocks he has his side's best view of.
    pub(crate) sighted: Vec<(u32, Fx, Fx, Fx)>,
    /// News to pass up with his next report: sightings his blocks sent him, by
    /// enemy block.
    pub(crate) passing_on: std::collections::BTreeMap<UnitId, Observation>,
}

/// A message on its way along the chain of command, over one of the pack's links.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Courier {
    pub id: u32,
    pub side: SideId,
    pub from: Post,
    pub to: Post,
    pub message: Message,
    /// Where it set out from.
    pub start: Vec2,
    pub sent: u32,
    pub arrives: u32,
    pub link: LinkId,
    /// The enemy takes the messenger at this tick, and the message never arrives.
    pub captured_at: Option<u32>,
}

impl Courier {
    /// The block it goes to or comes from, if any.
    pub fn unit(&self) -> Option<UnitId> {
        match (self.to, self.from) {
            (Post::Unit(u), _) | (_, Post::Unit(u)) => Some(u),
            _ => None,
        }
    }

    /// The commander it goes to or comes from, if any.
    pub fn leader(&self) -> Option<LeaderId> {
        match (self.to, self.from) {
            (Post::Leader(l), _) | (_, Post::Leader(l)) => Some(l),
            _ => None,
        }
    }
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
    /// Conditions the scenario names beyond the weather (the scenario's
    /// `conditions`).
    pub conditions: Vec<String>,
    /// The weather now; `None` is fair weather, which changes nothing.
    pub weather: Option<WeatherId>,
    /// How thick each ground cover lies, 0..1, indexed like `Era::ground`.
    pub ground: Vec<Fx>,
    /// The changes in the weather still to come, as (tick, weather), in order.
    /// Decided by the seed when the battle loads. No player may know them.
    pub weather_to_come: Vec<(u32, WeatherId)>,
    /// `conditions` with the weather's key and tags: what modifiers test.
    pub(crate) conditions_now: Vec<String>,
    /// Each of the era's hooks' own state, indexed like `Era::hooks`.
    pub hooks: Vec<crate::hooks::HookState>,
    pub sides: Vec<Side>,
    /// Indexed by `UnitId`. Units are never removed; see `Unit::gone`.
    pub units: Vec<Unit>,
    /// Every side's commanders, indexed by `LeaderId`.
    pub leaders: Vec<Leader>,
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
    /// Decided by the seed: which enemies each block mistakes, judging its
    /// drill's cue for itself.
    #[serde(default)]
    pub(crate) salt: u64,
}

impl World {
    /// Loads the scenario `scenario` from merged War Pack content. `section`
    /// returns one of the content's sections as RON text (see `cw-pack`); WarSim
    /// reads `rules`, `weapons`, `blocks`, `terrain` and `scenarios`.
    pub fn load(section: impl Fn(&str) -> Option<String>, scenario: &str, seed: u64) -> Result<World, LoadError> {
        World::load_with_hooks(section, &[], scenario, seed)
    }

    /// Like [`World::load`], with the packs' hooks: each pack's WebAssembly
    /// module, by pack, in pack order (cw-pack's `Content::hooks`).
    pub fn load_with_hooks(
        section: impl Fn(&str) -> Option<String>,
        hooks: &[(String, Vec<u8>)],
        scenario: &str,
        seed: u64,
    ) -> Result<World, LoadError> {
        let mut era = Era::load(&section)?;
        let mut problems = crate::data::Problems::default();
        for (pack, wasm) in hooks {
            match crate::hooks::Hook::new(pack, wasm) {
                Ok(hook) => era.hooks.push(hook),
                Err(e) => problems.add("hooks", pack, e),
            }
        }
        problems.finish(())?;
        let scenarios: std::collections::BTreeMap<String, Box<ron::value::RawValue>> = crate::data::parse_ron(
            "scenarios",
            &section("scenarios").ok_or_else(|| LoadError::one("scenarios", None, "missing from the packs"))?,
        )?;
        let src =
            scenarios.get(scenario).ok_or_else(|| LoadError::one("scenarios", Some(scenario), "no such scenario"))?;
        // The scenario's problems, against its own key.
        let scenario = Scenario::from_ron(src.get_ron(), &era).map_err(|mut e| {
            for p in &mut e.0 {
                p.key.get_or_insert_with(|| scenario.to_string());
            }
            e
        })?;
        Ok(World::new(era, scenario, seed))
    }

    pub fn new(era: Era, scenario: Scenario, seed: u64) -> World {
        let hooks = vec![Default::default(); era.hooks.len()];
        let mut map = scenario.map;
        map.obstruction = era.terrain.iter().map(|t| t.obstruction).collect();
        let def = scenario.def;
        // Each side's briefing, with the blocks each report is about.
        let first_unit: Vec<usize> = def
            .sides
            .iter()
            .scan(0, |n, sd| {
                let first = *n;
                *n += sd.units.len();
                Some(first)
            })
            .collect();
        let briefings: Vec<Vec<(Vec<UnitId>, ReportDef)>> = def
            .sides
            .iter()
            .map(|sd| {
                let unit = |name: &String| {
                    let (army, i) = def.enemy_named(sd, name).expect("validated by Scenario::compile");
                    UnitId((first_unit[army] + i) as u32)
                };
                sd.intel.iter().map(|r| (r.units.iter().map(unit).collect(), r.clone())).collect()
            })
            .collect();
        let mut sides = Vec::new();
        let mut units = Vec::new();
        let mut leaders: Vec<Leader> = Vec::new();
        for (s, sd) in def.sides.iter().enumerate() {
            let first = leaders.len();
            let leader_of =
                |key: &str| sd.commands.iter().position(|c| c.key == key).map(|i| LeaderId((first + i) as u8));
            for c in &sd.commands {
                leaders.push(Leader {
                    id: LeaderId(leaders.len() as u8),
                    side: SideId(s as u8),
                    key: c.key.clone(),
                    name: c.name.clone(),
                    superior: c.under.as_deref().and_then(leader_of),
                    pos: c.pos,
                    riding_to: None,
                    directive: None,
                    waiting: Vec::new(),
                    heard: Vec::new(),
                    picture: Picture::default(),
                    last_report: 0,
                    report_due: false,
                    ack_due: None,
                    sighted: Vec::new(),
                    passing_on: Default::default(),
                });
            }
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
                briefing: Vec::new(),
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
                    leader: ud.command.as_deref().and_then(leader_of),
                    order_by: Post::General(side),
                    drill: None,
                    drill_fired: false,
                });
            }
        }
        // The weather, its changes decided now by a stream of their own.
        let plan = &def.weather;
        let weather = plan.start.as_deref().and_then(|k| era.weather_id(k));
        let ground = era.ground_keys.iter().map(|k| plan.ground.get(k).copied().unwrap_or(Fx::ZERO)).collect();
        let mut sky = Rng::new(seed, WEATHER_STREAM);
        let mut weather_to_come: Vec<(u32, WeatherId)> = Vec::new();
        for c in &plan.changes {
            let happens = c.chance >= Fx::ONE || sky.chance(c.chance);
            let delay =
                if c.within > 0 { (sky.unit() * Fx::from_int(i64::from(c.within) * 60)).floor_int() } else { 0 };
            if let Some(to) = era.weather_id(&c.to).filter(|_| happens) {
                weather_to_come.push((c.after.saturating_mul(60).saturating_add(delay as u32), to));
            }
        }
        weather_to_come.sort_by_key(|&(at, _)| at);
        let conditions_now = conditions_in(&def.conditions, &era, weather);
        let mut world = World {
            era: Arc::new(era),
            map: Arc::new(map),
            name: def.name,
            description: def.description,
            era_name: def.era,
            conditions: def.conditions,
            weather,
            ground,
            weather_to_come,
            conditions_now,
            hooks,
            sides,
            units,
            leaders,
            couriers: Vec::new(),
            pictures: vec![Picture::default(); def.sides.len()],
            phase: Phase::Deployment,
            tick: 0,
            max_ticks: def.max_minutes.saturating_mul(60),
            next_courier: 0,
            rng: Rng::new(seed, 0),
            intel_rng: Rng::new(seed, 7),
            salt: Rng::new(seed, SALT_STREAM).fingerprint(),
        };
        for (s, reports) in briefings.into_iter().enumerate() {
            world.brief(SideId(s as u8), reports);
        }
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

    pub fn leader(&self, id: LeaderId) -> &Leader {
        &self.leaders[id.index()]
    }

    /// The side a post belongs to.
    pub fn side_of(&self, post: Post) -> SideId {
        match post {
            Post::General(s) => s,
            Post::Leader(l) => self.leader(l).side,
            Post::Unit(u) => self.unit(u).side,
        }
    }

    /// Where a post stands now.
    pub fn pos_of(&self, post: Post) -> Vec2 {
        match post {
            Post::General(s) => self.side(s).general,
            Post::Leader(l) => self.leader(l).pos,
            Post::Unit(u) => self.unit(u).pos,
        }
    }

    /// The post a block or commander answers to.
    pub fn superior(&self, post: Post) -> Post {
        let side = self.side_of(post);
        let up = match post {
            Post::General(_) => None,
            Post::Leader(l) => self.leader(l).superior,
            Post::Unit(u) => self.unit(u).leader,
        };
        up.map_or(Post::General(side), Post::Leader)
    }

    /// `above` is `post`'s superior, or its superior's, and so on up to the general.
    pub fn commands(&self, above: Post, post: Post) -> bool {
        if self.side_of(above) != self.side_of(post) {
            return false;
        }
        let mut p = post;
        while !matches!(p, Post::General(_)) {
            p = self.superior(p);
            if p == above {
                return true;
            }
        }
        false
    }

    /// The picture a general or commander holds.
    pub fn picture_of(&self, post: Post) -> &Picture {
        match post {
            Post::Leader(l) => &self.leader(l).picture,
            p => &self.pictures[self.side_of(p).index()],
        }
    }

    pub(crate) fn picture_mut(&mut self, post: Post) -> &mut Picture {
        match post {
            Post::Leader(l) => &mut self.leaders[l.index()].picture,
            p => {
                let side = self.side_of(p);
                &mut self.pictures[side.index()]
            }
        }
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

    /// The ground the unit stands on.
    pub fn footprint(&self, unit: UnitId) -> Footprint {
        let u = self.unit(unit);
        Footprint::new(u.pos, u.facing, self.frontage(unit), self.depth(unit))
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
        // Seen from the nearest point of its footprint, so everything in front of
        // a wide line is in front of it; from inside, from its centre.
        let u = self.unit(unit);
        let at = self.footprint(unit).nearest(from);
        Aspect::of(if at == from { u.pos } else { at }, u.facing, from)
    }

    /// The tags `unit` carries: its type's, and its formation's.
    pub fn tags_of(&self, unit: UnitId) -> [&[String]; 2] {
        [&self.unit_type(unit).tags, self.formation_of(unit).map_or(&[][..], |f| &f.tags[..])]
    }

    /// `unit` as modifiers see it.
    fn party(&self, unit: UnitId) -> Party<'_> {
        let u = self.unit(unit);
        let formation = self.formation_of(unit);
        Party {
            tags: self.tags_of(unit),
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
            conditions: &self.conditions_now,
            ground: self.ground_now(),
        };
        effects(&self.era.modifiers, &s)
    }

    /// The weather now, if it isn't fair.
    pub fn weather_def(&self) -> Option<&WeatherDef> {
        self.weather.map(|w| &self.era.weather(w).def)
    }

    /// What lies on the ground now.
    pub fn ground_now(&self) -> GroundNow<'_> {
        GroundNow { keys: &self.era.ground_keys, levels: &self.ground }
    }

    /// How far eyes that reach `range` in fair weather see now.
    pub fn sight(&self, range: Fx) -> Fx {
        sight(range, self.weather_def())
    }

    /// The share of its speed a block keeps on `terrain` with the ground as it is.
    pub fn going(&self, terrain: &Terrain) -> Fx {
        terrain.slows_by_cover.iter().zip(&self.ground).fold(Fx::ONE, |keep, (&s, &level)| keep * slowed(s, level))
    }

    /// The share of its speed a messenger keeps with the ground as it is.
    pub fn courier_going(&self) -> Fx {
        self.era.ground.iter().zip(&self.ground).fold(Fx::ONE, |keep, (c, &level)| keep * slowed(c.courier, level))
    }

    /// The weather changes to `to`, and modifiers see it.
    pub(crate) fn turn_weather(&mut self, to: WeatherId) {
        self.weather = Some(to);
        self.conditions_now = conditions_in(&self.conditions, &self.era, self.weather);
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

    /// Messages still on their way to a post.
    pub fn pending_to(&self, post: Post) -> impl Iterator<Item = &Courier> {
        self.couriers.iter().filter(move |c| c.to == post)
    }

    /// Orders still on their way to `unit`.
    pub fn pending_orders(&self, unit: UnitId) -> impl Iterator<Item = &Courier> {
        self.pending_to(Post::Unit(unit))
    }

    /// Where a courier is now, on its way from where it set out to where its
    /// addressee is. A message over an instant link is already there, waiting out
    /// the link's delay.
    pub fn courier_pos(&self, c: &Courier) -> Vec2 {
        let to = self.pos_of(c.to);
        if self.era.link(c.link).instant {
            return to;
        }
        let span = c.arrives.saturating_sub(c.sent).max(1);
        let t = Fx::from_int(i64::from(self.tick.saturating_sub(c.sent))) / i64::from(span);
        c.start.lerp(to, t.clamp01())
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
        // Written only when there are some, so battles without commanders keep
        // their checksums.
        for l in &self.leaders {
            h.write_vec2(l.pos);
            match &l.directive {
                None => h.write_u64(0),
                Some(d) => {
                    h.write_u64(d.task as u64 + 1);
                    h.write_vec2(d.at);
                }
            }
            h.write_u64(l.waiting.len() as u64);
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
                Order::Move { to, facing } => {
                    h.write_vec2(to);
                    // Only when given, so moves without one keep their checksums.
                    if let Some(f) = facing {
                        h.write_u64(1 << 41);
                        h.write_vec2(f);
                    }
                }
                Order::Attack { target } => h.write_u64(u64::from(target.0) | 1 << 40),
                Order::Guard { at, radius, facing } => {
                    h.write_u64(3 << 40);
                    h.write_vec2(at);
                    h.write_fx(radius);
                    if let Some(f) = facing {
                        h.write_u64(1 << 41);
                        h.write_vec2(f);
                    }
                }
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
            if let Some(l) = u.leader {
                h.write_u64(u64::from(l.0) | 1 << 32);
            }
            // Only for blocks with drills, so battles without keep their checksums.
            if u.drill.is_some() || u.drill_fired {
                let form = u.drill.as_ref().map_or(0, |d| u64::from(d.form.0) + 1);
                h.write_u64(form << 8 | u64::from(u.drill_fired) | 1 << 44);
            }
        }
        for c in &self.couriers {
            match (c.unit(), c.leader()) {
                (Some(u), None) => h.write_u64(u64::from(u.0)),
                (Some(u), Some(l)) => h.write_u64(u64::from(u.0) | u64::from(l.0) << 32 | 1 << 48),
                (None, l) => h.write_u64(l.map_or(0, |l| u64::from(l.0)) | 1 << 49),
            }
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
        // Written only when there is weather, so battles in fair weather keep
        // the checksums they had before weather existed.
        if self.weather.is_some() || self.ground.iter().any(|g| *g != Fx::ZERO) || !self.weather_to_come.is_empty() {
            h.write_u64(self.weather.map_or(0, |w| u64::from(w.0) + 1) | 1 << 42);
            for &g in &self.ground {
                h.write_fx(g);
            }
            for &(at, to) in &self.weather_to_come {
                h.write_u64(u64::from(at) | u64::from(to.0) << 32);
            }
        }
        // None without hooks, so battles without them keep their checksums.
        for hook in &self.hooks {
            for &s in &hook.slots {
                h.write_u64(s as u64);
            }
            h.write_u64(u64::from(hook.off) | 1 << 43);
        }
        h.write_u64(self.rng.fingerprint());
        h.finish()
    }
}

/// The random stream the weather's changes are decided by, apart from the
/// battle's own so that weather leaves every other draw as it was.
const WEATHER_STREAM: u64 = 11;

/// The stream `World::salt` comes from.
const SALT_STREAM: u64 = 13;

/// The conditions modifiers test: the scenario's, and the weather's key and tags.
fn conditions_in(scenario: &[String], era: &Era, weather: Option<WeatherId>) -> Vec<String> {
    let mut all = scenario.to_vec();
    if let Some(w) = weather.map(|w| era.weather(w)) {
        all.push(w.key.clone());
        all.extend(w.tags.iter().cloned());
    }
    all
}
