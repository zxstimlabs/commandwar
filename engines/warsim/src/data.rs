//! What WarSim reads from War Packs, as written (RON) and in its compiled,
//! validated form: the `rules`, `weapons`, `blocks` and `terrain` a battle is fought
//! with, and the `scenarios`. Eras are data, not code: a new era is a new pack.

use std::collections::BTreeMap;
use std::fmt;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::links::LinkDef;
use warcomputer::modifiers::Modifier;
use warcomputer::reactions::Reaction;
use warcomputer::weather::{GroundDef, WeatherDef};
use warcomputer::{Rules, WeaponProfile};

use crate::map::{Map, MapDef};

/// Everything wrong with War Pack content: every problem found, not only the
/// first, so an author can fix them all in one pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError(pub Vec<Problem>);

/// One thing wrong with War Pack content, and where: a section, and the key in
/// it when there is one. Hosts use these to name the pack and file at fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Such as `blocks`, or `scenarios` for anything in a scenario.
    pub section: String,
    /// Such as `line_infantry`, or the scenario's key.
    pub key: Option<String>,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.key {
            Some(key) => write!(f, "{}.{key}: {}", self.section, self.message),
            None => write!(f, "{}: {}", self.section, self.message),
        }
    }
}

/// One problem per line.
impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, p) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{p}")?;
        }
        Ok(())
    }
}

impl std::error::Error for LoadError {}

impl LoadError {
    pub(crate) fn one(section: &str, key: Option<&str>, message: impl Into<String>) -> LoadError {
        LoadError(vec![Problem { section: section.into(), key: key.map(Into::into), message: message.into() }])
    }
}

/// Problems collected while checking, so one bad entry doesn't hide the rest.
#[derive(Default)]
pub(crate) struct Problems(Vec<Problem>);

impl Problems {
    /// A problem with entry `key` of `section`.
    pub(crate) fn add(&mut self, section: &str, key: &str, message: impl Into<String>) {
        self.0.push(Problem { section: section.into(), key: Some(key.into()), message: message.into() });
    }

    /// A problem with `section` as a whole.
    pub(crate) fn section(&mut self, section: &str, message: impl Into<String>) {
        self.0.push(Problem { section: section.into(), key: None, message: message.into() });
    }

    pub(crate) fn extend(&mut self, e: LoadError) {
        self.0.extend(e.0);
    }

    /// `value` if nothing was wrong.
    pub(crate) fn finish<T>(self, value: T) -> Result<T, LoadError> {
        if self.0.is_empty() { Ok(value) } else { Err(LoadError(self.0)) }
    }
}

pub(crate) fn parse_ron<T: serde::de::DeserializeOwned>(section: &str, src: &str) -> Result<T, LoadError> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(src)
        .map_err(|e| LoadError::one(section, None, e.to_string()))
}

/// A section of the content, parsed; empty and reported if it is required and
/// missing, or if it doesn't parse.
fn read_section<T: serde::de::DeserializeOwned + Default>(
    section: &impl Fn(&str) -> Option<String>,
    name: &str,
    required: bool,
    problems: &mut Problems,
) -> T {
    match section(name) {
        Some(src) => parse_ron(name, &src).unwrap_or_else(|e| {
            problems.extend(e);
            T::default()
        }),
        None => {
            if required {
                problems.section(name, "missing from the packs");
            }
            T::default()
        }
    }
}

/// A kind of ground, by its place in `Era::terrain`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TerrainId(pub u8);

impl TerrainId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A kind of weather, by its place in `Era::weather`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WeatherId(pub u8);

impl WeatherId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A formation, by its place in `Era::formations`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FormationId(pub u8);

impl FormationId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A link, by its place in `Era::links`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LinkId(pub u8);

impl LinkId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A signal, by its place in `Era::signals`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SignalId(pub u8);

impl SignalId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A signal, from the `signals` section: a call every command within reach of
/// its link hears at once, such as a trumpet call, flags, a flare or a radio
/// net. Directives can wait for one.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignalDef {
    /// What players read: "Sound the advance".
    pub name: String,
    /// The key of the link it goes out over.
    pub link: String,
}

/// A signal with its key and link.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Signal {
    pub key: String,
    pub name: String,
    pub link: LinkId,
}

/// A link with its key.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Link {
    pub key: String,
    pub def: LinkDef,
}

impl std::ops::Deref for Link {
    type Target = LinkDef;
    fn deref(&self) -> &LinkDef {
        &self.def
    }
}

/// A block that jams the enemy's instant links (radio) around it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Jammer {
    /// Metres.
    pub radius: Fx,
    /// 0..1: the chance it blocks a message sent or received within its radius,
    /// before the link's `jam_resist`.
    pub power: Fx,
}

