//! Era and scenario definitions as written in data files (RON), and their compiled,
//! validated form. Eras are data, not code: a new era is a new file.

use std::collections::BTreeMap;
use std::fmt;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};
use warcomputer::{CombatRules, WeaponProfile};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum UnitClass {
    Infantry,
    Cavalry,
    Artillery,
}

/// Ground cover. The effect of each kind is defined per era.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TerrainKind {
    #[default]
    Open,
    Woods,
    Town,
    Marsh,
}

impl TerrainKind {
    pub const ALL: [TerrainKind; 4] = [TerrainKind::Open, TerrainKind::Woods, TerrainKind::Town, TerrainKind::Marsh];

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TerrainDef {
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CourierDef {
    /// Messenger speed in m/s.
    pub speed: Fx,
    /// Seconds to write and hand over an order before the messenger rides.
    pub base_delay_secs: Fx,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitTypeDef {
    pub name: String,
    pub class: UnitClass,
    pub men: u32,
    /// Marching speed in m/s.
    pub speed: Fx,
    /// Speed when charging home (within `charge_distance` of the target).
    #[serde(default)]
    pub charge_speed: Option<Fx>,
    /// Distance from the target at which it breaks into a charge. Default 150 m.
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
    pub fn charge_distance(&self) -> Fx {
        self.charge_distance.unwrap_or(crate::world::CHARGE_DISTANCE)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EraDef {
    pub id: String,
    pub name: String,
    pub courier: CourierDef,
    #[serde(default)]
    pub combat: CombatRules,
    pub weapons: BTreeMap<String, WeaponProfile>,
    pub unit_types: BTreeMap<String, UnitTypeDef>,
    pub terrain: BTreeMap<TerrainKind, TerrainDef>,
    /// How far the army's general (with a telescope) can see.
    pub general_sight: Fx,
    /// An army quits the field when its fighting units hold less than this share of
    /// its starting strength.
    #[serde(default = "army_breaks_below")]
    pub army_breaks_below: Fx,
    /// Each time a unit routs, the morale it can recover to drops by this share of
    /// its starting morale. Units that have broken once are brittle.
    #[serde(default = "rout_cap_loss")]
    pub rout_cap_loss: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UnitTypeId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WeaponId(pub u16);

/// A unit type with its weapon resolved.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitType {
    pub key: String,
    pub def: UnitTypeDef,
    pub weapon: Option<WeaponId>,
}

impl std::ops::Deref for UnitType {
    type Target = UnitTypeDef;
    fn deref(&self) -> &UnitTypeDef {
        &self.def
    }
}

/// A validated era, ready for the simulation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Era {
    pub id: String,
    pub name: String,
    pub courier: CourierDef,
    pub combat: CombatRules,
    pub weapons: Vec<WeaponProfile>,
    pub unit_types: Vec<UnitType>,
    /// Indexed by `TerrainKind::index()`.
    pub terrain: Vec<TerrainDef>,
    pub general_sight: Fx,
    pub army_breaks_below: Fx,
    pub rout_cap_loss: Fx,
}

impl Era {
    pub fn from_ron(src: &str) -> Result<Era, LoadError> {
        Era::compile(parse_ron("era", src)?)
    }

    pub fn compile(def: EraDef) -> Result<Era, LoadError> {
        let weapon_keys: Vec<&String> = def.weapons.keys().collect();
        for (key, w) in &def.weapons {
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
        for (key, t) in &def.unit_types {
            let weapon = match &t.weapon {
                None => None,
                Some(w) => match weapon_keys.iter().position(|k| *k == w) {
                    Some(i) => Some(WeaponId(i as u16)),
                    None => return err(format!("unit type {key}: unknown weapon {w}")),
                },
            };
            if t.men == 0 || t.frontage <= Fx::ZERO || t.turn_secs <= Fx::ZERO {
                return err(format!("unit type {key}: men, frontage and turn_secs must be positive"));
            }
            if t.armor < Fx::ZERO || t.armor >= Fx::ONE {
                return err(format!("unit type {key}: armor must be in 0..1"));
            }
            unit_types.push(UnitType { key: key.clone(), def: t.clone(), weapon });
        }
        let mut terrain = Vec::new();
        for kind in TerrainKind::ALL {
            match def.terrain.get(&kind) {
                Some(t) => terrain.push(t.clone()),
                None => return err(format!("era {}: terrain {kind:?} is not defined", def.id)),
            }
        }
        Ok(Era {
            id: def.id,
            name: def.name,
            courier: def.courier,
            combat: def.combat,
            weapons: def.weapons.into_values().collect(),
            unit_types,
            terrain,
            general_sight: def.general_sight,
            army_breaks_below: def.army_breaks_below,
            rout_cap_loss: def.rout_cap_loss,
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

    pub fn terrain(&self, kind: TerrainKind) -> &TerrainDef {
        &self.terrain[kind.index()]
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
pub struct UnitDef {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub pos: Vec2,
    /// Direction the unit faces; need not be normalized. (0, -1) is north.
    pub facing: Vec2,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    pub units: Vec<UnitDef>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioDef {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The `id` of the era this scenario is written for.
    pub era: String,
    pub map: MapDef,
    pub sides: Vec<SideDef>,
    /// The battle ends after this many minutes of battle time.
    #[serde(default = "default_minutes")]
    pub max_minutes: u32,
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
        if def.era != era.id {
            return err(format!("scenario is for era {}, not {}", def.era, era.id));
        }
        if def.sides.len() < 2 || def.sides.len() > 8 {
            return err("a scenario needs 2 to 8 sides");
        }
        let map = Map::build(&def.map)?;
        let bounds = map.bounds();
        for side in &def.sides {
            if !bounds.contains(side.general) {
                return err(format!("{}: general is off the map", side.name));
            }
            for u in &side.units {
                if era.unit_type_id(&u.kind).is_none() {
                    return err(format!("{} / {}: unknown unit type {}", side.name, u.name, u.kind));
                }
                if !bounds.contains(u.pos) {
                    return err(format!("{} / {}: off the map", side.name, u.name));
                }
                if u.facing == Vec2::ZERO {
                    return err(format!("{} / {}: facing must not be zero", side.name, u.name));
                }
            }
        }
        Ok(Scenario { def, map })
    }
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

fn army_breaks_below() -> Fx {
    Fx::ratio(4, 10)
}

fn rout_cap_loss() -> Fx {
    Fx::ratio(15, 100)
}
