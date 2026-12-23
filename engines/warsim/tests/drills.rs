//! Drills: a block armed beforehand takes up a formation by itself when it sees
//! its cue, once, and its general hears of it only from its report. On a long
//! field laid over The Ridge's era, Blue's general far out of sight behind.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{Command, CommandError, Cue, Drill, DrillStatus, Event, FormationId, Order, SideId, UnitId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

/// Blue's line faces north at y 2500, its general 3400 m behind. Red's horse
/// and foot start far off.
const FIELD: &str = r##"(
    scenarios: {
        "drill_field": (
            name: "Drill field",
            era: "Napoleonic Wars",
            map: (width: 2000, height: 6000, cell: 50),
            sides: [
                (
                    name: "Blue", color: "#2f5fb3", general: (x: 1000, y: 5900),
                    deploy_zone: (min: (x: 0, y: 2400), max: (x: 2000, y: 6000)),
                    units: [
                        (name: "Line", type: "line_infantry", pos: (x: 1000, y: 2500), facing: (x: 0, y: -1)),
                    ],
                ),
                (
                    name: "Red", color: "#b33a2f", general: (x: 1000, y: 100),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 2000, y: 1000)),
                    units: [
                        (name: "Horse", type: "hussars", pos: (x: 1000, y: 200), facing: (x: 0, y: 1)),
                        (name: "Foot", type: "line_infantry", pos: (x: 300, y: 200), facing: (x: 0, y: 1)),
                    ],
                ),
            ],
        ),
    },
)"##;

/// Where the line rallies once it has formed square.
const STANDARD: Vec2 = Vec2::new(Fx::from_int(1000), Fx::from_int(2700));

fn field() -> World {
    common::load(
        "drills",
        "drill_field",
        &[("drills/pack.ron", &common::ridge_pack("drills")), ("drills/drills.ron", FIELD)],
        1,
    )
}

fn square(w: &World) -> FormationId {
    w.era.formation_id("square").unwrap()
}

/// Form square on seeing horse, then rally on the standard.
fn against_horse(w: &World) -> Drill {
    Drill {
        when: Cue { sees: vec!["mounted".into()], ..Cue::default() },
        form: square(w),
        then: Some(Order::Move { to: STANDARD, facing: None }),
    }
}

fn arm_with(w: &mut World, drill: fn(&World) -> Drill) -> Result<Vec<Event>, CommandError> {
    let drill = drill(w);
    arm(w, Some(drill))
}

fn arm(w: &mut World, drill: Option<Drill>) -> Result<Vec<Event>, CommandError> {
    let unit = unit_named(w, "Line");
    w.apply(BLUE, &Command::Drill { unit, drill })
}

/// Test harness: puts a block somewhere at once, and lets everyone look again.
fn teleport(w: &mut World, name: &str, x: i64, y: i64) -> UnitId {
    let unit = unit_named(w, name);
    w.units[unit.index()].pos = Vec2::from_int(x, y);
    w.update_spotting();
    unit
}

fn start(w: &mut World) {
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
}

/// Steps `n` ticks, gathering the events.
fn run(w: &mut World, n: u32) -> Vec<Event> {
    (0..n).flat_map(|_| w.step()).collect()
}

fn known(w: &World) -> DrillStatus {
    w.picture(BLUE).own[&unit_named(w, "Line")].drill
}

#[test]
fn a_drill_fires_once_on_its_cue() {
    let mut w = field();
    let drill = against_horse(&w);
    arm(&mut w, Some(drill.clone())).unwrap();
    let line = unit_named(&w, "Line");
    assert_eq!(w.unit(line).drill, Some(drill), "armed at once before the battle");
    assert_eq!(known(&w), DrillStatus::Armed, "and the general knows it");
    start(&mut w);

    teleport(&mut w, "Foot", 1000, 1900);
    run(&mut w, 10);
    assert!(w.unit(line).drill.is_some(), "foot is not its cue");

    teleport(&mut w, "Horse", 1300, 2100);
    run(&mut w, 3);
    let u = w.unit(line);
    assert_eq!((u.drill.is_none(), u.drill_fired), (true, true), "horse in sight: it fired");
    assert_eq!(u.formation, Some(square(&w)));
    assert_eq!(u.order, Order::Move { to: STANDARD, facing: None }, "then it rallies on the standard");

    teleport(&mut w, "Horse", 1000, 200);
    teleport(&mut w, "Horse", 1300, 2100);
    run(&mut w, 3);
    assert!(w.unit(line).drill_fired && w.unit(line).drill.is_none(), "once only");
}

#[test]
fn a_drill_outlasts_new_orders_until_it_fires() {
    let mut w = field();
    arm_with(&mut w, against_horse).unwrap();
    start(&mut w);
    let line = unit_named(&w, "Line");
    let elsewhere = Order::Move { to: Vec2::from_int(600, 2600), facing: None };
    w.apply(BLUE, &Command::Order { unit: line, order: elsewhere }).unwrap();
    while w.unit(line).order != elsewhere {
        assert!(w.tick < 2000, "the order never arrived");
        w.step();
    }
    assert!(w.unit(line).drill.is_some(), "the new order leaves it armed");

    teleport(&mut w, "Horse", 1000, 2100);
    run(&mut w, 3);
    assert!(w.unit(line).drill_fired);
    let back = Order::Move { to: Vec2::from_int(1000, 3000), facing: None };
    w.apply(BLUE, &Command::Order { unit: line, order: back }).unwrap();
    while w.unit(line).order != back {
        assert!(w.tick < 4000, "the order never arrived");
        w.step();
    }
    assert!(w.unit(line).drill_fired && w.unit(line).drill.is_none(), "the next order replaces what it started");
}