/// How a block stands, from the `formations` section: a line, a column, a square,
/// a testudo, skirmish order.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormationDef {
    /// What players read.
    pub name: String,
    /// Multiply the block type's width and depth.
    #[serde(default = "one")]
    pub frontage: Fx,
    #[serde(default = "one")]
    pub depth: Fx,
    /// Multiplies its marching and charging speed.
    #[serde(default = "one")]
    pub speed: Fx,
    /// Multiplies how packed it is as a target.
    #[serde(default = "one")]
    pub density: Fx,
    /// The least disorder a block has in it, 0..1: a column is never in battle
    /// order.
    #[serde(default)]
    pub disorder: Fx,
    /// Faces every way (a square, a hedgehog): it has no flank or rear, and fires
    /// to every side.
    #[serde(default)]
    pub all_round: bool,
    /// Seconds to take it up from another formation. The block stands still and
    /// can't fire meanwhile.
    #[serde(default)]
    pub form_secs: Fx,
    /// Tags the block carries while in it, for rules and modifiers.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// A formation with its key.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Formation {
    pub key: String,
    pub def: FormationDef,
}

impl std::ops::Deref for Formation {
    type Target = FormationDef;
    fn deref(&self) -> &FormationDef {
        &self.def
    }
}

/// A kind of ground, from the `terrain` section. Packs name their own kinds.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainDef {
    /// What players read; the key when left out.
    #[serde(default)]
    pub name: String,
    /// Movement speed multiplier.
    pub move_mult: Fx,
    /// Protection from fire, 0..1.
    pub cover: Fx,
    /// Height in metres that blocks line of sight (tree canopy, rooftops).
    #[serde(default)]
    pub obstruction: Fx,
    /// A unit standing here is spotted only within this fraction of the
    /// observer's sight range (1 = no concealment).
    #[serde(default = "one")]
    pub conceal: Fx,
    /// Share of a block's speed each ground cover takes away here where it lies
    /// thickest, 0..1: `{ "mud": 0.5, "snow": 0.6 }`. Little on a road, much in
    /// a ploughed field.
    #[serde(default)]
    pub slows: BTreeMap<String, Fx>,
}

/// A block type, from the `blocks` section.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitTypeDef {
    pub name: String,
    /// What kind of troops these are, in the pack's own words: `foot`, `mounted`,
    /// `artillery`... Rules and the AI refer to tags, never to type names.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Keys of the `formations` it can take up; it starts in the first. With none
    /// it has one way of standing, and no formation changes it.
    #[serde(default)]
    pub formations: Vec<String>,
    /// Keys of the `links` that reach it, in order of preference: when one fails
    /// or is out of range, the next is tried. The rules' `command.links` when
    /// left out.
    #[serde(default)]
    pub links: Vec<String>,
    /// Jams the enemy's links around it.
    #[serde(default)]
    pub jammer: Option<Jammer>,
    pub men: u32,
    /// Marching speed in m/s.
    pub speed: Fx,
    /// Speed when charging home (within `charge_distance` of the target).
    #[serde(default)]
    pub charge_speed: Option<Fx>,
    /// Distance from the target at which it breaks into a charge; the rules'
    /// `combat.charge_distance` when left out.
    #[serde(default)]
    pub charge_distance: Option<Fx>,
    /// Key into the era's `weapons`; none for troops that only fight hand to hand.
    #[serde(default)]
    pub weapon: Option<String>,
    /// When ordered to attack, the unit closes to this range and opens fire.
    /// Zero means it closes to melee.
    #[serde(default)]
    pub engage_range: Fx,
    pub melee: Fx,
    /// Morale shock dealt on contact when charging.
    #[serde(default)]
    pub charge_impact: Fx,
    /// How well it rounds up a routing enemy.
    #[serde(default)]
    pub pursuit: Fx,
    /// Starting and maximum morale, 0..1.
    pub morale: Fx,
    /// Resistance to shock, 0..1.
    pub discipline: Fx,
    /// Shields and body armour, 0..1: the share of blows and missiles they stop.
    #[serde(default)]
    pub armor: Fx,
    /// Sight range in metres.
    pub sight: Fx,
    /// 0..1: how well it judges what it sees. Scouts and light cavalry judge well,
    /// line infantry badly.
    #[serde(default = "scouting")]
    pub scouting: Fx,
    /// Eye height in metres (mounted troops see farther over hedges and crests).
    #[serde(default = "two")]
    pub eye_height: Fx,
    /// Vulnerability to fire (1 = infantry line).
    #[serde(default = "one")]
    pub density: Fx,
    /// Width and depth of the formation in metres at full strength.
    pub frontage: Fx,
    pub depth: Fx,
    /// Seconds to turn 90°.
    pub turn_secs: Fx,
    /// Seconds after halting before it can fire (unlimbering guns, forming line).
    #[serde(default)]
    pub setup_secs: Fx,
}

