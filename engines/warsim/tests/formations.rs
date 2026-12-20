//! Formations, from a small test pack laid over The Ridge.

use cw_math::{Fx, Vec2};
use warcomputer::Aspect;
use warsim::{Command, CommandError, Event, Order, Phase, SideId, UnitId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

const DRILL_MANIFEST: &str = r#"(
    id: "drill", name: "Drill", version: "0.1.0", authors: ["tests"], license: "CC-BY-SA-4.0",
    depends: ["the_ridge"], files: ["drill.ron"],
)"#;

const DRILL: &str = r#"(
    formations: {
        "line":   (name: "Line"),
        "column": (name: "Column", frontage: 0.25, depth: 4, speed: 1.5, density: 1.6, form_secs: 30),
        "square": (name: "Square", frontage: 0.4, depth: 2.5, speed: 0.2, all_round: true, form_secs: 60,
                   tags: ["square"]),
    },
    blocks: {
        "line_infantry": (formations: ["line", "column", "square"]),
    },
)"#;

fn world() -> World {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let mut files = cw_pack::read_dir(&root).unwrap();
    files.insert("drill/pack.ron".into(), DRILL_MANIFEST.into());
    files.insert("drill/drill.ron".into(), DRILL.into());
    let library = cw_pack::Library::new(&files).unwrap();
    let content = library.resolve("drill").unwrap();
    World::load(|s| content.section_ron(s), "the_ridge", 3).expect("packs load")
}

fn unit_named(w: &World, name: &str) -> UnitId {
    w.units.iter().find(|u| u.name == name).unwrap().id
}

fn formation(w: &World, key: &str) -> warsim::FormationId {
    w.era.formation_id(key).unwrap()
}

#[test]
fn blocks_start_in_their_first_formation() {
    let w = world();
    let line = unit_named(&w, "1st Line");
    assert_eq!(w.unit(line).formation, Some(formation(&w, "line")));
    assert_eq!(w.frontage(line), w.unit_type(line).frontage);
    // Types that list no formations have none.
    assert_eq!(w.unit(unit_named(&w, "1st Hussars")).formation, None);
}

#[test]
fn a_square_has_no_flank_and_carries_its_tags() {
    let mut w = world();
    let line = unit_named(&w, "1st Line");
    let behind = w.unit(line).pos + Vec2::from_int(0, 200); // it faces north
    assert_eq!(w.struck_on(line, behind), Aspect::Rear);

    let square = formation(&w, "square");
    w.apply(BLUE, &Command::Form { unit: line, formation: square }).unwrap();
    assert_eq!(w.unit(line).formation, Some(square), "in deployment it forms at once");
    assert_eq!(w.struck_on(line, behind), Aspect::Front);
    assert!(w.tags(line).any(|t| t == "square"));
    assert_eq!(w.frontage(line), w.unit_type(line).frontage * Fx::ratio(4, 10));
}

#[test]
fn only_known_formations() {
    let mut w = world();
    let hussars = unit_named(&w, "1st Hussars");
    let square = formation(&w, "square");
    assert_eq!(w.apply(BLUE, &Command::Form { unit: hussars, formation: square }), Err(CommandError::UnknownFormation));
}

#[test]
fn forming_takes_time_and_narrows_the_front() {
    let mut w = world();
    let line = unit_named(&w, "6th Line");
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
    assert_eq!(w.phase, Phase::Battle);

    // Order a march first, then a change to column: both ride by courier.
    let start = w.unit(line).pos;
    let goal = start + Vec2::from_int(0, -300);
    w.apply(BLUE, &Command::Order { unit: line, order: Order::Move { to: goal } }).unwrap();
    let column = formation(&w, "column");
    let ev = w.apply(BLUE, &Command::Form { unit: line, formation: column }).unwrap();
    assert!(matches!(ev[..], [Event::OrderSent { .. }]));

    // Until the courier arrives it marches in line.
    let mut formed_at = None;
    let mut moved_while_forming = false;
    for _ in 0..400 {
        w.step();
        let u = w.unit(line);
        if formed_at.is_none() && u.formation == Some(column) {
            formed_at = Some((w.tick, u.pos));
        }
        if let Some((t, p)) = formed_at
            && w.tick < t + 29
            && u.pos != p
        {
            moved_while_forming = true;
        }
    }
    let (t, _) = formed_at.expect("the order to form column arrived");
    assert!(!moved_while_forming, "a block stands while it forms");
    assert!(w.unit(line).formed_at >= t + 29);
    assert_eq!(w.frontage(line), w.unit_type(line).frontage / 4);
}
