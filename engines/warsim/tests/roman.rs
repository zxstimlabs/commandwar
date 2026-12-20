use cw_math::{Fx, Vec2};
use warsim::{Command, Event, Order, SideId, UnitId, World};

const ERA: &str = include_str!("../../../data/eras/roman.ron");
const BROOK: &str = include_str!("../../../data/scenarios/the_brook.ron");

const ROME: SideId = SideId(0);
const GAULS: SideId = SideId(1);

fn unit_named(w: &World, name: &str) -> UnitId {
    w.units.iter().find(|u| u.name == name).unwrap().id
}

#[test]
fn loads_the_brook() {
    let w = World::from_ron(ERA, BROOK, 1).expect("data files load");
    let cohort = w.unit(unit_named(&w, "Cohort I"));
    assert_eq!(cohort.ammo, Some(Fx::from_int(2)), "two pila a man");
    assert_eq!(w.unit(unit_named(&w, "Ala I")).ammo, None, "cavalry carries no missiles");
    assert!(w.era.unit_type(cohort.kind).armor > w.era.unit_type(w.unit(unit_named(&w, "Arverni")).kind).armor);
}

#[test]
fn pila_fly_on_the_run_before_the_lines_meet() {
    let mut w = World::from_ron(ERA, BROOK, 7).unwrap();
    let (cohort, warband) = (unit_named(&w, "Cohort I"), unit_named(&w, "Helvetii"));
    let north = Some(Vec2::from_int(0, -1));
    w.apply(ROME, &Command::Deploy { unit: cohort, pos: Vec2::from_int(1300, 1760), facing: north }).unwrap();
    w.apply(
        GAULS,
        &Command::Deploy { unit: warband, pos: Vec2::from_int(1300, 940), facing: Some(Vec2::from_int(0, 1)) },
    )
    .unwrap();
    w.apply(ROME, &Command::Order { unit: cohort, order: Order::Attack { target: warband } }).unwrap();
    w.apply(ROME, &Command::Ready).unwrap();
    w.apply(GAULS, &Command::Ready).unwrap();

    let mut charged = false;
    for _ in 0..1500 {
        for e in w.step() {
            charged |= matches!(e, Event::Charge { unit, .. } if unit == cohort);
        }
        if w.unit(cohort).melee_with.is_some() {
            let pila_left = w.unit(cohort).ammo.unwrap();
            assert!(pila_left < Fx::from_int(2), "pila thrown before contact, {pila_left:?} left");
            assert!(w.unit(warband).men < 800, "the volley drew blood");
            assert!(charged, "the cohort charged home");
            return;
        }
    }
    panic!("the cohort never reached the warband");
}