impl UnitTypeDef {
    /// Set by `Era::compile` from the rules when the type leaves it out.
    pub fn charge_distance(&self) -> Fx {
        self.charge_distance.unwrap_or_default()
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    pub fn tags(&self) -> impl Iterator<Item = &str> {
        self.tags.iter().map(String::as_str)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UnitTypeId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WeaponId(pub u16);

/// A unit type with its weapon and formations resolved.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitType {
    pub key: String,
    pub def: UnitTypeDef,
    pub weapon: Option<WeaponId>,
    /// The formations it can take up; it starts in the first.
    pub formation_ids: Vec<FormationId>,
    /// The links that reach it, in order of preference.
    pub link_ids: Vec<LinkId>,
}

impl std::ops::Deref for UnitType {
    type Target = UnitTypeDef;
    fn deref(&self) -> &UnitTypeDef {
        &self.def
    }
}

/// A kind of ground with its key.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Terrain {
    pub key: String,
    pub def: TerrainDef,
    /// `slows`, by ground cover, indexed like `Era::ground`.
    pub slows_by_cover: Vec<Fx>,
}

impl std::ops::Deref for Terrain {
    type Target = TerrainDef;
    fn deref(&self) -> &TerrainDef {
        &self.def
    }
}

/// A kind of weather with its key.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Weather {
    pub key: String,
    pub def: WeatherDef,
    /// `builds`, by ground cover, indexed like `Era::ground`.
    pub builds_by_cover: Vec<Fx>,
}

/// Something that builds up on the ground, with its key.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroundCover {
    pub key: String,
    pub def: GroundDef,
}

impl std::ops::Deref for GroundCover {
    type Target = GroundDef;
    fn deref(&self) -> &GroundDef {
        &self.def
    }
}

impl std::ops::Deref for Weather {
    type Target = WeatherDef;
    fn deref(&self) -> &WeatherDef {
        &self.def
    }
}

/// The rules, weapons, block types and terrain a battle is fought with, validated
/// and ready for the simulation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Era {
    /// WarComputer's rules: the `rules` section.
    pub rules: Rules,
    pub weapons: Vec<WeaponProfile>,
    pub unit_types: Vec<UnitType>,
    /// Indexed by `TerrainId`, in key order.
    pub terrain: Vec<Terrain>,
    /// Indexed by `FormationId`, in key order.
    pub formations: Vec<Formation>,
    /// The `modifiers` section, in key order.
    pub modifiers: Vec<Modifier>,
    /// The `reactions` section, in key order.
    pub reactions: Vec<Reaction>,
    /// Weapon keys, indexed by `WeaponId`, for modifiers.
    pub weapon_keys: Vec<String>,
    /// Indexed by `LinkId`, in key order. A pack with no `links` has one: a
    /// mounted courier.
    pub links: Vec<Link>,
    /// The links between the general and his commanders, in order of
    /// preference: the rules' `command.links`, or every link.
    pub command_links: Vec<LinkId>,
    /// Indexed by `SignalId`, in key order.
    pub signals: Vec<Signal>,
    /// Indexed by `WeatherId`, in key order.
    pub weather: Vec<Weather>,
    /// What builds up on the ground, in key order.
    pub ground: Vec<GroundCover>,
    /// The ground covers' keys, for modifiers.
    pub ground_keys: Vec<String>,
    /// The packs' hooks, in pack order. Not a section: see
    /// `World::load_with_hooks`.
    #[serde(default)]
    pub hooks: Vec<crate::hooks::Hook>,
}

/// The War Pack sections an era is made from, parsed but not yet checked.
#[derive(Clone, Debug, Default)]
pub struct EraDef {
    pub rules: Rules,
    pub weapons: BTreeMap<String, WeaponProfile>,
    pub blocks: BTreeMap<String, UnitTypeDef>,
    pub terrain: BTreeMap<String, TerrainDef>,
    pub formations: BTreeMap<String, FormationDef>,
    pub modifiers: BTreeMap<String, Modifier>,
    pub reactions: BTreeMap<String, Reaction>,
    pub links: BTreeMap<String, LinkDef>,
    pub signals: BTreeMap<String, SignalDef>,
    pub weather: BTreeMap<String, WeatherDef>,
    pub ground: BTreeMap<String, GroundDef>,
}

