//! Links: orders over flags, radio and runners, from a test pack over The Ridge.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{Command, Event, Order, SideId, World};

const SIGNALS: &str = r#"(
    rules: (command: (capture_distance: 5000)), // the whole field is enemy country
    links: {
        "flags": (name: "Flags", instant: true, base_delay: 5, range: 600, needs_line_of_sight: true, jam_resist: 1.0),
        "radio": (name: "Radio", instant: true, base_delay: 3),
        "runner": (name: "Runner", speed: 3, base_delay: 10, capture_risk: 1.0),
    },
    blocks: {
        "line_infantry": (links: ["flags", "aide"]),
        "hussars": (links: ["radio"]),
        "light_infantry": (links: ["runner"]),
        "cuirassiers": (jammer: (radius: 5000, power: 1.0)),
    },
)"#;

fn battle() -> World {
    let pack = common::ridge_pack("signals");
    let mut w =
        common::load("signals", "the_ridge", &[("signals/pack.ron", &pack), ("signals/signals.ron", SIGNALS)], 1);
    w.apply(SideId(0), &Command::Ready).unwrap();
    w.apply(SideId(1), &Command::Ready).unwrap();
    w
}

fn order(w: &mut World, name: &str) -> Event {
    let unit = unit_named(w, name);
    let to = w.unit(unit).pos + Vec2::new(Fx::ZERO, Fx::from_int(-50));
    w.apply(SideId(0), &Command::Order { unit, order: Order::move_to(to) }).unwrap().remove(0)
}

#[test]
fn the_first_link_that_reaches_is_used() {
    let mut w = battle();
    // The general is about 340 m from the 3rd Line and in sight: flags.
    let flags = w.era.links.iter().position(|l| l.key == "flags").unwrap();
    let Event::OrderSent { eta, link, .. } = order(&mut w, "3rd Line") else { panic!("not sent") };
    assert_eq!((eta, link.index()), (5, flags));
    // The 1st Line is 900 m off, beyond the flags: an aide rides (20 s + 900 m / 6 m/s).
    let first = unit_named(&w, "1st Line");
    let Event::OrderSent { eta, .. } = order(&mut w, "1st Line") else { panic!("not sent") };
    assert!((165..=175).contains(&eta), "an aide rides for {eta} s");
    let aide = w.era.links.iter().position(|l| l.key == "aide").unwrap();
    assert_eq!(w.pending_orders(first).next().unwrap().link.index(), aide);
}

#[test]
fn jammed_radio_leaves_no_way_through() {
    let mut w = battle();
    let hussars = unit_named(&w, "1st Hussars");
    assert_eq!(order(&mut w, "1st Hussars"), Event::OrderNotSent { side: SideId(0), unit: hussars, by: None });
    assert!(w.pending_orders(hussars).next().is_none());
}

#[test]
fn runners_can_be_taken() {
    let mut w = battle();
    let rifles = unit_named(&w, "Rifles");
    assert!(matches!(order(&mut w, "Rifles"), Event::OrderSent { .. }));
    let mut events = Vec::new();
    for _ in 0..400 {
        events.extend(w.step());
    }
    assert!(events.contains(&Event::MessageCaptured { side: SideId(0), unit: Some(rifles), leader: None }));
    assert!(!events.iter().any(|e| matches!(e, Event::OrderReceived { unit, .. } if *unit == rifles)));
    assert_eq!(w.unit(rifles).order, Order::Hold);
}
