//! Static description of a battle for front-ends: the map, the sides and the
//! order of battle. Sent once when a battle loads; per-tick state travels in a
//! compact buffer built by the host.

use serde::Serialize;

use crate::data::{FormationId, Rect, SignalId, WeatherId};
use crate::picture::ContactId;
use crate::world::{LeaderId, SideId, TICK_SECS, UnitId, World};

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct BattleInfo {
    pub name: String,
    pub description: String,
    pub era: String,
    /// Conditions the scenario names beyond the weather, as War Pack keys.
    pub conditions: Vec<String>,
    /// Every kind of weather in the War Packs, indexed by `WeatherId`. Which one
    /// is blowing, and what lies on the ground, comes with `WeatherNow`.
    pub weather: Vec<WeatherInfo>,
    /// Every ground cover in the War Packs (mud, snow), in the order
    /// `WeatherNow::ground` gives them.
    pub ground: Vec<GroundInfo>,
    pub tick_secs: f64,
    pub max_ticks: u32,
    /// An army quits the field when the share of its men in fighting units drops below this.
    pub army_breaks_below: f64,
    pub map: MapInfo,
    /// Every formation in the War Packs, indexed by `FormationId`.
    pub formations: Vec<FormationInfo>,
    /// Every link in the War Packs, indexed by `LinkId`.
    pub links: Vec<LinkInfo>,
    pub sides: Vec<SideInfo>,
    /// Every block type in the War Packs, indexed by type id: enemy contacts are
    /// drawn as the type they are taken for.
    pub types: Vec<TypeInfo>,
    /// The viewer's own blocks only. The enemy's are known only as contacts.
    pub units: Vec<UnitInfo>,
    /// The viewer's commanders, in `LeaderId` order.
    pub leaders: Vec<LeaderInfo>,
    /// The signals the War Packs define, indexed by `SignalId`.
    pub signals: Vec<SignalInfo>,
    /// The viewer's briefing: the reports its general had of the enemy before
    /// the battle, as they were given. They stay after their contacts end.
    pub briefing: Vec<BriefingInfo>,
}

