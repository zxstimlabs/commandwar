//! Weather: how far one sees, what builds up on the ground and what it slows,
//! and how the weather changes. On a field laid over The Ridge's era, with its
//! own fog, downpour and mud.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warcomputer::modifiers::Attack;
use warsim::{Command, Event, Order, SideId, UnitId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

/// Blue's line stands 300 m south of Red's; Blue's general 400 m behind it.
/// `{weather}` is the scenario's weather.
const FIELD: &str = r##"(
    ground: { "mud": (name: "Mud", fades_per_hour: 0.1, courier: 0.5) },
    weather: {
        "fair": (),
        "fog": (name: "Fog", sight_limit: 150, tags: ["murk"]),
        "downpour": (name: "Downpour", sight: 0.5, builds: { "mud": 2.0 }, fatigue: 2.0, tags: ["soaking"]),
    },
    terrain: { "open": (slows: { "mud": 0.5 }) },
    modifiers: {
        "wet_powder": (when: (attack: Fire, conditions: "soaking"), lethality: 0.5),
        "deep_mud": (when: (attack: Fire, ground: { "mud": 0.5 }), lethality: 0.8),
    },
    scenarios: {
        "weather_field": (
            name: "Weather field",
            era: "Napoleonic Wars",
            max_minutes: 120,
            map: (width: 2000, height: 2000, cell: 50),
            weather: {weather},
            sides: [
                (
                    name: "Blue", color: "#2f5fb3", general: (x: 1000, y: 1900),
                    deploy_zone: (min: (x: 0, y: 1000), max: (x: 2000, y: 2000)),
                    units: [
                        (name: "Line", type: "line_infantry", pos: (x: 1000, y: 1500), facing: (x: 0, y: -1)),
                    ],
                ),
                (
                    name: "Red", color: "#b33a2f", general: (x: 1000, y: 100),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 2000, y: 1000)),
                    units: [
                        (name: "Foe", type: "line_infantry", pos: (x: 1000, y: 1200), facing: (x: 0, y: 1)),
                    ],
                ),
            ],
        ),
    },
)"##;

fn try_field(weather: &str, seed: u64) -> Result<World, String> {
    let field = FIELD.replace("{weather}", weather);
    common::try_load(
        "weather",
        "weather_field",
        &[("weather/pack.ron", &common::ridge_pack("weather")), ("weather/weather.ron", &field)],
        seed,
    )
}

fn field(weather: &str) -> World {
    try_field(weather, 1).expect("packs load")
}

fn start(w: &mut World) {
    w.update_spotting();
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
}

fn run(w: &mut World, ticks: u32) -> Vec<Event> {
    (0..ticks).flat_map(|_| w.step()).collect()
}

fn units(w: &World) -> (UnitId, UnitId) {
    (unit_named(w, "Line"), unit_named(w, "Foe"))
}