impl Era {
    /// Reads the `rules`, `formations`, `modifiers`, `reactions`, `links`, `signals`, `weather` and `ground` (all
    /// optional),
    /// `weapons`, `blocks` and `terrain` sections of merged War Pack content; `section` returns
    /// one as RON text.
    pub fn load(section: impl Fn(&str) -> Option<String>) -> Result<Era, LoadError> {
        let mut problems = Problems::default();
        let def = EraDef {
            rules: read_section(&section, "rules", false, &mut problems),
            weapons: read_section(&section, "weapons", true, &mut problems),
            blocks: read_section(&section, "blocks", true, &mut problems),
            terrain: read_section(&section, "terrain", true, &mut problems),
            formations: read_section(&section, "formations", false, &mut problems),
            modifiers: read_section(&section, "modifiers", false, &mut problems),
            reactions: read_section(&section, "reactions", false, &mut problems),
            links: read_section(&section, "links", false, &mut problems),
            signals: read_section(&section, "signals", false, &mut problems),
            weather: read_section(&section, "weather", false, &mut problems),
            ground: read_section(&section, "ground", false, &mut problems),
        };
        // A section that didn't read would make everything that names it look wrong.
        problems.finish(())?;
        Era::compile(def)
    }

    pub fn compile(def: EraDef) -> Result<Era, LoadError> {
        let EraDef {
            rules,
            weapons,
            blocks,
            terrain,
            formations,
            modifiers,
            reactions,
            mut links,
            signals,
            weather,
            ground,
        } = def;
        let mut problems = Problems::default();
        if links.is_empty() {
            links.insert("courier".into(), LinkDef { name: "Courier".into(), ..LinkDef::default() });
        }
        if links.len() > usize::from(u8::MAX) {
            problems.section("links", "at most 255");
        }
        for (key, l) in &links {
            let share = |v: Fx| v >= Fx::ZERO && v <= Fx::ONE;
            if (!l.instant && l.speed <= Fx::ZERO) || l.base_delay < Fx::ZERO || l.range.is_some_and(|r| r <= Fx::ZERO)
            {
                problems.add("links", key, "speed and range must be positive; base_delay can't be negative");
            }
            if !share(l.capture_risk) || !share(l.jam_resist) {
                problems.add("links", key, "capture_risk and jam_resist must be in 0..1");
            }
        }
        let link_keys: Vec<&String> = links.keys().collect();
        // The links `keys` name, less unknown ones, which are reported against
        // entry `key` of `section`.
        let resolve_links = |problems: &mut Problems, section: &str, key: &str, keys: &[String]| -> Vec<LinkId> {
            keys.iter()
                .filter_map(|k| match link_keys.iter().position(|l| *l == k) {
                    Some(i) => Some(LinkId(i as u8)),
                    None => {
                        problems.add(section, key, format!("unknown link {k}"));
                        None
                    }
                })
                .collect()
        };
        let intel = &rules.intel;
        if intel.resolve < Fx::ZERO || intel.resolve > Fx::ONE || intel.group_gap < Fx::ZERO {
            problems.add("rules", "intel", "resolve must be in 0..1 and group_gap can't be negative");
        }
        let mut general_links = resolve_links(&mut problems, "rules", "command.links", &rules.command.links);
        if general_links.is_empty() {
            general_links = (0..links.len()).map(|i| LinkId(i as u8)).collect();
        }
        if signals.len() > usize::from(u8::MAX) {
            problems.section("signals", "at most 255");
        }
        let mut signal_list = Vec::new();
        for (key, s) in signals {
            if let [link] = resolve_links(&mut problems, "signals", &key, std::slice::from_ref(&s.link))[..] {
                signal_list.push(Signal { key, name: s.name, link });
            }
        }
        if formations.len() > usize::from(u8::MAX) {
            problems.section("formations", "at most 255");
        }
        for (key, f) in &formations {
            if f.disorder < Fx::ZERO || f.disorder > Fx::ONE {
                problems.add("formations", key, "disorder must be in 0..1");
            }
            let positive = [f.frontage, f.depth, f.density].iter().all(|v| *v > Fx::ZERO);
            if !positive || f.speed < Fx::ZERO || f.form_secs < Fx::ZERO {
                problems.add(
                    "formations",
                    key,
                    "frontage, depth and density must be positive; speed and form_secs can't be negative",
                );
            }
        }
        let formation_keys: Vec<&String> = formations.keys().collect();
        let weapon_keys: Vec<&String> = weapons.keys().collect();
        for (key, w) in &weapons {
            if w.lethality.is_empty() {
                problems.add("weapons", key, "lethality needs at least one point");
            }
            if w.lethality.windows(2).any(|p| p[1].0 < p[0].0) {
                problems.add("weapons", key, "lethality ranges must ascend");
            }
            if w.ammo.is_some_and(|a| a <= Fx::ZERO) {
                problems.add("weapons", key, "ammo must be positive when given");
            }
        }
        let mut unit_types = Vec::new();
        for (key, t) in &blocks {
            let weapon = t.weapon.as_ref().and_then(|w| match weapon_keys.iter().position(|k| *k == w) {
                Some(i) => Some(WeaponId(i as u16)),
                None => {
                    problems.add("blocks", key, format!("unknown weapon {w}"));
                    None
                }
            });
            if t.men == 0 || t.frontage <= Fx::ZERO || t.turn_secs <= Fx::ZERO {
                problems.add("blocks", key, "men, frontage and turn_secs must be positive");
            }
            if t.armor < Fx::ZERO || t.armor >= Fx::ONE {
                problems.add("blocks", key, "armor must be in 0..1");
            }
            let mut formation_ids = Vec::new();
            for f in &t.formations {
                match formation_keys.iter().position(|k| *k == f) {
                    Some(i) => formation_ids.push(FormationId(i as u8)),
                    None => problems.add("blocks", key, format!("unknown formation {f}")),
                }
            }
            if t.jammer.is_some_and(|j| j.radius <= Fx::ZERO || j.power < Fx::ZERO || j.power > Fx::ONE) {
                problems.add("blocks", key, "a jammer needs a positive radius and a power in 0..1");
            }
            let mut link_ids = resolve_links(&mut problems, "blocks", key, &t.links);
            if link_ids.is_empty() {
                link_ids.clone_from(&general_links);
            }
            let mut def = t.clone();
            def.charge_distance.get_or_insert(rules.combat.charge_distance);
            unit_types.push(UnitType { key: key.clone(), def, weapon, formation_ids, link_ids });
        }
        let mut covers = Vec::new();
        for (key, g) in ground {
            if let Some(p) = g.problem() {
                problems.add("ground", &key, p);
            }
            let mut def = g;
            if def.name.is_empty() {
                def.name.clone_from(&key);
            }
            covers.push(GroundCover { key, def });
        }
        let ground_keys: Vec<String> = covers.iter().map(|c| c.key.clone()).collect();
        // A per-cover table from a map by key, reporting covers that don't exist.
        let by_cover = |section: &str, key: &str, map: &BTreeMap<String, Fx>, problems: &mut Problems| {
            for k in map.keys().filter(|k| !ground_keys.contains(k)) {
                problems.add(section, key, format!("unknown ground cover {k}"));
            }
            ground_keys.iter().map(|k| map.get(k).copied().unwrap_or(Fx::ZERO)).collect::<Vec<Fx>>()
        };
        if terrain.len() > usize::from(u8::MAX) {
            problems.section("terrain", "at most 255 kinds");
        }
        let mut kinds = Vec::new();
        for (key, t) in terrain {
            let unit = |v: Fx| v >= Fx::ZERO && v <= Fx::ONE;
            if t.move_mult < Fx::ZERO || !unit(t.cover) || !unit(t.conceal) || t.obstruction < Fx::ZERO {
                problems.add(
                    "terrain",
                    &key,
                    "move_mult and obstruction can't be negative; cover and conceal must be in 0..1",
                );
            }
            if t.slows.values().any(|&v| v < Fx::ZERO || v >= Fx::ONE) {
                problems.add("terrain", &key, "slows must be at least 0 and below 1, or nothing could move");
            }
            let slows_by_cover = by_cover("terrain", &key, &t.slows, &mut problems);
            let mut def = t;
            if def.name.is_empty() {
                def.name.clone_from(&key);
            }
            kinds.push(Terrain { key, def, slows_by_cover });
        }
        if weather.len() > usize::from(u8::MAX) {
            problems.section("weather", "at most 255 kinds");
        }
        let mut skies = Vec::new();
        for (key, w) in weather {
            if let Some(p) = w.problem() {
                problems.add("weather", &key, p);
            }
            let builds_by_cover = by_cover("weather", &key, &w.builds, &mut problems);
            let mut def = w;
            if def.name.is_empty() {
                def.name.clone_from(&key);
            }
            skies.push(Weather { key, def, builds_by_cover });
        }
        let formations: Vec<Formation> = formations.into_iter().map(|(key, def)| Formation { key, def }).collect();
        let weapon_keys: Vec<String> = weapons.keys().cloned().collect();
        // Catch typos: every key and tag a modifier names must exist.
        for (key, m) in &modifiers {
            let w = &m.when;
            let tags = w.attacker.iter().chain(&w.target);
            for t in tags {
                let carried = unit_types.iter().any(|u| u.has_tag(t)) || formations.iter().any(|f| f.tags.contains(t));
                if !carried {
                    problems.add("modifiers", key, format!("no block type or formation has the tag {t}"));
                }
            }
            for f in w.attacker_formation.iter().chain(&w.target_formation) {
                if !formations.iter().any(|g| &g.key == f) {
                    problems.add("modifiers", key, format!("unknown formation {f}"));
                }
            }
            for t in w.attacker_terrain.iter().chain(&w.target_terrain) {
                if !kinds.iter().any(|k| &k.key == t) {
                    problems.add("modifiers", key, format!("unknown terrain {t}"));
                }
            }
            for wk in w.weapon.iter().filter(|wk| !weapon_keys.contains(wk)) {
                problems.add("modifiers", key, format!("unknown weapon {wk}"));
            }
            for g in w.ground.keys().chain(w.ground_below.keys()).filter(|g| !ground_keys.contains(g)) {
                problems.add("modifiers", key, format!("unknown ground cover {g}"));
            }
        }
        for (key, r) in &reactions {
            if let Some(p) = r.problem() {
                problems.add("reactions", key, p);
            }
            let tags = r.subject.iter().chain(&r.target).chain(r.effects.iter().flat_map(|e| &e.tags));
            for t in tags {
                let carried = unit_types.iter().any(|u| u.has_tag(t)) || formations.iter().any(|f| f.tags.contains(t));
                if !carried {
                    problems.add("reactions", key, format!("no block type or formation has the tag {t}"));
                }
            }
            for w in &r.weather {
                if !skies.iter().any(|s| &s.key == w || s.tags.contains(w)) {
                    problems.add("reactions", key, format!("no weather is called or tagged {w}"));
                }
            }
        }
        problems.finish(Era {
            rules,
            weapons: weapons.into_values().collect(),
            unit_types,
            terrain: kinds,
            formations,
            modifiers: modifiers.into_values().collect(),
            reactions: reactions.into_values().collect(),
            weapon_keys,
            links: links
                .into_iter()
                .map(|(key, mut def)| {
                    if def.name.is_empty() {
                        def.name.clone_from(&key);
                    }
                    Link { key, def }
                })
                .collect(),
            command_links: general_links,
            signals: signal_list,
            weather: skies,
            ground: covers,
            ground_keys,
            hooks: Vec::new(),
        })
    }

