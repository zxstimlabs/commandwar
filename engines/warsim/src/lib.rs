//! # WarSim: the battle
//!
//! One of the game's three engines, with WarComputer (the rules) and WarBrain (the
//! commanders). It holds the whole true state of one battle and advances it one
//! tick at a time: the map (ground cover, elevation, line of sight),
//! the armies and their chains of command, orders, directives and reports carried
//! over links, movement, spotting and the tick loop. It
//! asks WarComputer (`warcomputer`) for every rule, and exposes a `Perception` per
//! side for WarBrain (`warbrain`) to read. It never depends on WarBrain.
//!
//! The contract with any host (web, desktop engine, CLI):
//! - Load: `World::load(section, scenario, seed)`, from merged War Pack content,
//!   or `World::load_with_hooks` when the packs carry hooks (see [`hooks`]).
//! - Input: `World::apply(side, &Command)` from a general, at any time;
//!   `World::apply_as(post, &Command)` from one of his commanders.
//! - Advance: `World::step()` runs one tick (`TICK_SECS` of battle time) and returns
//!   `Event`s.
//! - Output: read `World` fields for drawing, `World::info()` once for static data,
//!   `World::visible_cells(side)` for fog of war.
//!
//! No I/O, no clocks, no floating point in anything that affects the outcome.

mod command;
pub mod data;
mod directive;
mod drill;
mod event;
mod footprint;
pub mod hooks;
mod info;
pub mod map;
mod perception;
pub mod picture;
mod reports;
mod step;
mod world;

pub use command::{Command, CommandError};
pub use data::{
    Era, EraDef, Formation, FormationId, GroundCover, Jammer, Link, LinkId, LoadError, Problem, Rect, ReportDef,
    Scenario, Signal, SignalId, Terrain, TerrainId, UnitType, UnitTypeId, Weather, WeatherChangeDef, WeatherId,
    WeatherPlanDef,
};
pub use directive::{Directive, Limit, Task, Trigger};
pub use drill::{Cue, Drill, DrillStatus};
pub use event::{EndReason, Event};
pub use footprint::Footprint;
pub use hooks::{Hook, HookState};
pub use info::{
    BattleInfo, BriefingInfo, FormationInfo, GroundInfo, LeaderInfo, LinkInfo, MapInfo, SideInfo, SignalInfo, TypeInfo,
    UnitInfo, WeatherInfo, WeatherNow,
};
pub use map::Map;
pub use perception::{KnownLeader, OwnUnit, Perception, SeenEnemy};
pub use picture::{Briefing, Contact, ContactId, LeaderEntry, Observation, OwnEntry, Picture, Report, Source};
pub use warcomputer::{Losses, MoraleState};
pub use world::{
    Courier, Gone, Leader, LeaderId, Message, Order, Phase, Post, Side, SideId, TICK_SECS, Unit, UnitId, World,
};

// Make sure the exported TypeScript types include everything the front-end sends
// and receives.
#[cfg(all(test, feature = "ts"))]
mod ts_export {
    use ts_rs::TS;

    #[test]
    fn export_typescript() {
        let cfg = ts_rs::Config::from_env();
        super::Command::export_all(&cfg).unwrap();
        super::Event::export_all(&cfg).unwrap();
        super::BattleInfo::export_all(&cfg).unwrap();
        super::Phase::export_all(&cfg).unwrap();
        super::WeatherNow::export_all(&cfg).unwrap();
    }
}
