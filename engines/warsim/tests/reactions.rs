//! Reactions: rules a War Pack writes as data that react to routs, charges,
//! losses and changes of weather. On a field laid over The Ridge's era.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{Command, Event, MoraleState, Order, SideId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

/// Blue's Guard with a line 1 km off and another 4 km off; Red's hussars face
/// Red's own line. It rains a minute in.
const FIELD: &str = r##"(
    blocks: { "guard_infantry": (tags: ["foot", "guard"]) },
    reactions: {
        // "La Garde recule!"
        "the_guard_recoils": (on: Routs, subject: "guard", effects: [(to: Friends, within: 3000, morale: -0.25)]),
        // Blown horses after a charge, and a shaken line where it lands.
        "blown": (on: Charges, subject: "mounted", effects: [(to: Subject, fatigue: 0.5), (to: Target, disorder: 0.3)]),
        "a_block_breaks": (on: Lost, effects: [(to: Friends, tags: "foot", within: 1500, morale: -0.1)]),
        "soaked": (on: WeatherTurns, weather: "wet", effects: [(to: Blocks, fatigue: 0.1)]),
    },
    scenarios: {
        "reaction_field": (
            name: "Reaction field",
            era: "Napoleonic Wars",
            max_minutes: 60,
            map: (width: 8000, height: 4000, cell: 100),
            weather: (changes: [(after: 1, to: "rain")]),
            sides: [
                (
                    name: "Blue", color: "#2f5fb3", general: (x: 1000, y: 3900),
                    deploy_zone: (min: (x: 0, y: 2000), max: (x: 8000, y: 4000)),
                    units: [
                        (name: "Guard", type: "guard_infantry", pos: (x: 1000, y: 3000), facing: (x: 0, y: -1)),
                        (name: "Near", type: "line_infantry", pos: (x: 2000, y: 3000), facing: (x: 0, y: -1)),
                        (name: "Far", type: "line_infantry", pos: (x: 5000, y: 3000), facing: (x: 0, y: -1)),
                    ],
                ),
                (
                    name: "Red", color: "#b33a2f", general: (x: 7000, y: 100),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 8000, y: 2000)),
                    units: [
                        (name: "Hussars", type: "hussars", pos: (x: 7000, y: 900), facing: (x: 0, y: 1)),
                        (name: "Foe", type: "line_infantry", pos: (x: 7000, y: 1100), facing: (x: 0, y: -1)),
                    ],
                ),
            ],
        ),
    },
)"##;

fn try_field(text: &str) -> Result<World, String> {
    common::try_load(
        "reacting",
        "reaction_field",
        &[("reacting/pack.ron", &common::ridge_pack("reacting")), ("reacting/reacting.ron", text)],
        1,
    )
}

fn field() -> World {
    try_field(FIELD).expect("packs load")
}

fn start(w: &mut World) {
    w.update_spotting();
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
}

const NORTH: Vec2 = Vec2::new(Fx::ZERO, Fx::from_int(-1));

fn place(w: &mut World, unit: warsim::UnitId, x: i64, y: i64, facing: Vec2) {
    w.units[unit.index()].pos = Vec2::from_int(x, y);
    w.units[unit.index()].facing = facing;
}

fn morale(w: &World, name: &str) -> Fx {
    w.unit(unit_named(w, name)).morale
}

#[test]
fn the_guard_recoiling_shakes_its_friends_nearby() {
    let mut w = field();
    let guard = unit_named(&w, "Guard");
    start(&mut w);
    w.units[guard.index()].morale = Fx::ratio(1, 100);
    let before = [morale(&w, "Near"), morale(&w, "Far"), morale(&w, "Foe")];
    let events = w.step();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::MoraleChanged { unit, to: MoraleState::Routing, .. } if *unit == guard))
    );
    assert_eq!(morale(&w, "Near"), before[0] - Fx::ratio(1, 4), "1 km off: shaken");
    assert_eq!(morale(&w, "Far"), before[1], "4 km off: never heard");
    assert_eq!(morale(&w, "Foe"), before[2], "the enemy is no friend");
}

#[test]
fn a_charge_blows_the_horses_and_shakes_the_line_it_lands_on() {
    let mut w = field();
    let (hussars, far, foe) = (unit_named(&w, "Hussars"), unit_named(&w, "Far"), unit_named(&w, "Foe"));
    // Blue's far line stands 250 m in front of the hussars; Red's line steps aside.
    place(&mut w, far, 7000, 1150, NORTH);
    place(&mut w, foe, 6000, 500, NORTH);
    w.update_spotting();
    let target = w.picture(RED).contact_of(far).expect("in sight");
    w.apply(RED, &Command::Order { unit: hussars, order: Order::Attack { target } }).unwrap();
    start(&mut w);
    for _ in 0..600 {
        let (fatigue, disorder) = (w.unit(hussars).cohesion.fatigue, w.unit(far).cohesion.disorder);
        let events = w.step();
        if events.iter().any(|e| matches!(e, Event::Charge { unit, .. } if *unit == hussars)) {
            let blown = w.unit(hussars).cohesion.fatigue - fatigue;
            assert!(blown >= Fx::ratio(1, 2), "blown by {blown}");
            let shaken = w.unit(far).cohesion.disorder - disorder;
            assert!(shaken >= Fx::ratio(3, 10), "shaken by {shaken}");
            return;
        }
    }
    panic!("never charged");
}

#[test]
fn a_block_lost_disheartens_the_foot_nearby() {
    let mut w = field();
    let near = unit_named(&w, "Near");
    start(&mut w);
    // The Guard, 1 km from Near, is all but destroyed.
    let guard = unit_named(&w, "Guard");
    w.units[guard.index()].men = 1;
    let before = morale(&w, "Near");
    let events = w.step();
    assert!(events.iter().any(|e| matches!(e, Event::UnitLost { unit, .. } if *unit == guard)));
    assert!(w.unit(near).morale <= before - Fx::ratio(1, 10), "{} from {before}", w.unit(near).morale);
}

#[test]
fn rain_soaks_everyone_when_it_comes() {
    let mut w = field();
    start(&mut w);
    let fatigue = |w: &World| w.units.iter().map(|u| u.cohesion.fatigue).collect::<Vec<_>>();
    let before = fatigue(&w);
    for _ in 0..60 {
        w.step();
    }
    let after = fatigue(&w);
    assert!(
        before.iter().zip(&after).all(|(b, a)| (*a - *b - Fx::ratio(1, 10)).abs() < Fx::ratio(1, 1_000_000)),
        "{before:?} → {after:?}"
    );
}

#[test]
fn reactions_must_name_what_the_packs_define() {
    let wrong = |from: &str, to: &str| try_field(&FIELD.replace(from, to)).unwrap_err();
    assert!(
        wrong(r#"subject: "guard""#, r#"subject: "grenadier""#)
            .contains("no block type or formation has the tag grenadier")
    );
    assert!(wrong(r#"weather: "wet""#, r#"weather: "damp""#).contains("no weather is called or tagged damp"));
    assert!(wrong("(to: Blocks, fatigue: 0.1)", "(to: Friends, fatigue: 0.1)").contains("only go to Blocks"));
    assert!(
        wrong(r#"(to: Friends, within: 3000, morale: -0.25)"#, r#"(to: Friends, within: 3000, morale: -3)"#)
            .contains("-1..1")
    );
}
