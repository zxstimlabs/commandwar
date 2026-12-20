//! What WarSim reads from War Packs, as written (RON) and in its compiled,
//! validated form: the `rules`, `weapons`, `blocks` and `terrain` a battle is fought
//! with, and the `scenarios`. Eras are data, not code: a new era is a new pack.

use std::collections::BTreeMap;
use std::fmt;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::links::LinkDef;
use warcomputer::modifiers::Modifier;
use warcomputer::{Rules, WeaponProfile};

use crate::map::{Map, MapDef};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError(pub String);

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LoadError {}

fn err<T>(msg: impl Into<String>) -> Result<T, LoadError> {
    Err(LoadError(msg.into()))
}

pub(crate) fn parse_ron<T: serde::de::DeserializeOwned>(what: &str, src: &str) -> Result<T, LoadError> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(src)
        .map_err(|e| LoadError(format!("{what}: {e}")))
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
}

impl std::ops::Deref for Terrain {
    type Target = TerrainDef;
    fn deref(&self) -> &TerrainDef {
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
    pub links: BTreeMap<String, LinkDef>,
    pub signals: BTreeMap<String, SignalDef>,
}

impl Era {
    /// Reads the `rules`, `formations`, `modifiers`, `links` and `signals` (all optional),
    /// `weapons`, `blocks` and `terrain` sections of merged War Pack content; `section` returns
    /// one as RON text.
    pub fn load(section: impl Fn(&str) -> Option<String>) -> Result<Era, LoadError> {
        let need = |name: &str| section(name).ok_or_else(|| LoadError(format!("the packs have no `{name}` section")));
        let rules = match section("rules") {
            Some(src) => parse_ron("rules", &src)?,
            None => Rules::default(),
        };
        // A section left out is an empty map.
        let map = |name: &str| section(name).unwrap_or_else(|| "{}".into());
        Era::compile(EraDef {
            rules,
            weapons: parse_ron("weapons", &need("weapons")?)?,
            blocks: parse_ron("blocks", &need("blocks")?)?,
            terrain: parse_ron("terrain", &need("terrain")?)?,
            formations: parse_ron("formations", &map("formations"))?,
            modifiers: parse_ron("modifiers", &map("modifiers"))?,
            links: parse_ron("links", &map("links"))?,
            signals: parse_ron("signals", &map("signals"))?,
        })
    }

