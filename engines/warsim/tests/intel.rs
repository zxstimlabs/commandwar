//! What a side can tell apart: enemy blocks seen from afar read as groups,
//! which can't be attacked until someone comes close enough to tell their
//! blocks apart; and the briefing's reports, which are groups from the start.
//! On a flat field laid over The Ridge's era.

mod common;

use common::unit_named;
use cw_math::{Fx, Vec2};
use warsim::{Command, CommandError, ContactId, Order, Post, SideId, Source, UnitId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

/// Blue's line faces north from y 3000, its general 900 m behind. Red's Left
/// and Right stand 200 m apart, 1200 m off; Far stands alone on the right,
/// where only the wing's commander can see it.
const FIELD: &str = r##"(
    {rules}
    scenarios: {
        "intel_field": (
            name: "Intel field",
            era: "Napoleonic Wars",
            map: (width: 4000, height: 4000, cell: 50),
            sides: [
                (
                    name: "Blue", color: "#2f5fb3", general: (x: 2000, y: 3900),
                    deploy_zone: (min: (x: 0, y: 2500), max: (x: 4000, y: 4000)),
                    commands: [(key: "wing", name: "Wing", pos: (x: 2100, y: 3700))],
                    units: [
                        (name: "Line", command: "wing", type: "line_infantry", pos: (x: 2000, y: 3000), facing: (x: 0, y: -1)),
                    ],
                    intel: {intel},
                ),
                (
                    name: "Red", color: "#b33a2f", general: (x: 2000, y: 100),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 4000, y: 2000)),
                    units: [
                        (name: "Left", type: "line_infantry", pos: (x: 1900, y: {y}), facing: (x: 0, y: 1)),
                        (name: "Right", type: "line_infantry", pos: (x: 2100, y: {y}), facing: (x: 0, y: 1)),
                        (name: "Far", type: "line_infantry", pos: (x: 3500, y: {y}), facing: (x: 0, y: 1)),
                        (name: "Guns", type: "foot_artillery", pos: (x: 500, y: 200), facing: (x: 0, y: 1)),
                    ],
                ),
            ],
        ),
    },
)"##;

/// Blocks told apart only within three tenths of sight, for a plain observer.
const FOG: &str = "rules: (intel: (resolve: 0.3, group_gap: 300)),";
/// The era's own rules.
const ERA: &str = "";

fn try_field(rules: &str, intel: &str, y: i64) -> Result<World, String> {
    let field = FIELD.replace("{rules}", rules).replace("{intel}", intel).replace("{y}", &y.to_string());
    common::try_load(
        "intel",
        "intel_field",
        &[("intel/pack.ron", &common::ridge_pack("intel")), ("intel/intel.ron", &field)],
        1,
    )
}

fn field(rules: &str, intel: &str, y: i64) -> World {
    try_field(rules, intel, y).expect("packs load")
}

/// Test harness: puts a block somewhere at once, and lets everyone look again.
fn teleport(w: &mut World, unit: UnitId, x: i64, y: i64) {
    w.units[unit.index()].pos = Vec2::from_int(x, y);
    w.update_spotting();
}

fn attack(w: &mut World, target: ContactId) -> Result<(), CommandError> {
    let line = unit_named(w, "Line");
    w.apply(BLUE, &Command::Order { unit: line, order: Order::Attack { target } }).map(|_| ())
}

fn live(w: &World) -> Vec<ContactId> {
    w.picture(BLUE).contacts.iter().filter(|c| !c.ended).map(|c| c.id).collect()
}

#[test]
fn blocks_seen_from_afar_are_a_group_until_told_apart() {
    let mut w = field(FOG, "[]", 1800);
    let (left, right, far) = (unit_named(&w, "Left"), unit_named(&w, "Right"), unit_named(&w, "Far"));
    let picture = w.picture(BLUE);
    let group = picture.contact_of(left).unwrap();
    assert_eq!(picture.contact_of(right), Some(group), "neighbours 200 m apart are one group");
    assert_ne!(picture.contact_of(far), Some(group), "a block 1400 m off is another");
    assert_eq!(live(&w).len(), 2);

    let g = picture.contact(group).unwrap();
    let (low, high) = g.blocks.expect("a group");
    assert!(low <= 2 && 2 <= high && low < high, "it seems to hold {low}..{high} blocks, never surely 2");
    let men = w.unit(left).men + w.unit(right).men;
    assert!(g.men_low <= men && men <= g.men_high, "its strength is both blocks'");
    assert_eq!(picture.unit_of(group), None, "no block of it can be named");
    let lone = picture.contact(picture.contact_of(far).unwrap()).unwrap();
    assert!(lone.blocks.is_some_and(|(low, high)| low == 1 && high >= 2), "a lone block far off is a group too");
    assert_eq!(attack(&mut w, group), Err(CommandError::NotResolved));

    // Left comes within 300 m of Blue's line, and is told apart.
    teleport(&mut w, left, 1900, 2700);
    let picture = w.picture(BLUE);
    let block = picture.contact_of(left).unwrap();
    assert_ne!(block, group);
    assert_eq!(picture.unit_of(block), Some(left));
    assert_eq!(picture.contact(block).unwrap().from, Some(group), "it was told apart from the group");
    assert_eq!(picture.contact_of(right), Some(group), "Right is still not told apart");
    assert!(picture.contact(group).unwrap().blocks.is_some_and(|(low, _)| low <= 1));
    assert_eq!(attack(&mut w, block), Ok(()));

    // Right too: nothing is left of the group.
    teleport(&mut w, right, 2100, 2700);
    let picture = w.picture(BLUE);
    assert!(picture.contact(group).unwrap().ended);
    assert_eq!(picture.contact(picture.contact_of(right).unwrap()).unwrap().from, Some(group));
    assert_eq!(attack(&mut w, group), Err(CommandError::BadTarget), "an ended group is no target");
}

