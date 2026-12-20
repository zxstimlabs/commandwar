//! Reports: a general knows his own blocks, and what they see of the enemy, only
//! as their reports come in.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{Command, Event, Order, Post, SideId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

/// A general who sees only what is right in front of him.
const BLIND: &str = r#"(
    rules: (command: (general_sight: 300, report_every: 60, report_gap: 10)),
)"#;

fn battle() -> World {
    let pack = common::ridge_pack("blind");
    let mut w = common::load("blind", "the_ridge", &[("blind/pack.ron", &pack), ("blind/blind.ron", BLIND)], 1);
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
    w
}

#[test]
fn what_blocks_see_reaches_the_general_by_report() {
    let mut w = battle();
    let carabiniers = unit_named(&w, "Carabiniers");
    w.units[carabiniers.index()].pos = Vec2::from_int(500, 1800);
    w.update_spotting();
    assert!(w.unit(carabiniers).seen_by(BLUE), "Blue's blocks see it");
    assert!(w.picture(BLUE).contact_of(carabiniers).is_none(), "but the general doesn't know yet");
    let mut arrived = None;
    for _ in 0..400 {
        w.step();
        if w.picture(BLUE).contact_of(carabiniers).is_some() {
            arrived = Some(w.tick);
            break;
        }
    }
    let arrived = arrived.expect("a report brings it in");
    let c = w.picture(BLUE).contact(w.picture(BLUE).contact_of(carabiniers).unwrap()).unwrap();
    assert!(c.seen < arrived, "seen before the news arrived");
}

#[test]
fn own_blocks_are_known_as_last_reported() {
    let mut w = battle();
    let first = unit_named(&w, "1st Line");
    let to = Vec2::from_int(1100, 1900);
    let events = w.apply(BLUE, &Command::Order { unit: first, order: Order::Move { to } }).unwrap();
    assert!(matches!(events[..], [Event::OrderSent { .. }]));
    assert!(w.picture(BLUE).awaiting(Post::Unit(first), w.tick));

    let mut acked = false;
    let mut moved_unknown = false;
    for _ in 0..900 {
        let events = w.step();
        let entry = &w.picture(BLUE).own[&first];
        if w.unit(first).pos.distance(entry.pos) > Fx::from_int(30) {
            moved_unknown = true;
        }
        if events.contains(&Event::OrderAcknowledged { side: BLUE, unit: first, by: None }) {
            acked = true;
            assert_eq!(w.picture(BLUE).order_of(entry), Order::Move { to }, "the report carries the order it is under");
            assert!(entry.by.is_some(), "by messenger, not seen");
            assert!(!w.picture(BLUE).awaiting(Post::Unit(first), w.tick));
        }
    }
    assert!(acked, "the acknowledgement came back");
    assert!(moved_unknown, "the block was somewhere other than the general thought");
}
