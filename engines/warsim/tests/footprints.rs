//! Blocks as footprints: their formation's frontage and depth, turned to their
//! facing. Spacing, contact and the side a blow lands on are measured between
//! them. On a drill field laid over The Ridge's era.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warcomputer::Aspect;
use warsim::{Command, Order, SideId, UnitId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);
const NORTH: Vec2 = Vec2::new(Fx::ZERO, Fx::from_int(-1));
const SOUTH: Vec2 = Vec2::new(Fx::ZERO, Fx::ONE);

/// A flat, empty field. Its line infantry close to hand-to-hand rather than
/// halting to fire, so that lines meet.
const FIELD: &str = r##"(
    rules: (movement: (keep_ranks: true)),
    blocks: { "line_infantry": (engage_range: 0) },
    scenarios: {
        "drill_field": (
            name: "Drill field",
            era: "Napoleonic Wars",
            max_minutes: 60,
            map: (width: 2000, height: 2000, cell: 50),
            sides: [
                (
                    name: "Blue", color: "#2f5fb3", general: (x: 1000, y: 1900),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 2000, y: 2000)),
                    units: [
                        (name: "First", type: "line_infantry", pos: (x: 1000, y: 1300), facing: (x: 0, y: -1)),
                        (name: "Second", type: "line_infantry", pos: (x: 1000, y: 1500), facing: (x: 0, y: -1)),
                    ],
                ),
                (
                    name: "Red", color: "#b33a2f", general: (x: 1000, y: 100),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 2000, y: 2000)),
                    units: [
                        (name: "Foe", type: "line_infantry", pos: (x: 1800, y: 200), facing: (x: 0, y: 1)),
                    ],
                ),
            ],
        ),
    },
)"##;

fn field() -> World {
    common::load(
        "field",
        "drill_field",
        &[("field/pack.ron", &common::ridge_pack("field")), ("field/field.ron", FIELD)],
        1,
    )
}

fn place(w: &mut World, unit: UnitId, x: i64, y: i64, facing: Vec2) {
    let u = &mut w.units[unit.index()];
    u.pos = Vec2::from_int(x, y);
    u.facing = facing;
}

fn start(w: &mut World) {
    w.update_spotting();
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
}

fn gap(w: &World, a: UnitId, b: UnitId) -> Fx {
    w.footprint(a).gap(&w.footprint(b))
}

#[test]
fn lines_meet_front_to_front_and_hold_their_facing() {
    let mut w = field();
    let (first, second, foe) = (unit_named(&w, "First"), unit_named(&w, "Second"), unit_named(&w, "Foe"));
    // Face to face, their fronts 100 m apart; Second out of the way.
    place(&mut w, foe, 1000, 1180, SOUTH);
    place(&mut w, second, 300, 1800, NORTH);
    w.update_spotting();
    for (side, unit, enemy) in [(BLUE, first, foe), (RED, foe, first)] {
        let target = w.picture(side).contact_of(enemy).expect("in sight");
        w.apply(side, &Command::Order { unit, order: Order::Attack { target } }).unwrap();
    }
    start(&mut w);
    let mut least = Fx::MAX;
    while w.unit(first).melee_with.is_none() && w.tick < 300 {
        w.step();
        least = least.min(gap(&w, first, foe));
    }
    assert_eq!(w.unit(first).melee_with, Some(foe), "no contact by tick {}", w.tick);
    let melee_gap = w.era.rules.combat.melee_gap;
    assert!(gap(&w, first, foe) <= melee_gap, "fighting {} apart", gap(&w, first, foe));
    assert!(least > Fx::from_int(-2), "they ran {} m into each other", -least);
    // Locked hand to hand, neither wheels about.
    let facing = (w.unit(first).facing, w.unit(foe).facing);
    for _ in 0..30 {
        w.step();
        if w.unit(first).melee_with != Some(foe) || w.unit(foe).melee_with != Some(first) {
            break;
        }
        assert_eq!((w.unit(first).facing, w.unit(foe).facing), facing, "wheeled at tick {}", w.tick);
        assert!(gap(&w, first, foe) <= melee_gap);
    }
}