    pub fn compile(def: EraDef) -> Result<Era, LoadError> {
        let EraDef { rules, weapons, blocks, terrain, formations, modifiers, mut links, signals } = def;
        if links.is_empty() {
            links.insert("courier".into(), LinkDef { name: "Courier".into(), ..LinkDef::default() });
        }
        if links.len() > usize::from(u8::MAX) {
            return err("links: at most 255");
        }
        for (key, l) in &links {
            let share = |v: Fx| v >= Fx::ZERO && v <= Fx::ONE;
            if (!l.instant && l.speed <= Fx::ZERO) || l.base_delay < Fx::ZERO || l.range.is_some_and(|r| r <= Fx::ZERO)
            {
                return err(format!("link {key}: speed and range must be positive; base_delay can't be negative"));
            }
            if !share(l.capture_risk) || !share(l.jam_resist) {
                return err(format!("link {key}: capture_risk and jam_resist must be in 0..1"));
            }
        }
        let link_keys: Vec<&String> = links.keys().collect();
        let resolve_links = |owner: &str, keys: &[String]| -> Result<Vec<LinkId>, LoadError> {
            keys.iter()
                .map(|k| match link_keys.iter().position(|l| *l == k) {
                    Some(i) => Ok(LinkId(i as u8)),
                    None => err(format!("{owner}: unknown link {k}")),
                })
                .collect()
        };
        let mut general_links = resolve_links("rules.command.links", &rules.command.links)?;
        if general_links.is_empty() {
            general_links = (0..links.len()).map(|i| LinkId(i as u8)).collect();
        }
        if signals.len() > usize::from(u8::MAX) {
            return err("signals: at most 255");
        }
        let signals = signals
            .into_iter()
            .map(|(key, s)| {
                let link = resolve_links(&format!("signal {key}"), std::slice::from_ref(&s.link))?[0];
                Ok(Signal { key, name: s.name, link })
            })
            .collect::<Result<Vec<_>, LoadError>>()?;
        if formations.len() > usize::from(u8::MAX) {
            return err("formations: at most 255");
        }
        for (key, f) in &formations {
            if f.disorder < Fx::ZERO || f.disorder > Fx::ONE {
                return err(format!("formation {key}: disorder must be in 0..1"));
            }
            let positive = [f.frontage, f.depth, f.density].iter().all(|v| *v > Fx::ZERO);
            if !positive || f.speed < Fx::ZERO || f.form_secs < Fx::ZERO {
                return err(format!(
                    "formation {key}: frontage, depth and density must be positive; speed and form_secs can't be negative"
                ));
            }
        }
        let formation_keys: Vec<&String> = formations.keys().collect();
        let weapon_keys: Vec<&String> = weapons.keys().collect();
        for (key, w) in &weapons {
            if w.lethality.is_empty() {
                return err(format!("weapon {key}: lethality needs at least one point"));
            }
            if w.lethality.windows(2).any(|p| p[1].0 < p[0].0) {
                return err(format!("weapon {key}: lethality ranges must ascend"));
            }
            if w.ammo.is_some_and(|a| a <= Fx::ZERO) {
                return err(format!("weapon {key}: ammo must be positive when given"));
            }
        }
        let mut unit_types = Vec::new();
        for (key, t) in &blocks {
            let weapon = match &t.weapon {
                None => None,
                Some(w) => match weapon_keys.iter().position(|k| *k == w) {
                    Some(i) => Some(WeaponId(i as u16)),
                    None => return err(format!("block {key}: unknown weapon {w}")),
                },
            };
            if t.men == 0 || t.frontage <= Fx::ZERO || t.turn_secs <= Fx::ZERO {
                return err(format!("block {key}: men, frontage and turn_secs must be positive"));
            }
            if t.armor < Fx::ZERO || t.armor >= Fx::ONE {
                return err(format!("block {key}: armor must be in 0..1"));
            }
            let mut formation_ids = Vec::new();
            for f in &t.formations {
                match formation_keys.iter().position(|k| *k == f) {
                    Some(i) => formation_ids.push(FormationId(i as u8)),
                    None => return err(format!("block {key}: unknown formation {f}")),
                }
            }
            if t.jammer.is_some_and(|j| j.radius <= Fx::ZERO || j.power < Fx::ZERO || j.power > Fx::ONE) {
                return err(format!("block {key}: a jammer needs a positive radius and a power in 0..1"));
            }
            let mut link_ids = resolve_links(&format!("block {key}"), &t.links)?;
            if link_ids.is_empty() {
                link_ids.clone_from(&general_links);
            }
            let mut def = t.clone();
            def.charge_distance.get_or_insert(rules.combat.charge_distance);
            unit_types.push(UnitType { key: key.clone(), def, weapon, formation_ids, link_ids });
        }
        if terrain.len() > usize::from(u8::MAX) {
            return err("terrain: at most 255 kinds");
        }
        let mut kinds = Vec::new();
        for (key, t) in terrain {
            let unit = |v: Fx| v >= Fx::ZERO && v <= Fx::ONE;
            if t.move_mult < Fx::ZERO || !unit(t.cover) || !unit(t.conceal) || t.obstruction < Fx::ZERO {
                return err(format!(
                    "terrain {key}: move_mult and obstruction can't be negative; cover and conceal must be in 0..1"
                ));
            }
            let mut def = t;
            if def.name.is_empty() {
                def.name.clone_from(&key);
            }
            kinds.push(Terrain { key, def });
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
                    return err(format!("modifier {key}: no block type or formation has the tag {t}"));
                }
            }
            for f in w.attacker_formation.iter().chain(&w.target_formation) {
                if !formations.iter().any(|g| &g.key == f) {
                    return err(format!("modifier {key}: unknown formation {f}"));
                }
            }
            for t in w.attacker_terrain.iter().chain(&w.target_terrain) {
                if !kinds.iter().any(|k| &k.key == t) {
                    return err(format!("modifier {key}: unknown terrain {t}"));
                }
            }
            if let Some(wk) = w.weapon.iter().find(|wk| !weapon_keys.contains(wk)) {
                return err(format!("modifier {key}: unknown weapon {wk}"));
            }
        }
        Ok(Era {
            rules,
            weapons: weapons.into_values().collect(),
            unit_types,
            terrain: kinds,
            formations,
            modifiers: modifiers.into_values().collect(),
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
            signals,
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
    /// The weather, ground and light, such as "rain" or "soaked_ground", for
    /// modifiers to test.
    #[serde(default)]
    pub conditions: Vec<String>,
}

/// A validated scenario with its map built.
#[derive(Clone, Debug)]
pub struct Scenario {
    pub def: ScenarioDef,
    pub map: Map,
}

impl Scenario {
    pub fn from_ron(src: &str, era: &Era) -> Result<Scenario, LoadError> {
        Scenario::compile(parse_ron("scenario", src)?, era)
    }

    pub fn compile(def: ScenarioDef, era: &Era) -> Result<Scenario, LoadError> {
        if def.sides.len() < 2 || def.sides.len() > 8 {
            return err("a scenario needs 2 to 8 sides");
        }
        let map = Map::build(&def.map, |key| era.terrain_id(key))?;
        let bounds = map.bounds();
        let commands: usize = def.sides.iter().map(|s| s.commands.len()).sum();
        if commands > usize::from(u8::MAX) {
            return err("at most 255 commands in all");
        }
        for side in &def.sides {
            if !bounds.contains(side.general) {
                return err(format!("{}: general is off the map", side.name));
            }
            let key = |k: &str| side.commands.iter().position(|c| c.key == k);
            for (i, c) in side.commands.iter().enumerate() {
                if key(&c.key) != Some(i) {
                    return err(format!("{} / {}: two commands with this key", side.name, c.key));
                }
                if !bounds.contains(c.pos) {
                    return err(format!("{} / {}: commander is off the map", side.name, c.key));
                }
                // Each command must sit under an earlier one, so there are no loops.
                if let Some(up) = &c.under
                    && key(up).is_none_or(|j| j >= i)
                {
                    return err(format!("{} / {}: `under` must name a command listed before it", side.name, c.key));
                }
            }
            if let Some(u) = side.units.iter().find(|u| u.command.as_deref().is_some_and(|k| key(k).is_none())) {
                return err(format!(
                    "{} / {}: no command named {}",
                    side.name,
                    u.name,
                    u.command.as_deref().unwrap_or("")
                ));
            }
            for u in &side.units {
                if era.unit_type_id(&u.kind).is_none() {
                    return err(format!("{} / {}: unknown block type {}", side.name, u.name, u.kind));
                }
                if !bounds.contains(u.pos) {
                    return err(format!("{} / {}: off the map", side.name, u.name));
                }
                if u.facing == Vec2::ZERO {
                    return err(format!("{} / {}: facing must not be zero", side.name, u.name));
                }
                if u.fatigue < Fx::ZERO || u.fatigue > Fx::ONE {
                    return err(format!("{} / {}: fatigue must be in 0..1", side.name, u.name));
                }
            }
        }
        Ok(Scenario { def, map })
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
