//! A pack with several mistakes hears of them all at once, each with the
//! section and key at fault.

mod common;

use warsim::{LoadError, Problem, World};

/// Scenario the_ridge as the test pack `faulty` sees it, with `content` as its
/// only file.
fn load_faulty(content: &str) -> Result<World, LoadError> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let mut files = cw_pack::read_dir(&root).unwrap();
    files.insert("faulty/pack.ron".into(), common::ridge_pack("faulty"));
    files.insert("faulty/faulty.ron".into(), content.into());
    let library = cw_pack::Library::new(&files).unwrap();
    let content = library.resolve("faulty").unwrap();
    World::load(|s| content.section_ron(s), "the_ridge", 1)
}

fn problem(section: &str, key: &str, message: &str) -> Problem {
    Problem { section: section.into(), key: Some(key.into()), message: message.into() }
}

#[test]
fn every_problem_in_the_era_is_reported() {
    let e = load_faulty(
        r#"(
            blocks: { "line_infantry": (weapon: "muskett", armor: 1.5) },
            weapons: { "musket": (lethality: []) },
        )"#,
    )
    .expect_err("the pack has mistakes");
    for p in [
        problem("weapons", "musket", "lethality needs at least one point"),
        problem("blocks", "line_infantry", "unknown weapon muskett"),
        problem("blocks", "line_infantry", "armor must be in 0..1"),
    ] {
        assert!(e.0.contains(&p), "missing {p} in:\n{e}");
    }
    assert!(e.to_string().contains("blocks.line_infantry: unknown weapon muskett"));
}

#[test]
fn every_problem_in_the_scenario_is_reported_against_it() {
    // A map too narrow for the army leaves many blocks off it.
    let e = load_faulty(r#"( scenarios: { "the_ridge": (map: (width: 1000)) } )"#).expect_err("blocks off the map");
    let off: Vec<&Problem> = e.0.iter().filter(|p| p.message.ends_with("off the map")).collect();
    assert!(off.len() > 1, "{e}");
    assert!(e.0.iter().all(|p| p.section == "scenarios" && p.key.as_deref() == Some("the_ridge")), "{e}");
    assert!(e.to_string().contains("scenarios.the_ridge: Blue Army / 1st Line: off the map"), "{e}");
}
