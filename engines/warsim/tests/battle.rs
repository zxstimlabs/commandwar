use cw_math::{Fx, Vec2};
use warsim::{Command, CommandError, Event, Order, Phase, SideId, UnitId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

/// A scenario from the War Packs in `packs/`.
fn load(scenario: &str, seed: u64) -> World {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let library = cw_pack::Library::new(&cw_pack::read_dir(&root).unwrap()).unwrap();
    let content = library.resolve(scenario).unwrap();
    World::load(|s| content.section_ron(s), scenario, seed).expect("packs load")
}

fn world(seed: u64) -> World {
    load("the_ridge", seed)
}

fn unit_named(w: &World, name: &str) -> UnitId {
    w.units.iter().find(|u| u.name == name).unwrap().id
}

fn start(w: &mut World) {
    w.apply(BLUE, &Command::Ready).unwrap();
    let ev = w.apply(RED, &Command::Ready).unwrap();
    assert!(ev.contains(&Event::BattleStarted));
}

/// Crude scripted commander for tests, cheating through the fog: every idle
/// fighting unit goes for the nearest enemy, attacking it if its side has a
/// contact for it and marching on it if not.
fn script_attacks(w: &mut World) {
    let mut cmds = Vec::new();
    for u in w.units.iter().filter(|u| u.fighting() && u.order == Order::Hold) {
        if w.pending_orders(u.id).next().is_some() {
            continue;
        }
        let nearest =
            w.units.iter().filter(|e| e.side != u.side && e.fighting()).min_by_key(|e| e.pos.distance_sq(u.pos));
        if let Some(e) = nearest {
            let order = match w.picture(u.side).contact_of(e.id) {
                Some(target) => Order::Attack { target },
                None => Order::move_to(e.pos),
            };
            cmds.push((u.side, Command::Order { unit: u.id, order }));
        }
    }
    for (side, cmd) in cmds {
        w.apply(side, &cmd).unwrap();
    }
}

fn run_scripted(seed: u64, ticks: u32) -> World {
    let mut w = world(seed);
    start(&mut w);
    for _ in 0..ticks {
        if w.tick.is_multiple_of(30) {
            script_attacks(&mut w);
        }
        w.step();
        if matches!(w.phase, Phase::Ended { .. }) {
            break;
        }
    }
    w
}

#[test]
fn loads_the_ridge() {
    let w = world(1);
    assert_eq!(w.sides.len(), 2);
    assert_eq!(w.units.len(), 22);
    assert_eq!(w.phase, Phase::Deployment);
    // The ridge crest stands well above the valley floor.
    let crest = w.elevation(Vec2::from_int(2000, 1150));
    let valley = w.elevation(Vec2::from_int(2000, 2400));
    assert!(crest - valley > Fx::from_int(25), "crest {crest} valley {valley}");
}

#[test]
fn units_carry_their_type_key_for_art() {
    let w = world(1);
    let info = w.info(BLUE);
    let first = info.units.iter().find(|u| u.name == "1st Line").unwrap();
    // The pack's key, which stays put when the pack renames or translates the type.
    assert_eq!((first.type_key.as_str(), first.type_name.as_str()), ("line_infantry", "Line infantry"));
}

#[test]
fn reverse_slope_hides_the_red_line() {
    let w = world(1);
    let line = unit_named(&w, "Line III");
    assert!(!w.unit(line).seen_by(BLUE), "Line III should be hidden behind the ridge");
    // A Blue unit that crosses the crest finds them.
    let mut w = w;
    let rifles = unit_named(&w, "Rifles");
    w.units[rifles.index()].pos = Vec2::from_int(1800, 1080);
    w.update_spotting();
    assert!(w.unit(line).seen_by(BLUE));
}

#[test]
fn deployment_rules() {
    let mut w = world(1);
    let first = unit_named(&w, "1st Line");
    let outside = Command::Deploy { unit: first, pos: Vec2::from_int(1000, 1500), facing: None };
    assert_eq!(w.apply(BLUE, &outside), Err(CommandError::OutsideDeployZone));
    let enemy = unit_named(&w, "Line I");
    let steal = Command::Deploy { unit: enemy, pos: Vec2::from_int(1000, 2500), facing: None };
    assert_eq!(w.apply(BLUE, &steal), Err(CommandError::NotYourUnit));
    // Opening orders take effect immediately, with no courier.
    let to = Vec2::from_int(1100, 1900);
    w.apply(BLUE, &Command::Order { unit: first, order: Order::move_to(to) }).unwrap();
    assert_eq!(w.unit(first).order, Order::move_to(to));
    assert!(w.couriers.is_empty());
    // Time does not pass until everyone is ready.
    assert!(w.step().is_empty());
    assert_eq!(w.tick, 0);
}

/// A move may say which way to face at the end: the block wheels to it once there,
/// and only then holds.
#[test]
fn a_move_can_end_facing_a_given_way() {
    let mut w = world(1);
    let first = unit_named(&w, "1st Line");
    let (pos, facing) = (w.unit(first).pos, w.unit(first).facing);
    // Back 80 m, then face a quarter turn from where it started.
    let to = pos - facing * Fx::from_int(80);
    let side_on = Vec2::new(-facing.y, facing.x);
    let nowhere = Order::Move { to, facing: Some(Vec2::ZERO) };
    w.apply(BLUE, &Command::Order { unit: first, order: nowhere }).unwrap();
    assert_eq!(w.unit(first).order, Order::move_to(to), "a facing of zero is no facing");
    // It need not be a unit vector.
    let order = Order::Move { to, facing: Some(side_on * Fx::from_int(3)) };
    w.apply(BLUE, &Command::Order { unit: first, order }).unwrap();
    start(&mut w);
    let mut arrived = None;
    while w.unit(first).order != Order::Hold && w.tick < 600 {
        w.step();
        if arrived.is_none() && w.unit(first).pos.distance(to) <= Fx::from_int(5) {
            arrived = Some(w.tick);
        }
    }
    let u = w.unit(first);
    assert_eq!(u.order, Order::Hold, "still marching or wheeling at tick {}", w.tick);
    assert!(u.pos.distance(to) <= Fx::from_int(5), "stopped at {:?}", u.pos);
    assert!(u.facing.dot(side_on).to_f64() > 0.999, "faces {:?}, not {side_on:?}", u.facing);
    assert!(w.tick > arrived.unwrap(), "it wheels after it arrives");
}

#[test]
fn orders_ride_with_couriers() {
    let mut w = world(1);
    start(&mut w);
    let unit = unit_named(&w, "1st Hussars");
    let dist = w.side(BLUE).general.distance(w.unit(unit).pos).to_f64();
    let order = Order::move_to(Vec2::from_int(700, 2200));
    let ev = w.apply(BLUE, &Command::Order { unit, order }).unwrap();
    let expected = (20.0 + dist / 6.0).ceil() as u32;
    assert_eq!(ev, vec![Event::OrderSent { side: BLUE, unit, eta: expected, link: warsim::LinkId(0), by: None }]);
    for _ in 0..expected - 1 {
        w.step();
        assert_eq!(w.unit(unit).order, Order::Hold, "order arrived early at tick {}", w.tick);
    }
    let ev = w.step();
    assert!(ev.contains(&Event::OrderReceived { side: BLUE, unit }));
    assert_eq!(w.unit(unit).order, order);
}

#[test]
fn same_seed_same_battle() {
    let a = run_scripted(7, 1500);
    let b = run_scripted(7, 1500);
    assert_eq!(a.checksum(), b.checksum());
    let c = run_scripted(8, 1500);
    assert_ne!(a.checksum(), c.checksum());
}

/// A scripted battle (no AI) pinned bit for bit: the simulation alone must not
/// change unless a rule or the data does.
#[test]
fn pinned_scripted_battle() {
    let w = run_scripted(7, 1500);
    assert_eq!(w.checksum(), 0x977c_4715_3ad3_b8f5, "got {:#018x}", w.checksum());
}

#[test]
fn a_battle_reaches_a_result() {
    let w = run_scripted(3, 4 * 3600);
    assert!(matches!(w.phase, Phase::Ended { .. }), "still fighting at tick {}", w.tick);
    let lost: u32 = w.units.iter().map(|u| u.losses.total()).sum();
    assert!(lost > 500, "only {lost} casualties");
}

#[test]
fn world_round_trips_through_serde() {
    let w = run_scripted(5, 600);
    let json = ron::to_string(&w).unwrap();
    let back: World = ron::from_str(&json).unwrap();
    assert_eq!(back.checksum(), w.checksum());
}