    pub fn unit_type(&self, id: UnitTypeId) -> &UnitType {
        &self.unit_types[id.0 as usize]
    }

    pub fn unit_type_id(&self, key: &str) -> Option<UnitTypeId> {
        self.unit_types.iter().position(|t| t.key == key).map(|i| UnitTypeId(i as u16))
    }

    pub fn weapon(&self, id: WeaponId) -> &WeaponProfile {
        &self.weapons[id.0 as usize]
    }

    pub fn terrain(&self, id: TerrainId) -> &Terrain {
        &self.terrain[id.index()]
    }

    pub fn formation(&self, id: FormationId) -> &Formation {
        &self.formations[id.index()]
    }

    pub fn formation_id(&self, key: &str) -> Option<FormationId> {
        self.formations.iter().position(|f| f.key == key).map(|i| FormationId(i as u8))
    }

    pub fn link(&self, id: LinkId) -> &Link {
        &self.links[id.index()]
    }

    pub fn signal(&self, id: SignalId) -> &Signal {
        &self.signals[id.index()]
    }

    pub fn terrain_id(&self, key: &str) -> Option<TerrainId> {
        self.terrain.iter().position(|t| t.key == key).map(|i| TerrainId(i as u8))
    }

    pub fn weather(&self, id: WeatherId) -> &Weather {
        &self.weather[id.index()]
    }