/// A report in the viewer's briefing. It names no enemy block, and never says
/// what the report didn't.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BriefingInfo {
    /// The group it made in the viewer's picture, matching contact rows' `id`.
    pub contact: ContactId,
    /// Who it came from: "scouts", "a deserter".
    pub by: String,
    /// How old it was when the battle began, in seconds.
    pub age: u32,
    /// The type it gave, as an index into `types`.
    #[serde(rename = "type")]
    pub kind: u16,
    pub x: f64,
    pub y: f64,
    /// Give or take this many metres.
    pub error: f64,
    /// How many men it said, low to high; none when it didn't say.
    pub men: Option<[u32; 2]>,
    /// How many blocks the group seemed to hold, low to high.
    pub blocks: [u32; 2],
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LeaderInfo {
    pub id: LeaderId,
    /// What players read: "Right wing".
    pub name: String,
    /// The commander above him; none when he answers to the general.
    pub superior: Option<LeaderId>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WeatherInfo {
    pub key: String,
    pub name: String,
    /// The pack's words for it: `wet`, `cold`, `fog`.
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GroundInfo {
    pub key: String,
    pub name: String,
}

/// The weather now. Everyone sees it; no one sees what is still to come.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WeatherNow {
    /// An index into `BattleInfo::weather`; none in fair weather.
    pub weather: Option<WeatherId>,
    /// How thick each ground cover lies, 0..1, in `BattleInfo::ground` order.
    pub ground: Vec<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SignalInfo {
    pub id: SignalId,
    pub key: String,
    pub name: String,
    /// The link it goes out over, as an index into `links`.
    pub link: u8,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LinkInfo {
    pub key: String,
    pub name: String,
    /// A signal or a wire: no messenger crosses the map.
    pub instant: bool,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FormationInfo {
    /// The War Packs' key, for choosing art.
    pub key: String,
    pub name: String,
    /// Multipliers on a unit's frontage and depth.
    pub frontage: f64,
    pub depth: f64,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MapInfo {
    pub width: f64,
    pub height: f64,
    pub cell: f64,
    pub cols: u32,
    pub rows: u32,
    /// Ground cover per cell, row-major; values index `terrain_kinds`.
    pub terrain: Vec<u8>,
    /// The `terrain` keys of the War Packs, for choosing art.
    pub terrain_kinds: Vec<String>,
    /// What players read for each kind.
    pub terrain_names: Vec<String>,
    /// Elevation in metres at grid corners, row-major, `(cols + 1) * (rows + 1)`.
    pub heights: Vec<f32>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SideInfo {
    pub id: SideId,
    pub name: String,
    pub color: String,
    pub deploy_zone: Rect,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TypeInfo {
    pub key: String,
    pub name: String,
    /// Its tags, such as `foot` or `mounted`, for choosing art.
    pub tags: Vec<String>,
    /// Men at full strength.
    pub men: u32,
    pub frontage: f64,
    pub depth: f64,
    /// Longest weapon range in metres; 0 without missile weapons.
    pub range: f64,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnitInfo {
    pub id: UnitId,
    pub side: SideId,
    pub name: String,
    /// The block type's key in its War Pack: stable when a pack renames or
    /// translates the type, so front-ends look its art up by this.
    pub type_key: String,
    /// The block type's name, for display.
    pub type_name: String,
    /// The block type's tags, such as `foot` or `mounted`, for choosing art.
    pub tags: Vec<String>,
    pub start_men: u32,
    /// In the unit's type's first formation, or its only way of standing.
    pub frontage: f64,
    pub depth: f64,
    /// The formations it can take up, the first being the one it starts in.
    pub formations: Vec<FormationId>,
    /// Longest weapon range in metres; 0 for units without missile weapons.
    pub range: f64,
    /// Name of its missile weapon, if any.
    pub weapon: Option<String>,
    /// Missiles each man starts with; none when the supply is effectively unlimited.
    pub ammo: Option<f64>,
    /// Stands off at this range to shoot; 0 for troops that close to hand-to-hand.
    pub engage_range: f64,
    /// Shields and body armour, 0..1.
    pub armor: f64,
}

impl World {
    /// What `viewer` knows before the battle: the field, the forces' colours, its
    /// own blocks, and every type a block could be.
    pub fn info(&self, viewer: SideId) -> BattleInfo {
        let m = &self.map;
        BattleInfo {
            name: self.name.clone(),
            description: self.description.clone(),
            era: self.era_name.clone(),
            conditions: self.conditions.clone(),
            weather: self
                .era
                .weather
                .iter()
                .map(|w| WeatherInfo { key: w.key.clone(), name: w.name.clone(), tags: w.tags.clone() })
                .collect(),
            ground: self.era.ground.iter().map(|g| GroundInfo { key: g.key.clone(), name: g.name.clone() }).collect(),
            tick_secs: TICK_SECS.to_f64(),
            max_ticks: self.max_ticks,
            army_breaks_below: self.era.rules.outcome.army_breaks_below.to_f64(),
            map: MapInfo {
                width: m.width.to_f64(),
                height: m.height.to_f64(),
                cell: m.cell.to_f64(),
                cols: m.cols,
                rows: m.rows,
                terrain: m.terrain.iter().map(|k| k.0).collect(),
                terrain_kinds: self.era.terrain.iter().map(|t| t.key.clone()).collect(),
                terrain_names: self.era.terrain.iter().map(|t| t.name.clone()).collect(),
                heights: m.heights.iter().map(|h| h.to_f32()).collect(),
            },
            links: self
                .era
                .links
                .iter()
                .map(|l| LinkInfo { key: l.key.clone(), name: l.name.clone(), instant: l.instant })
                .collect(),
            formations: self
                .era
                .formations
                .iter()
                .map(|f| FormationInfo {
                    key: f.key.clone(),
                    name: f.name.clone(),
                    frontage: f.frontage.to_f64(),
                    depth: f.depth.to_f64(),
                })
                .collect(),
            sides: self
                .sides
                .iter()
                .map(|s| SideInfo {
                    id: s.id,
                    name: s.name.clone(),
                    color: s.color.clone(),
                    deploy_zone: s.deploy_zone,
                })
                .collect(),
            types: self
                .era
                .unit_types
                .iter()
                .map(|t| TypeInfo {
                    key: t.key.clone(),
                    name: t.name.clone(),
                    tags: t.tags.clone(),
                    men: t.men,
                    frontage: t.frontage.to_f64(),
                    depth: t.depth.to_f64(),
                    range: t.weapon.map_or(0.0, |w| self.era.weapon(w).max_range().to_f64()),
                })
                .collect(),
            units: self
                .units
                .iter()
                .filter(|u| u.side == viewer)
                .map(|u| {
                    let t = self.era.unit_type(u.kind);
                    UnitInfo {
                        id: u.id,
                        side: u.side,
                        name: u.name.clone(),
                        type_key: t.key.clone(),
                        type_name: t.name.clone(),
                        tags: t.tags.clone(),
                        start_men: u.start_men,
                        frontage: t.frontage.to_f64(),
                        depth: t.depth.to_f64(),
                        formations: t.formation_ids.clone(),
                        range: t.weapon.map_or(0.0, |w| self.era.weapon(w).max_range().to_f64()),
                        weapon: t.weapon.map(|w| self.era.weapon(w).name.clone()),
                        ammo: t.weapon.and_then(|w| self.era.weapon(w).ammo).map(|a| a.to_f64()),
                        engage_range: t.engage_range.to_f64(),
                        armor: t.armor.to_f64(),
                    }
                })
                .collect(),
            leaders: self
                .leaders
                .iter()
                .filter(|l| l.side == viewer)
                .map(|l| LeaderInfo { id: l.id, name: l.name.clone(), superior: l.superior })
                .collect(),
            signals: self
                .era
                .signals
                .iter()
                .enumerate()
                .map(|(i, s)| SignalInfo {
                    id: SignalId(i as u8),
                    key: s.key.clone(),
                    name: s.name.clone(),
                    link: s.link.0,
                })
                .collect(),
            briefing: self
                .side(viewer)
                .briefing
                .iter()
                .map(|b| BriefingInfo {
                    contact: b.contact,
                    by: b.by.clone(),
                    age: b.age,
                    kind: b.kind.0,
                    x: b.pos.x.to_f64(),
                    y: b.pos.y.to_f64(),
                    error: b.error.to_f64(),
                    men: b.men.map(|(low, high)| [low, high]),
                    blocks: [b.blocks.0, b.blocks.1],
                })
                .collect(),
        }
    }

    /// The weather now, as anyone on the field sees it.
    pub fn weather_now(&self) -> WeatherNow {
        WeatherNow { weather: self.weather, ground: self.ground.iter().map(|g| g.to_f64()).collect() }
    }
}