#[test]
fn fog_hides_what_fair_weather_shows() {
    let mut w = field(r#"(start: "fog", changes: [(after: 1, to: "fair")])"#);
    let (_, foe) = units(&w);
    start(&mut w);
    assert!(!w.unit(foe).seen_by(BLUE), "300 m off in a fog that ends at 150");
    let events = run(&mut w, 63);
    assert!(events.iter().any(|e| matches!(e, Event::WeatherChanged { .. })), "everyone hears it turn");
    assert!(w.unit(foe).seen_by(BLUE), "the fog has lifted");
}

#[test]
fn a_downpour_turns_the_ground_to_mud_and_mud_slows_the_march() {
    // The ground builds up 2 an hour, less 0.1 drying: 0.95 in half an hour.
    let mut w = field(r#"(start: "downpour")"#);
    start(&mut w);
    run(&mut w, 1800);
    let mud = w.ground[0].to_f64();
    assert!((mud - 0.95).abs() < 0.001, "{mud}");

    // A block marching across soaked open ground (it slows 0.5 there) covers
    // half the distance it would on dry.
    let march = |ground: &str| {
        let mut w = field(&format!(r#"(ground: {{ "mud": {ground} }})"#));
        let (line, _) = units(&w);
        let from = w.unit(line).pos;
        w.apply(BLUE, &Command::Order { unit: line, order: Order::move_to(Vec2::from_int(400, 1500)) }).unwrap();
        start(&mut w);
        run(&mut w, 60);
        w.unit(line).pos.distance(from).to_f64()
    };
    let (dry, soaked) = (march("0.0"), march("1.0"));
    assert!(dry > 30.0, "it marched {dry} m");
    let ratio = soaked / dry;
    assert!((ratio - 0.5).abs() < 0.02, "{soaked} m against {dry} m");
}

#[test]
fn messengers_ride_slower_through_mud() {
    let eta = |ground: &str| {
        let mut w = field(&format!(r#"(ground: {{ "mud": {ground} }})"#));
        let (line, _) = units(&w);
        start(&mut w);
        let events = w.apply(BLUE, &Command::Order { unit: line, order: Order::Hold }).unwrap();
        events
            .iter()
            .find_map(|e| match e {
                Event::OrderSent { eta, .. } => Some(*eta),
                _ => None,
            })
            .expect("the order went")
    };
    // 400 m at 6 m/s after 20 s of writing; at half speed in deep mud.
    assert_eq!(eta("0.0"), 87);
    assert_eq!(eta("1.0"), 154);
}

#[test]
fn heavy_weather_tires_troops_faster() {
    let tired = |weather: &str| {
        let mut w = field(weather);
        let (line, _) = units(&w);
        w.apply(BLUE, &Command::Order { unit: line, order: Order::move_to(Vec2::from_int(400, 1500)) }).unwrap();
        start(&mut w);
        run(&mut w, 120);
        w.unit(line).cohesion.fatigue.to_f64()
    };
    let (fair, downpour) = (tired("()"), tired(r#"(start: "downpour")"#));
    assert!(fair > 0.0);
    assert!((downpour / fair - 2.0).abs() < 0.01, "{downpour} against {fair}");
}

#[test]
fn modifiers_see_the_weather_and_the_ground() {
    let lethality = |weather: &str| {
        let w = field(weather);
        let (line, foe) = units(&w);
        w.effects(Some(Attack::Fire), line, Some(foe), false).lethality
    };
    assert_eq!(lethality("()"), Fx::ONE);
    assert_eq!(lethality(r#"(start: "downpour")"#), Fx::ratio(1, 2), "wet powder");
    let deep = lethality(r#"(ground: { "mud": 0.6 })"#);
    assert!((deep - Fx::ratio(8, 10)).abs() < Fx::ratio(1, 1_000_000), "deep mud: {deep}");
    assert_eq!(lethality(r#"(ground: { "mud": 0.4 })"#), Fx::ONE, "not deep enough");
}

#[test]
fn the_seed_decides_whether_and_when_the_weather_turns() {
    let plan = r#"(changes: [(after: 30, within: 60, to: "downpour", chance: 0.5)])"#;
    let comes = |seed: u64| try_field(plan, seed).unwrap().weather_to_come;
    let plans: Vec<_> = (1..=40).map(comes).collect();
    assert_eq!(comes(7), comes(7), "the same seed, the same weather");
    let came: Vec<u32> = plans.iter().filter_map(|p| p.first().map(|&(at, _)| at)).collect();
    assert!(came.len() > 5 && came.len() < 35, "about half: {} of 40", came.len());
    assert!(came.iter().all(|&at| (30 * 60..90 * 60).contains(&at)), "{came:?}");
    assert!(came.iter().any(|&at| at != came[0]), "at different times");
}

#[test]
fn weather_must_name_what_the_packs_define() {
    let wrong = |weather: &str| try_field(weather, 1).unwrap_err();
    assert!(wrong(r#"(start: "hail")"#).contains("unknown weather hail"));
    assert!(wrong(r#"(changes: [(after: 5, to: "hail")])"#).contains("unknown weather hail"));
    assert!(wrong(r#"(ground: { "sand": 0.5 })"#).contains("unknown ground cover sand"));
    assert!(wrong(r#"(ground: { "mud": 1.5 })"#).contains("mud must be in 0..1"));
    assert!(wrong(r#"(changes: [(after: 5, to: "fog", chance: 2)])"#).contains("chance must be in 0..1"));
}