#[test]
fn its_general_hears_of_it_only_by_report() {
    let mut w = field();
    arm_with(&mut w, against_horse).unwrap();
    start(&mut w);
    teleport(&mut w, "Horse", 1000, 2100);
    let line = unit_named(&w, "Line");
    let mut heard = None;
    let mut fired_at = None;
    for _ in 0..2000 {
        let events = w.step();
        if fired_at.is_none() && w.unit(line).drill_fired {
            fired_at = Some(w.tick);
        }
        if let Some(e) = events.iter().find(|e| matches!(e, Event::DrillReported { .. })) {
            heard = Some((w.tick, e.clone()));
            break;
        }
        if fired_at.is_some() {
            assert_eq!(known(&w), DrillStatus::Armed, "fired, but he doesn't know yet");
        }
    }
    let (fired_at, (heard_at, event)) = (fired_at.unwrap(), heard.expect("the report came in"));
    assert_eq!(event, Event::DrillReported { side: BLUE, unit: line, fired: true });
    assert!(heard_at > fired_at + 60, "the messenger rode 3 km: fired at {fired_at}, heard at {heard_at}");
    assert_eq!(known(&w), DrillStatus::Fired);
}

#[test]
fn a_cleared_drill_is_reported_cleared() {
    let mut w = field();
    arm_with(&mut w, against_horse).unwrap();
    start(&mut w);
    arm(&mut w, None).unwrap();
    let events = run(&mut w, 2000);
    let line = unit_named(&w, "Line");
    assert!(w.unit(line).drill.is_none() && !w.unit(line).drill_fired);
    assert!(events.contains(&Event::DrillReported { side: BLUE, unit: line, fired: false }));
    assert_eq!(known(&w), DrillStatus::None);
}

#[test]
fn a_line_to_cross_and_a_distance() {
    let mut w = field();
    let line = unit_named(&w, "Line");
    let marked = Drill {
        when: Cue { across: Some((Vec2::from_int(500, 2200), Vec2::from_int(1500, 2200))), ..Cue::default() },
        form: square(&w),
        then: None,
    };
    arm(&mut w, Some(marked)).unwrap();
    start(&mut w);
    teleport(&mut w, "Foot", 1000, 2000);
    run(&mut w, 6);
    assert!(w.unit(line).drill.is_some(), "in sight, but not over the line");
    teleport(&mut w, "Foot", 1800, 2300);
    run(&mut w, 6);
    assert!(w.unit(line).drill.is_some(), "over the line, but past its end");
    teleport(&mut w, "Foot", 1000, 2300);
    run(&mut w, 3);
    assert!(w.unit(line).drill_fired, "over the marked line");
    assert_eq!(w.unit(line).order, Order::Hold, "with nothing to do after, it holds");

    let mut w = field();
    let close = Drill { when: Cue { within: Some(Fx::from_int(300)), ..Cue::default() }, form: square(&w), then: None };
    arm(&mut w, Some(close)).unwrap();
    start(&mut w);
    teleport(&mut w, "Foot", 1000, 2000);
    run(&mut w, 6);
    assert!(w.unit(line).drill.is_some(), "500 m off");
    teleport(&mut w, "Foot", 1000, 2250);
    run(&mut w, 3);
    assert!(w.unit(line).drill_fired, "within 300 m");
}

#[test]
fn drills_are_checked() {
    let mut w = field();
    let good = against_horse(&w);
    let line = unit_named(&w, "Line");
    let horse = unit_named(&w, "Horse");
    let unknown = Drill { form: FormationId(99), ..good.clone() };
    assert_eq!(arm(&mut w, Some(unknown)), Err(CommandError::UnknownFormation));
    let target = w.picture(BLUE).contacts.first().map(|c| c.id).unwrap_or(warsim::ContactId(0));
    let charge = Drill { then: Some(Order::Attack { target }), ..good.clone() };
    assert_eq!(arm(&mut w, Some(charge)), Err(CommandError::BadTarget), "a drill can't know whom it will meet");
    let off = Cue { across: Some((Vec2::from_int(0, 0), Vec2::from_int(9000, 0))), ..Cue::default() };
    assert_eq!(arm(&mut w, Some(Drill { when: off, ..good.clone() })), Err(CommandError::OffMap));
    let behind = Cue { within: Some(Fx::from_int(-1)), ..Cue::default() };
    assert_eq!(arm(&mut w, Some(Drill { when: behind, ..good.clone() })), Err(CommandError::OffMap));
    assert_eq!(w.apply(RED, &Command::Drill { unit: line, drill: Some(good) }), Err(CommandError::NotYourUnit));
    assert!(w.unit(horse).drill.is_none() && w.unit(line).drill.is_none());
}

#[test]
fn the_same_battle_with_drills_comes_out_the_same() {
    let play = || {
        let mut w = field();
        arm_with(&mut w, against_horse).unwrap();
        start(&mut w);
        teleport(&mut w, "Horse", 1000, 2100);
        run(&mut w, 300);
        w.checksum()
    };
    assert_eq!(play(), play());
    let mut w = field();
    start(&mut w);
    let plain = w.checksum();
    let mut armed = field();
    arm_with(&mut armed, against_horse).unwrap();
    start(&mut armed);
    assert_ne!(armed.checksum(), plain, "an armed drill is part of the battle's state");
}
