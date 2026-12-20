//! Each side's picture: enemy blocks as contacts, judged from afar and aging out
//! of sight.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{Command, Order, SideId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

fn ridge() -> World {
    common::load("the_ridge", "the_ridge", &[], 1)
}

/// Test harness: puts a block somewhere at once, and lets everyone look again.
fn teleport(w: &mut World, name: &str, to: Vec2) -> warsim::UnitId {
    let unit = unit_named(w, name);
    w.units[unit.index()].pos = to;
    w.update_spotting();
    unit
}

#[test]
fn enemies_are_contacts_judged_from_afar() {
    let mut w = ridge();
    teleport(&mut w, "Line I", Vec2::from_int(1700, 2000));
    teleport(&mut w, "Line II", Vec2::from_int(1500, 1500));
    let picture = w.picture(BLUE);
    assert_eq!(picture.contacts.len(), 2, "Blue sees the two lines that came close");
    let mut errors = Vec::new();
    for (k, c) in picture.contacts.iter().enumerate() {
        assert_eq!(c.id.index(), k, "contacts are numbered by the side that sees them");
        let truth = w.unit(picture.unit_of(c.id).unwrap());
        assert_eq!(truth.side, RED);
        assert!(c.men_low <= truth.men && truth.men <= c.men_high, "the true strength is in the judged range");
        assert!(c.pos.distance(truth.pos) <= c.error * 3 / 2 + Fx::ONE, "placed within its error");
        assert!(c.error_at(w.tick + 120, &w) > c.error_at(w.tick, &w), "the error grows out of sight");
        assert!(!c.lost_at(w.tick, &w) && c.lost_at(w.tick + 3600, &w));
        errors.push(c.error);
    }
    assert!(errors[0] < errors[1], "the nearer line is judged more closely");
}

#[test]
fn attacks_on_a_vanished_contact_go_to_where_it_was_seen() {
    let mut w = ridge();
    let hussars = unit_named(&w, "1st Hussars");
    let seen_at = Vec2::from_int(500, 1800);
    let unit = teleport(&mut w, "Carabiniers", seen_at);
    let target = w.picture(BLUE).contact_of(unit).expect("in sight");
    let believed = w.picture(BLUE).contact(target).unwrap().pos;
    // It slips away out of sight; Blue still believes it is where it was.
    let corner = Vec2::from_int(3600, 150);
    teleport(&mut w, "Carabiniers", corner);
    assert!(!w.unit(unit).seen_by(BLUE));
    assert_eq!(w.picture(BLUE).contact(target).unwrap().pos, believed);

    w.apply(BLUE, &Command::Order { unit: hussars, order: Order::Attack { target } }).unwrap();
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
    let start = w.unit(hussars).pos.distance(believed);
    for _ in 0..120 {
        w.step();
    }
    assert!(
        w.unit(hussars).pos.distance(believed) < start - Fx::from_int(200),
        "the hussars ride for where it was seen"
    );
    for _ in 0..900 {
        w.step();
    }
    assert_eq!(w.unit(hussars).order, Order::Hold, "finding nothing there, they halt");
    assert!(w.unit(hussars).pos.distance(believed) < Fx::from_int(50));
}
