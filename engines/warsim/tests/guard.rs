//! The guard order: a block stands at a post, goes out to meet enemies that come
//! within its radius, and returns. On a drill field laid over The Ridge's era.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{Command, CommandError, MoraleState, Order, SideId, UnitId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);
const EAST: Vec2 = Vec2::new(Fx::ONE, Fx::ZERO);
const SOUTH: Vec2 = Vec2::new(Fx::ZERO, Fx::ONE);
/// cos 1°: facing the way it was told.
const FACED: Fx = Fx::from_raw(4_294_313_152);

/// A flat, empty field: Blue's picket guards the middle; a Red raider stands far
/// off. Line infantry close to hand-to-hand rather than halting to fire.
const FIELD: &str = r##"(
    blocks: { "line_infantry": (engage_range: 0) },
    scenarios: {
        "picket_field": (
            name: "Picket field",
            era: "Napoleonic Wars",
            max_minutes: 60,
            map: (width: 2000, height: 2000, cell: 50),
            sides: [
                (
                    name: "Blue", color: "#2f5fb3", general: (x: 1000, y: 1900),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 2000, y: 2000)),
                    units: [
                        (name: "Picket", type: "line_infantry", pos: (x: 1000, y: 1000), facing: (x: 0, y: -1)),
                    ],
                ),
                (
                    name: "Red", color: "#b33a2f", general: (x: 1000, y: 100),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 2000, y: 400)),
                    units: [
                        (name: "Raider", type: "line_infantry", pos: (x: 1800, y: 200), facing: (x: 0, y: 1)),
                    ],
                ),
            ],
        ),
    },
)"##;

const POST: Vec2 = Vec2::new(Fx::from_int(1000), Fx::from_int(1000));

fn field() -> (World, UnitId, UnitId) {
    let w = common::load(
        "picket",
        "picket_field",
        &[("picket/pack.ron", &common::ridge_pack("picket")), ("picket/picket.ron", FIELD)],
        1,
    );
    let (picket, raider) = (unit_named(&w, "Picket"), unit_named(&w, "Raider"));
    (w, picket, raider)
}

/// Picket guards the post 200 m round, facing east; then the battle starts.
fn guarding(w: &mut World, picket: UnitId) {
    let order = Order::Guard { at: POST, radius: Fx::from_int(200), facing: Some(EAST) };
    w.apply(BLUE, &Command::Order { unit: picket, order }).unwrap();
    w.update_spotting();
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
}

fn place(w: &mut World, unit: UnitId, x: i64, y: i64) {
    w.units[unit.index()].pos = Vec2::from_int(x, y);
    w.units[unit.index()].facing = SOUTH;
}

fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.step();
    }
}

#[test]
fn a_guard_holds_its_post_facing_its_way() {
    let (mut w, picket, _) = field();
    guarding(&mut w, picket);
    run(&mut w, 120);
    let u = w.unit(picket);
    assert!(u.facing.dot(EAST) >= FACED, "faces {:?}", u.facing);
    assert!(u.pos.distance(POST) < Fx::ONE, "at {:?}", u.pos);
    assert!(matches!(u.order, Order::Guard { .. }), "still guarding, not {:?}", u.order);
}

#[test]
fn a_guard_meets_an_enemy_inside_its_radius_and_lets_one_outside_be() {
    let (mut w, picket, raider) = field();
    guarding(&mut w, picket);
    // Four hundred metres north of the post: outside the radius.
    place(&mut w, raider, 1000, 600);
    run(&mut w, 300);
    assert!(w.unit(picket).pos.distance(POST) < Fx::ONE, "it went out to {:?}", w.unit(picket).pos);

    // A hundred and fifty: inside. The picket closes to hand-to-hand.
    place(&mut w, raider, 1000, 850);
    let mut tick = 0;
    while w.unit(picket).melee_with != Some(raider) {
        assert!(tick < 600, "never met it; at {:?}", w.unit(picket).pos);
        w.step();
        tick += 1;
    }
    assert!(matches!(w.unit(picket).order, Order::Guard { .. }));
}

#[test]
fn a_guard_returns_to_its_post_and_its_facing() {
    let (mut w, picket, raider) = field();
    guarding(&mut w, picket);
    place(&mut w, raider, 1000, 820);
    run(&mut w, 40);
    assert!(w.unit(picket).pos.distance(POST) > Fx::from_int(20), "it never went out");

    // The raider is gone off the far side of the field: the picket comes back.
    place(&mut w, raider, 1800, 200);
    run(&mut w, 300);
    let u = w.unit(picket);
    assert!(u.pos.distance(POST) <= Fx::from_int(5), "at {:?}", u.pos);
    assert!(u.facing.dot(EAST) >= FACED, "faces {:?}", u.facing);
    assert!(matches!(u.order, Order::Guard { .. }));
}

#[test]
fn a_guard_lets_routing_enemies_go() {
    let (mut w, picket, raider) = field();
    guarding(&mut w, picket);
    place(&mut w, raider, 1000, 850);
    w.units[raider.index()].state = MoraleState::Routing;
    w.units[raider.index()].morale = Fx::ZERO;
    run(&mut w, 60);
    assert_eq!(w.unit(raider).state, MoraleState::Routing);
    assert!(w.unit(picket).pos.distance(POST) < Fx::ONE, "it chased to {:?}", w.unit(picket).pos);
}

#[test]
fn a_guard_post_must_be_on_the_map_and_its_radius_not_negative() {
    let (mut w, picket, _) = field();
    let guard = |at: Vec2, radius: i64| Command::Order {
        unit: picket,
        order: Order::Guard { at, radius: Fx::from_int(radius), facing: None },
    };
    assert_eq!(w.apply(BLUE, &guard(Vec2::from_int(2500, 100), 100)), Err(CommandError::OffMap));
    assert_eq!(w.apply(BLUE, &guard(POST, -1)), Err(CommandError::OffMap));
    assert!(w.apply(BLUE, &guard(POST, 0)).is_ok());
}