#[test]
fn a_block_steps_round_a_friend_in_its_way() {
    let mut w = field();
    let (first, second) = (unit_named(&w, "First"), unit_named(&w, "Second"));
    // First stands square across Second's road north.
    let goal = Vec2::from_int(1000, 1100);
    w.apply(BLUE, &Command::Order { unit: second, order: Order::move_to(goal) }).unwrap();
    start(&mut w);
    let mut least = Fx::MAX;
    while w.unit(second).order != Order::Hold && w.tick < 1500 {
        w.step();
        least = least.min(gap(&w, first, second));
    }
    assert!(w.unit(second).pos.distance(goal) <= Fx::from_int(5), "stuck at {:?}", w.unit(second).pos);
    // Wheeling round First's corners it may brush it, by no more than a pace or two.
    assert!(least >= Fx::from_int(-2), "it pushed {} m into First", -least);
    let shoved = w.unit(first).pos.distance(Vec2::from_int(1000, 1300));
    assert!(shoved <= Fx::ONE, "First was shoved {shoved} m");
}

#[test]
fn overlapping_blocks_ease_apart() {
    let mut w = field();
    let (first, second) = (unit_named(&w, "First"), unit_named(&w, "Second"));
    // Second half across First, as a rout or a change of formation might leave it.
    place(&mut w, second, 1100, 1305, NORTH);
    start(&mut w);
    assert!(gap(&w, first, second) < Fx::from_int(-10));
    for _ in 0..30 {
        w.step();
    }
    let g = gap(&w, first, second);
    assert!(g >= Fx::from_int(-1) - Fx::ratio(1, 100), "still {} m into each other", -g);
}

#[test]
fn everything_in_front_of_a_wide_line_strikes_its_front() {
    let w = field();
    let first = unit_named(&w, "First"); // at (1000, 1300), facing north, 160 m wide
    let from = |x, y| w.struck_on(first, Vec2::from_int(x, y));
    // Off its centre by more than 60°, but square in front of its right half.
    assert_eq!(from(1075, 1260), Aspect::Front);
    assert_eq!(from(1120, 1300), Aspect::Flank);
    assert_eq!(from(1000, 1400), Aspect::Rear);
    // Beyond its end the angle counts from the end: 45° off it is still in front.
    assert_eq!(from(1180, 1190), Aspect::Front);
    assert_eq!(from(1180, 1280), Aspect::Flank);
}

#[test]
fn offset_fronts_close_without_turning_inwards() {
    let mut w = field();
    let (first, second, foe) = (unit_named(&w, "First"), unit_named(&w, "Second"), unit_named(&w, "Foe"));
    place(&mut w, second, 300, 1800, NORTH);
    place(&mut w, foe, 1080, 1180, SOUTH);
    w.update_spotting();
    for (side, unit, enemy) in [(BLUE, first, foe), (RED, foe, first)] {
        let target = w.picture(side).contact_of(enemy).unwrap();
        w.apply(side, &Command::Order { unit, order: Order::Attack { target } }).unwrap();
    }
    start(&mut w);
    for _ in 0..300 {
        w.step();
        assert_eq!(w.unit(first).facing, NORTH);
        assert_eq!(w.unit(foe).facing, SOUTH);
        if w.unit(first).melee_with == Some(foe) {
            assert_eq!(w.struck_on(first, w.unit(foe).pos), Aspect::Front);
            return;
        }
    }
    panic!("offset ranks did not meet");
}

#[test]
fn a_block_dresses_sideways_without_exposing_its_flank() {
    let mut w = field();
    let unit = unit_named(&w, "First");
    let to = Vec2::from_int(1050, 1300);
    w.apply(BLUE, &Command::Order { unit, order: Order::Move { to, facing: Some(NORTH) } }).unwrap();
    start(&mut w);
    for _ in 0..100 {
        w.step();
        assert_eq!(w.unit(unit).facing, NORTH);
    }
    assert_eq!(w.unit(unit).order, Order::Hold);
    assert!(w.unit(unit).pos.distance(to) <= Fx::from_int(5));
}