    pub fn weather_id(&self, key: &str) -> Option<WeatherId> {
        self.weather.iter().position(|w| w.key == key).map(|i| WeatherId(i as u8))
    }
}

/// An axis-aligned rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * Fx::HALF
    }

    pub fn clamp(&self, p: Vec2) -> Vec2 {
        p.clamp(self.min, self.max)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitDef {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub pos: Vec2,
    /// Direction the unit faces; need not be normalized. (0, -1) is north.
    pub facing: Vec2,
    /// How tired it starts, 0..1: an army that force-marched arrives tired.
    #[serde(default)]
    pub fatigue: Fx,
    /// The key of the side's command it starts in; under the general when left
    /// out.
    #[serde(default)]
    pub command: Option<String>,
}

/// A command: a group of blocks under one commander, such as a wing, a corps or
/// a reserve. Commands nest.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandDef {
    /// For blocks and other commands to name it by.
    pub key: String,
    /// What players read: "Right wing", "I Corps (d'Erlon)".
    pub name: String,
    /// The key of the command it belongs to; the general's own when left out.
    #[serde(default)]
    pub under: Option<String>,
    /// Where its commander starts.
    pub pos: Vec2,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SideDef {
    pub name: String,
    /// Display colour for the front-end, e.g. "#3a64c8".
    pub color: String,
    pub general: Vec2,
    pub deploy_zone: Rect,
    /// How eager this army is to attack, 0..1, when an AI leads it. A trait of the
    /// army (Gallic hosts charged; others waited), not of the AI's skill.
    #[serde(default)]
    pub aggression: Option<Fx>,
    /// The commands the general leads through commanders. Blocks in none are
    /// under the general himself.
    #[serde(default)]
    pub commands: Vec<CommandDef>,
    pub units: Vec<UnitDef>,
    /// What this side's general knows of the enemy before the battle: reports,
    /// never the truth. Each is a group in his picture and his commanders'.
    #[serde(default)]
    pub intel: Vec<ReportDef>,
}

/// A report in a side's briefing about some enemy blocks: where they are
/// thought to be and, if it says, what they are and how many men.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportDef {
    /// The enemy blocks it is about, by name. The report says where they are,
    /// never which blocks they are: it reads as a group, however many.
    pub units: Vec<String>,
    /// Where they are thought to be, give or take `error` metres at the start
    /// of the battle.
    pub pos: Vec2,
    pub error: Fx,
    /// How old the report is when the battle begins, in seconds.
    #[serde(default)]
    pub age: u32,
    /// Who it came from, for players to read: "scouts", "a deserter".
    #[serde(default)]
    pub by: String,
    /// The block type they are taken for, if not what they are.
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    /// How many men it says, low to high. Left out, a block of the type
    /// they are taken for is guessed at its usual strength, loosely.
    #[serde(default)]
    pub men: Option<(u32, u32)>,
}

