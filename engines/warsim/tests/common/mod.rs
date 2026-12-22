//! Loading battles for tests: the War Packs in `packs/`, plus any test packs.

// Each test file uses its own share of these helpers.
#![allow(dead_code)]

use warsim::{UnitId, World};

/// Scenario `scenario` as pack `pack` sees it, with `extra` files laid beside
/// `packs/` (`("drill/pack.ron", "...")`).
pub fn try_load(pack: &str, scenario: &str, extra: &[(&str, &str)], seed: u64) -> Result<World, String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let mut files = cw_pack::read_dir(&root).unwrap();
    for (path, text) in extra {
        files.insert((*path).into(), (*text).into());
    }
    let library = cw_pack::Library::new(&files).unwrap();
    let content = library.resolve(pack).unwrap();
    World::load_with_hooks(|s| content.section_ron(s), &content.hooks, scenario, seed).map_err(|e| e.to_string())
}

pub fn load(pack: &str, scenario: &str, extra: &[(&str, &str)], seed: u64) -> World {
    try_load(pack, scenario, extra, seed).expect("packs load")
}

pub fn unit_named(w: &World, name: &str) -> UnitId {
    w.units.iter().find(|u| u.name == name).unwrap().id
}

/// A test pack's manifest: `id` building on The Ridge, with one file, `<id>.ron`.
pub fn ridge_pack(id: &str) -> String {
    format!(
        r#"(id: "{id}", name: "{id}", version: "0.1.0", authors: ["tests"], license: "CC-BY-SA-4.0",
            depends: ["the_ridge"], files: ["{id}.ron"])"#
    )
}
