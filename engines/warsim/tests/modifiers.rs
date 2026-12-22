//! Modifiers, from a test pack over The Ridge.

mod common;

use common::unit_named;
use cw_math::Fx;
use warcomputer::modifiers::Attack;
use warsim::{Command, SideId, World};

const SQUARES: &str = r#"(
    formations: {
        "line":   (name: "Line"),
        "square": (name: "Square", frontage: 0.4, depth: 2.5, speed: 0.2, all_round: true, tags: ["square"]),
    },
    blocks: {
        "line_infantry": (formations: ["line", "square"]),
    },
    modifiers: {
        "horse_against_square": (when: (attacker: "mounted", target_formation: "square", attack: Melee), power: 0.4),
        "guns_against_square": (when: (weapon: "cannon", target: "square"), lethality: 2.0),
        "horse_in_marsh": (when: (attacker: "mounted", attacker_terrain: "marsh"), speed: 0.5),
        "rain_on_every_pan": (when: (attack: Fire, conditions: "rain"), lethality: 0.5),
        // A later pack can neutralise one of the Napoleonic pack's by its key.
        "guns_against_dense": (lethality: 1.0),
    },
    scenarios: {
        "the_ridge": (conditions: ["rain"]),
    },
)"#;

fn load(text: &str) -> Result<World, String> {
    common::try_load(
        "squares",
        "the_ridge",
        &[("squares/pack.ron", &common::ridge_pack("squares")), ("squares/squares.ron", text)],
        1,
    )
}

#[test]
fn modifiers_match_their_conditions() {
    let mut w = load(SQUARES).unwrap();
    let line = unit_named(&w, "Line I");
    let hussars = unit_named(&w, "1st Hussars");
    let guns = unit_named(&w, "A Battery");
    let rifles = unit_named(&w, "Rifles");

    // In line: nothing special, but it rains on everyone's powder.
    assert_eq!(w.effects(Some(Attack::Melee), hussars, Some(line), false).power, Fx::ONE);
    assert_eq!(w.effects(Some(Attack::Fire), guns, Some(line), false).lethality, Fx::from_f64(0.5));
    assert_eq!(w.effects(Some(Attack::Fire), rifles, Some(line), false).lethality, Fx::from_f64(0.5));

    let square = w.era.formation_id("square").unwrap();
    w.apply(SideId(1), &Command::Form { unit: line, formation: square }).unwrap();
    assert_eq!(w.effects(Some(Attack::Melee), hussars, Some(line), false).power, Fx::from_f64(0.4));
    assert_eq!(w.effects(Some(Attack::Charge), hussars, Some(line), false).power, Fx::ONE, "only melee");
    assert_eq!(w.effects(Some(Attack::Fire), guns, Some(line), false).lethality, Fx::ONE, "2.0 × 0.5");
    assert_eq!(w.effects(Some(Attack::Fire), rifles, Some(line), false).lethality, Fx::from_f64(0.5));
    // Speed modifiers apply outside fighting: the hussars aren't in the marsh.
    assert_eq!(w.effects(None, hussars, None, false).speed, Fx::ONE);
}

#[test]
fn typos_in_modifiers_are_caught() {
    let bad_tag =
        SQUARES.replace(r#"attacker: "mounted", target_formation"#, r#"attacker: "mountd", target_formation"#);
    assert!(load(&bad_tag).unwrap_err().contains("no block type or formation has the tag mountd"));
    let bad_weapon = SQUARES.replace(r#"weapon: "cannon""#, r#"weapon: "canon""#);
    assert!(load(&bad_weapon).unwrap_err().contains("unknown weapon canon"));
    let bad_terrain = SQUARES.replace(r#"attacker_terrain: "marsh""#, r#"attacker_terrain: "swamp""#);
    assert!(load(&bad_terrain).unwrap_err().contains("unknown terrain swamp"));
}