/// A battle, from the `scenarios` section.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioDef {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The era as players read it, shown with the battle's name.
    pub era: String,
    pub map: MapDef,
    pub sides: Vec<SideDef>,
    /// The battle ends after this many minutes of battle time.
    #[serde(default = "default_minutes")]
    pub max_minutes: u32,
    /// Conditions for modifiers to test that the weather doesn't cover, such as
    /// "night".
    #[serde(default)]
    pub conditions: Vec<String>,
    /// The weather the battle starts in, how wet the ground is, and how the
    /// weather changes. Fair and dry when left out.
    #[serde(default)]
    pub weather: WeatherPlanDef,
}

impl ScenarioDef {
    /// The one enemy block of `side`'s called `name`: its army, and its place
    /// in that army's list.
    pub(crate) fn enemy_named(&self, side: &SideDef, name: &str) -> Result<(usize, usize), String> {
        let mut found = self.sides.iter().enumerate().flat_map(|(s, sd)| {
            sd.units.iter().enumerate().filter(|(_, u)| u.name == name).map(move |(i, _)| (s, i, sd))
        });
        match (found.next(), found.next()) {
            (Some((_, _, sd)), None) if std::ptr::eq(sd, side) => Err(format!("{name} is one of its own blocks")),
            (Some((s, i, _)), None) => Ok((s, i)),
            (None, _) => Err(format!("no block is called {name}")),
            (Some(_), Some(_)) => Err(format!("more than one block is called {name}")),
        }
    }
}

/// A scenario's weather.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeatherPlanDef {
    /// A key in the `weather` section. Fair weather, which changes nothing,
    /// when left out.
    pub start: Option<String>,
    /// How thick each ground cover lies when the battle starts, 0..1:
    /// `{ "mud": 0.7 }` after a night's rain.
    pub ground: BTreeMap<String, Fx>,
    pub changes: Vec<WeatherChangeDef>,
}

/// A change in the weather.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherChangeDef {
    /// Minutes into the battle.
    pub after: u32,
    /// It comes at some time within this many minutes after `after`.
    #[serde(default)]
    pub within: u32,
    /// The weather it turns to: a key in the `weather` section.
    pub to: String,
    /// The chance it happens at all.
    #[serde(default = "one")]
    pub chance: Fx,
}

/// A validated scenario with its map built.
#[derive(Clone, Debug)]
pub struct Scenario {
    pub def: ScenarioDef,
    pub map: Map,
}

impl Scenario {
    pub fn from_ron(src: &str, era: &Era) -> Result<Scenario, LoadError> {
        Scenario::compile(parse_ron("scenarios", src)?, era)
    }

