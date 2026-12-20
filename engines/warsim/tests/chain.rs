//! The chain of command: commanders on the map, reports passing up through them,
//! direct orders, directives with triggers, and signals.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{
    Command, CommandError, Directive, Event, LeaderId, Order, Phase, Post, SideId, SignalId, Task, Trigger, World,
};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

/// The Ridge as "chain": its own commands, with the left wing's commander further
/// back, a command for the left's guns under him, and the right wing's commander
/// out on the flank. Drums carry 1200 m, and everyone sees only 300 m, so news
/// travels by report.
fn chain_pack() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/the_ridge/battle.ron");
    let ridge = std::fs::read_to_string(root).unwrap();
    let edits = [
        (r#""the_ridge": ("#, r#""chain": ("#),
        (
            r#"(key: "blue_left", name: "Left wing", pos: (x: 1400, y: 2600)),"#,
            r#"(key: "blue_left", name: "Left wing", pos: (x: 1300, y: 2850)),
                        (key: "guns", name: "Left guns", under: "blue_left", pos: (x: 1900, y: 2400)),"#,
        ),
        (
            r#"(key: "blue_right", name: "Right wing", pos: (x: 2700, y: 2650)),"#,
            r#"(key: "blue_right", name: "Right wing", pos: (x: 3600, y: 2900)),"#,
        ),
        (r#"(name: "A Battery", "#, r#"(name: "A Battery", command: "guns", "#),
        (
            "art: (menu_map: \"paper\"),",
            r#"rules: (command: (general_sight: 300, report_every: 60, report_gap: 10)),
    links: { "drums": (name: "Drums", instant: true, base_delay: 2, range: 1200) },"#,
        ),
    ];
    edits.iter().fold(ridge, |s, (a, b)| {
        assert!(s.contains(a), "the_ridge has no {a}");
        s.replace(a, b)
    })
}

fn deploying() -> World {
    let pack = common::ridge_pack("chain");
    let battle = chain_pack();
    common::load("chain", "chain", &[("chain/pack.ron", &pack), ("chain/chain.ron", &battle)], 1)
}

fn fighting() -> World {
    let mut w = deploying();
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
    assert_eq!(w.phase, Phase::Battle);
    w
}

/// One of Blue's commanders.
fn leader_named(w: &World, name: &str) -> LeaderId {
    w.leaders.iter().find(|l| l.side == BLUE && l.name == name).unwrap().id
}

#[test]
fn commands_come_from_the_scenario() {
    let w = deploying();
    let (left, guns) = (leader_named(&w, "Left wing"), leader_named(&w, "Left guns"));
    assert_eq!(w.leader(guns).superior, Some(left));
    assert_eq!(w.unit(unit_named(&w, "A Battery")).leader, Some(guns));
    assert_eq!(w.unit(unit_named(&w, "Rifles")).leader, None);
    assert!(w.commands(Post::Leader(left), Post::Unit(unit_named(&w, "A Battery"))));
    assert!(!w.commands(Post::Leader(guns), Post::Unit(unit_named(&w, "1st Line"))));
    assert_eq!(w.info(BLUE).leaders.len(), 3);
    assert!(w.info(RED).leaders.iter().all(|l| w.leader(l.id).side == RED));

    let broken = chain_pack().replace(r#"under: "blue_left""#, r#"under: "blue_right""#);
    let pack = common::ridge_pack("chain");
    let err =
        common::try_load("chain", "chain", &[("chain/pack.ron", &pack), ("chain/chain.ron", &broken)], 1).unwrap_err();
    assert!(err.contains("listed before it"), "{err}");
}

#[test]
fn news_passes_up_through_the_commander() {
    let mut w = fighting();
    let left = leader_named(&w, "Left wing");
    let first = unit_named(&w, "1st Line");
    // When the commander first heard from the block by report, and when the
    // general heard the same news.
    let mut to_commander = None;
    let mut to_general = None;
    for _ in 0..400 {
        w.step();
        let theirs = &w.leader(left).picture.own[&first];
        if to_commander.is_none() && theirs.by.is_some() {
            to_commander = Some((theirs.seen, w.tick));
        }
        let mine = &w.picture(BLUE).own[&first];
        if let Some((seen, _)) = to_commander
            && to_general.is_none()
            && mine.seen >= seen
        {
            to_general = Some(w.tick);
        }
    }
    let (_, heard) = to_commander.expect("the block reported to its commander");
    let passed_on = to_general.expect("the commander passed it on");
    assert!(passed_on > heard, "the general heard after his commander did");
    // The general knows his commanders the same way.
    assert!(w.picture(BLUE).leaders[&left].by.is_some());
}

#[test]
fn a_direct_order_takes_a_block_from_its_commander() {
    let mut w = fighting();
    let left = leader_named(&w, "Left wing");
    let first = unit_named(&w, "1st Line");
    let to = Vec2::from_int(1100, 2000);
    let events = w.apply(BLUE, &Command::Order { unit: first, order: Order::Move { to } }).unwrap();
    assert!(matches!(events[..], [Event::OrderSent { by: None, .. }]));
    while w.pending_orders(first).next().is_some() {
        w.step();
    }
    assert_eq!(w.unit(first).leader, None, "the general has it now");
    assert_eq!(w.unit(first).order, Order::Move { to });

    // Its old commander, not knowing, orders it about: the order is refused.
    let back = Order::Move { to: Vec2::from_int(1100, 2500) };
    let lost = Command::Order { unit: first, order: back };
    w.apply_as(Post::Leader(left), &lost).unwrap();
    let mut refused = false;
    while w.pending_orders(first).next().is_some() {
        refused |= w.step().contains(&Event::OrderLost { side: BLUE, unit: first });
    }
    assert!(refused);
    assert_ne!(w.unit(first).order, back);

    // Handed back, it answers to him again.
    w.apply(BLUE, &Command::Attach { unit: first, leader: Some(left) }).unwrap();
    while w.pending_orders(first).next().is_some() {
        w.step();
    }
    assert_eq!(w.unit(first).leader, Some(left));

    // A commander can't order blocks outside his command.
    let fourth = unit_named(&w, "4th Line");
    let other = Command::Order { unit: fourth, order: Order::Hold };
    assert_eq!(w.apply_as(Post::Leader(left), &other), Err(CommandError::NotUnderYou));
}

#[test]
fn directives_wait_for_their_triggers() {
    let mut w = deploying();
    let (left, right) = (leader_named(&w, "Left wing"), leader_named(&w, "Right wing"));
    let hold = Directive::new(Task::Hold, Vec2::from_int(1300, 2400));
    w.apply(BLUE, &Command::Direct { leader: left, directive: hold }).unwrap();
    assert_eq!(w.leader(left).directive, Some(hold), "before the battle it is given in person");

    let advance = SignalId(0);
    let on_signal = Directive {
        trigger: Some(Trigger::Signal { signal: advance }),
        ..Directive::new(Task::Advance, Vec2::from_int(1300, 1700))
    };
    let at_ten = Directive {
        trigger: Some(Trigger::At { tick: 600 }),
        ..Directive::new(Task::Attack, Vec2::from_int(3000, 1000))
    };
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
    for (leader, directive) in [(left, on_signal), (right, on_signal), (right, at_ten)] {
        let events = w.apply(BLUE, &Command::Direct { leader, directive }).unwrap();
        assert!(matches!(events[..], [Event::DirectiveSent { by: None, .. }]));
    }
    let mut events = Vec::new();
    while w.couriers.iter().any(|c| c.from == Post::General(BLUE)) {
        events.extend(w.step());
    }
    assert_eq!(w.leader(left).directive, Some(hold), "still holding: no signal yet");
    assert_eq!(w.leader(left).waiting.len(), 1);

    let given = w.apply(BLUE, &Command::Signal { signal: advance }).unwrap();
    assert_eq!(given, vec![Event::SignalGiven { side: BLUE, signal: advance, by: None }]);
    for _ in 0..5 {
        events.extend(w.step());
    }
    assert!(events.contains(&Event::DirectiveStarted { side: BLUE, leader: left }));
    assert_eq!(w.leader(left).directive.map(|d| d.task), Some(Task::Advance));
    // The right wing's commander is beyond the drums' reach.
    assert_eq!(w.leader(right).directive, None);
    while w.tick < 600 {
        events.extend(w.step());
    }
    assert_eq!(w.leader(right).directive.map(|d| d.task), Some(Task::Attack), "at ten minutes");
    assert_eq!(w.leader(right).waiting.len(), 1, "still waiting for the drums");

    // Each commander's acknowledgement reached the general.
    for leader in [left, right] {
        assert!(events.contains(&Event::DirectiveAcknowledged { side: BLUE, leader, by: None }));
    }
}

#[test]
fn commanders_order_their_own_blocks_and_ride() {
    let mut w = fighting();
    let guns = leader_named(&w, "Left guns");
    let battery = unit_named(&w, "A Battery");
    let to = Vec2::from_int(1900, 2100);
    let events = w.apply_as(Post::Leader(guns), &Command::Order { unit: battery, order: Order::Move { to } }).unwrap();
    assert!(matches!(events[..], [Event::OrderSent { by: Some(g), .. }] if g == guns));
    w.apply_as(Post::Leader(guns), &Command::MoveGeneral { to: Vec2::from_int(1900, 2300) }).unwrap();
    for _ in 0..120 {
        w.step();
    }
    assert_eq!(w.unit(battery).order, Order::Move { to });
    assert_eq!(w.unit(battery).leader, Some(guns), "its own commander's order leaves it with him");
    assert!(w.leader(guns).pos.distance(Vec2::from_int(1900, 2300)) < Fx::from_int(5));
    // A commander directs only those below him.
    let up = Command::Direct { leader: leader_named(&w, "Left wing"), directive: Directive::new(Task::Hold, to) };
    assert_eq!(w.apply_as(Post::Leader(guns), &up), Err(CommandError::NotUnderYou));
}
