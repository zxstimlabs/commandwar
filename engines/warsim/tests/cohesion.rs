//! Disorder and fatigue, from a test pack that turns them on over The Ridge.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{Command, Order, SideId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

const TIRED: &str = r##"(
    rules: (
        cohesion: (
            marching_disorder: 0.3,
            forming_disorder: 0.6,
            reorder_per_min: 0.3,
            disorder_fire: 0.5,
            march_fatigue_per_min: 0.02,
            rest_per_min: 0.02,
            fatigue_speed: 0.5,
        ),
    ),
    formations: {
        "line":   (name: "Line"),
        "column": (name: "Column", frontage: 0.25, depth: 4, speed: 1.5, disorder: 0.4, form_secs: 20),
    },
    blocks: {
        "line_infantry": (formations: ["line", "column"]),
    },
    scenarios: {
        // A field just big enough for two worn-out battalions.
        "dawn": (
            name: "Dawn", era: "Napoleonic Wars",
            map: (width: 1000, height: 1000, cell: 50),
            sides: [
                (name: "Blue", color: "#3a64c8", general: (x: 500, y: 900),
                 deploy_zone: (min: (x: 0, y: 700), max: (x: 1000, y: 1000)),
                 units: [(name: "Night Marchers", type: "line_infantry", pos: (x: 500, y: 800),
                          facing: (x: 0, y: -1), fatigue: 0.8)]),
                (name: "Red", color: "#c83a3a", general: (x: 500, y: 100),
                 deploy_zone: (min: (x: 0, y: 0), max: (x: 1000, y: 300)),
                 units: [(name: "Fresh", type: "line_infantry", pos: (x: 500, y: 200), facing: (x: 0, y: 1))]),
            ],
        ),
    },
)"##;

fn load(scenario: &str) -> World {
    let pack = common::ridge_pack("tired");
    common::load("tired", scenario, &[("tired/pack.ron", &pack), ("tired/tired.ron", TIRED)], 1)
}

fn world() -> World {
    load("the_ridge")
}

fn begin(w: &mut World) {
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
}

#[test]
fn marching_disorders_and_tires_and_rest_restores() {
    let mut w = world();
    let line = unit_named(&w, "2nd Line");
    begin(&mut w);
    let to = w.unit(line).pos + Vec2::from_int(0, 400);
    w.apply(BLUE, &Command::Order { unit: line, order: Order::Move { to } }).unwrap();
    let mut worst = Fx::ZERO;
    for _ in 0..240 {
        w.step();
        worst = worst.max(w.unit(line).cohesion.disorder);
    }
    assert_eq!(worst, Fx::from_f64(0.3), "marching troops are in disorder");
    let tired = w.unit(line).cohesion.fatigue;
    assert!(tired > Fx::ZERO, "marching tires");

    // Halt: order returns, and fatigue falls.
    w.apply(BLUE, &Command::Order { unit: line, order: Order::Hold }).unwrap();
    for _ in 0..240 {
        w.step();
    }
    let c = w.unit(line).cohesion;
    assert_eq!(c.disorder, Fx::ZERO);
    assert!(c.fatigue < tired);
}

#[test]
fn a_column_is_never_in_battle_order() {
    let mut w = world();
    let line = unit_named(&w, "3rd Line");
    let column = w.era.formation_id("column").unwrap();
    w.apply(BLUE, &Command::Form { unit: line, formation: column }).unwrap();
    begin(&mut w);
    for _ in 0..600 {
        w.step();
    }
    assert_eq!(w.unit(line).cohesion.disorder, Fx::from_f64(0.4));
}

#[test]
fn scenarios_can_start_troops_tired() {
    let w = load("dawn");
    assert_eq!(w.unit(unit_named(&w, "Night Marchers")).cohesion.fatigue, Fx::from_f64(0.8));
    assert_eq!(w.unit(unit_named(&w, "Fresh")).cohesion.fatigue, Fx::ZERO);
}