    /// Problems are reported against the `scenarios` section; the caller, who
    /// knows the scenario's key, fills it in.
    pub fn compile(def: ScenarioDef, era: &Era) -> Result<Scenario, LoadError> {
        let mut problems = Problems::default();
        let mut problem = |message: String| problems.section("scenarios", message);
        if def.sides.len() < 2 || def.sides.len() > 8 {
            problem("a scenario needs 2 to 8 sides".into());
        }
        let map = Map::build(&def.map, |key| era.terrain_id(key));
        // With no map to measure against, positions go unchecked.
        let on_map = |p: Vec2| map.as_ref().is_err() || map.as_ref().is_ok_and(|m| m.bounds().contains(p));
        let commands: usize = def.sides.iter().map(|s| s.commands.len()).sum();
        if commands > usize::from(u8::MAX) {
            problem("at most 255 commands in all".into());
        }
        for side in &def.sides {
            if !on_map(side.general) {
                problem(format!("{}: general is off the map", side.name));
            }
            let key = |k: &str| side.commands.iter().position(|c| c.key == k);
            for (i, c) in side.commands.iter().enumerate() {
                if key(&c.key) != Some(i) {
                    problem(format!("{} / {}: two commands with this key", side.name, c.key));
                }
                if !on_map(c.pos) {
                    problem(format!("{} / {}: commander is off the map", side.name, c.key));
                }
                // Each command must sit under an earlier one, so there are no loops.
                if let Some(up) = &c.under
                    && key(up).is_none_or(|j| j >= i)
                {
                    problem(format!("{} / {}: `under` must name a command listed before it", side.name, c.key));
                }
            }
            for u in &side.units {
                if let Some(k) = u.command.as_deref().filter(|k| key(k).is_none()) {
                    problem(format!("{} / {}: no command named {k}", side.name, u.name));
                }
                if era.unit_type_id(&u.kind).is_none() {
                    problem(format!("{} / {}: unknown block type {}", side.name, u.name, u.kind));
                }
                if !on_map(u.pos) {
                    problem(format!("{} / {}: off the map", side.name, u.name));
                }
                if u.facing == Vec2::ZERO {
                    problem(format!("{} / {}: facing must not be zero", side.name, u.name));
                }
                if u.fatigue < Fx::ZERO || u.fatigue > Fx::ONE {
                    problem(format!("{} / {}: fatigue must be in 0..1", side.name, u.name));
                }
            }
            let mut reported: Vec<&str> = Vec::new();
            for (k, r) in side.intel.iter().enumerate() {
                let report = format!("{} / intel {}", side.name, k + 1);
                if r.units.is_empty() {
                    problem(format!("{report}: name the enemy blocks it is about"));
                }
                let mut armies = Vec::new();
                for name in &r.units {
                    match def.enemy_named(side, name) {
                        Ok((army, _)) => armies.push(army),
                        Err(why) => problem(format!("{report}: {why}")),
                    }
                    if reported.contains(&name.as_str()) {
                        problem(format!("{report}: {name} is in an earlier report"));
                    }
                    reported.push(name);
                }
                armies.sort_unstable();
                armies.dedup();
                if armies.len() > 1 {
                    problem(format!("{report}: its blocks must all be of one army"));
                }
                if !on_map(r.pos) {
                    problem(format!("{report}: off the map"));
                }
                if r.error < Fx::ZERO {
                    problem(format!("{report}: error can't be negative"));
                }
                if let Some(k) = r.kind.as_deref().filter(|k| era.unit_type_id(k).is_none()) {
                    problem(format!("{report}: unknown block type {k}"));
                }
                if r.men.is_some_and(|(low, high)| low > high) {
                    problem(format!("{report}: men must run low to high"));
                }
            }
        }
        let plan = &def.weather;
        let kinds = plan.start.iter().chain(plan.changes.iter().map(|c| &c.to));
        for k in kinds.filter(|k| era.weather_id(k).is_none()) {
            problem(format!("weather: unknown weather {k}"));
        }
        for (k, &v) in &plan.ground {
            if !era.ground_keys.contains(k) {
                problem(format!("weather: unknown ground cover {k}"));
            }
            if v < Fx::ZERO || v > Fx::ONE {
                problem(format!("weather: {k} must be in 0..1"));
            }
        }
        if plan.changes.iter().any(|c| c.chance < Fx::ZERO || c.chance > Fx::ONE) {
            problem("weather: a change's chance must be in 0..1".into());
        }
        match map {
            Ok(map) => problems.finish(Scenario { def, map }),
            Err(e) => {
                problems.extend(e);
                Err(LoadError(problems.0))
            }
        }
    }
}

fn scouting() -> Fx {
    Fx::ratio(3, 10)
}

fn one() -> Fx {
    Fx::ONE
}

fn two() -> Fx {
    Fx::from_int(2)
}

fn default_minutes() -> u32 {
    240
}