#[test]
fn a_block_told_apart_stays_so_from_afar() {
    let mut w = field(FOG, "[]", 1800);
    let left = unit_named(&w, "Left");
    teleport(&mut w, left, 1900, 2700);
    let block = w.picture(BLUE).contact_of(left).unwrap();
    teleport(&mut w, left, 1900, 1800);
    assert_eq!(w.picture(BLUE).contact_of(left), Some(block), "seen again from afar, still the same block");
    assert_eq!(w.picture(BLUE).unit_of(block), Some(left));
}

#[test]
fn a_group_splits_when_its_blocks_part() {
    let mut w = field(FOG, "[]", 1800);
    let (left, right) = (unit_named(&w, "Left"), unit_named(&w, "Right"));
    let group = w.picture(BLUE).contact_of(left).unwrap();
    teleport(&mut w, right, 900, 1800);
    let picture = w.picture(BLUE);
    let split = picture.contact_of(right).unwrap();
    assert_ne!(split, group, "1000 m apart, they are two groups");
    let s = picture.contact(split).unwrap();
    assert!(s.is_group() && s.from == Some(group));
    assert_eq!(picture.contact_of(left), Some(group));
}

#[test]
fn by_default_every_block_is_told_apart() {
    let w = field(ERA, "[]", 1800);
    let picture = w.picture(BLUE);
    assert_eq!(live(&w).len(), 3);
    for c in &picture.contacts {
        assert!(!c.is_group());
        assert!(picture.unit_of(c.id).is_some());
    }
    // The wing's commander, standing nearer, has the clearest view of Left.
    let wing = w.leaders.iter().find(|l| l.side == BLUE).unwrap().id;
    let source = |holder: Post| {
        let p = w.picture_of(holder);
        p.contact(p.contact_of(unit_named(&w, "Left")).unwrap()).unwrap().source
    };
    assert_eq!(source(Post::Leader(wing)), Source::Seen, "he sees it himself");
    assert_eq!(source(Post::General(BLUE)), Source::Report, "and the camp hears of it");
}

#[test]
fn coming_under_fire_tells_the_firing_block_apart() {
    // Red's battery opens on Blue's line from 900 m: too far to tell apart by
    // eye, but the line knows what is firing at it, and reports it.
    let mut w = field(FOG, "[]", 200);
    let (guns, line) = (unit_named(&w, "Guns"), unit_named(&w, "Line"));
    teleport(&mut w, guns, 2000, 2100);
    let group = w.picture(BLUE).contact_of(guns).unwrap();
    assert!(w.picture(BLUE).contact(group).unwrap().is_group());
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
    let mut fired = false;
    for _ in 0..600 {
        w.step();
        fired |= w.unit(guns).fire_target == Some(line);
        if w.picture(BLUE).block_of(guns).is_some() {
            break;
        }
    }
    assert!(fired, "the battery opened fire");
    let block = w.picture(BLUE).block_of(guns).expect("told apart once it fired on the line");
    assert_eq!(w.picture(BLUE).contact(block).unwrap().from, Some(group));
    assert!(w.unit(guns).pos.distance(w.unit(line).pos) > Fx::from_int(800), "still far off");
}

/// Red stands 3700 m off, out of sight: Blue knows it only from its briefing.
const BRIEFING: &str = r#"[
    (units: ["Left", "Right"], pos: (x: 2000, y: 300), error: 400, age: 2400, by: "scouts",
     type: "hussars", men: (1000, 1500)),
    (units: ["Far"], pos: (x: 3400, y: 250), error: 600, by: "a deserter"),
]"#;

