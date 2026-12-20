//! # WarSim: the battle
//!
//! One of the game's three engines, with WarComputer (the rules) and WarBrain (the
//! commanders). It holds the whole true state of one battle and advances it one
//! tick at a time: the map (ground cover, elevation, line of sight),
//! the armies, orders carried by couriers, movement, spotting and the tick loop. It
//! asks WarComputer (`warcomputer`) for every rule, and exposes a `Perception` per
//! side for WarBrain (`warbrain`) to read. It never depends on WarBrain.
//!
//! The contract with any host (web, desktop engine, CLI):
//! - Load: `World::load(section, scenario, seed)`, from merged War Pack content.
//! - Input: `World::apply(side, &Command)`, at any time.
//! - Advance: `World::step()` runs one tick (`TICK_SECS` of battle time) and returns
//!   `Event`s.
//! - Output: read `World` fields for drawing, `World::info()` once for static data,
//!   `World::visible_cells(side)` for fog of war.
//!
//! No I/O, no clocks, no floating point in anything that affects the outcome.

mod command;
pub mod data;
mod event;
mod info;
pub mod map;
mod perception;
pub mod picture;
mod reports;
mod step;
mod world;

pub use command::{Command, CommandError};
pub use data::{
    Era, Formation, FormationId, Jammer, Link, LinkId, LoadError, Rect, Scenario, Terrain, TerrainId, UnitType,
    UnitTypeId,
};
pub use event::{EndReason, Event};
pub use info::{BattleInfo, FormationInfo, LinkInfo, MapInfo, SideInfo, TypeInfo, UnitInfo};
pub use map::Map;
pub use perception::{OwnUnit, Perception, SeenEnemy};
pub use picture::{Contact, ContactId, Observation, OwnEntry, Picture, Report};
pub use warcomputer::{Losses, MoraleState};
pub use world::{Courier, Gone, Message, Order, Phase, Side, SideId, TICK_SECS, Unit, UnitId, World};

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
    }
}