#[test]
fn the_briefing_is_groups_from_the_start_in_every_picture() {
    let mut w = field(ERA, BRIEFING, 200);
    let hussars = w.era.unit_type_id("hussars").unwrap();
    let general = w.picture(BLUE);
    assert_eq!(live(&w).len(), 2, "out of sight: only the reports");
    let first = general.contact_of(unit_named(&w, "Left")).unwrap();
    let c = general.contact(first).unwrap();
    assert_eq!(c.source, Source::Briefing);
    assert_eq!(c.kind, hussars, "taken for what the scouts said");
    assert_eq!(c.pos, Vec2::from_int(2000, 300));
    assert_eq!(c.error, Fx::from_int(400));
    assert_eq!((c.men_low, c.men_high), (1000, 1500));
    assert_eq!(c.facing, Vec2::ZERO, "a report doesn't say which way they face");
    assert_eq!(c.age_at(0), 2400);
    assert!(c.blocks.is_some_and(|(low, high)| low <= 2 && 2 <= high && low < high));

    let wing = w.leaders.iter().find(|l| l.side == BLUE).unwrap().id;
    let commander = w.picture_of(Post::Leader(wing));
    assert_eq!(commander.contacts.len(), general.contacts.len(), "his commanders know what he does");
    assert_eq!(commander.contact(first).unwrap().pos, c.pos);

    let info = w.info(BLUE);
    assert_eq!(info.briefing.len(), 2);
    let b = &info.briefing[0];
    assert_eq!((b.contact, b.by.as_str(), b.age, b.men), (first, "scouts", 2400, Some([1000, 1500])));
    assert_eq!(b.kind, hussars.0);
    assert!(info.briefing[1].men.is_none(), "the deserter gave no numbers");
    assert!(w.info(RED).briefing.is_empty());

    assert_eq!(attack(&mut w, first), Err(CommandError::NotResolved));

    // Ready at once: the reports are there at the first tick, and after.
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
    for tick in 0..30 {
        assert_eq!(live(&w).len(), 2, "tick {tick}");
        w.step();
    }
    let view = w.perceive(BLUE);
    let seen = view.enemies.iter().find(|e| e.id == first).unwrap();
    assert_eq!((seen.source, seen.before, seen.blocks.is_some()), (Source::Briefing, 2400, true));
    assert!(!seen.lost);
    assert_eq!(w.info(BLUE).briefing[0].age, 2400, "the briefing stays as it was given");
}

#[test]
fn a_report_gives_way_to_what_is_seen() {
    let mut w = field(FOG, BRIEFING, 200);
    let left = unit_named(&w, "Left");
    let report = w.picture(BLUE).contact_of(left).unwrap();
    teleport(&mut w, left, 1900, 2700);
    let picture = w.picture(BLUE);
    let block = picture.contact_of(left).unwrap();
    let c = picture.contact(block).unwrap();
    assert_eq!((c.from, c.source), (Some(report), Source::Report), "Blue's line saw it, and told the camp");
    assert_eq!(c.kind, w.unit(left).kind, "close up, it is plainly line infantry");
    assert_eq!(picture.units_of(report), &[unit_named(&w, "Right")]);
    assert_eq!(picture.contact(report).unwrap().source, Source::Briefing, "Right is known only from the report");
}

#[test]
fn reports_must_name_enemy_blocks_and_make_sense() {
    let problems = |intel: &str| try_field(ERA, intel, 200).expect_err("refused");
    let e = problems(r#"[(units: ["Nobody"], pos: (x: 1, y: 1), error: 1)]"#);
    assert!(e.contains("Blue / intel 1: no block is called Nobody"), "{e}");
    let e = problems(r#"[(units: ["Line"], pos: (x: 1, y: 1), error: 1)]"#);
    assert!(e.contains("Line is one of its own blocks"), "{e}");
    let e = problems(r#"[(units: [], pos: (x: 1, y: 1), error: 1)]"#);
    assert!(e.contains("name the enemy blocks it is about"), "{e}");
    let e =
        problems(r#"[(units: ["Far"], pos: (x: 1, y: 1), error: 1), (units: ["Far"], pos: (x: 1, y: 1), error: 1)]"#);
    assert!(e.contains("Blue / intel 2: Far is in an earlier report"), "{e}");
    let e = problems(r#"[(units: ["Far"], pos: (x: 9000, y: 1), error: -1, type: "dragoons", men: (9, 1))]"#);
    for why in ["off the map", "error can't be negative", "unknown block type dragoons", "men must run low to high"] {
        assert!(e.contains(why), "{why}: {e}");
    }
    let e = try_field("rules: (intel: (resolve: 2)),", "[]", 200).expect_err("refused");
    assert!(e.contains("resolve must be in 0..1"), "{e}");
}
