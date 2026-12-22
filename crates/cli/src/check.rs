//! `cw-cli --check`: checks War Packs the way an author needs.
//!
//! - Every problem at once, each with the file it is in. The engines and the
//!   pack loader find them; this names the file.
//! - Warnings for block types, weapons, formations and terrain that no scenario
//!   uses, and for blocks of one side that overlap where a battle starts.
//! - The art each scenario names: every image must be in its own pack's `art/`
//!   folder or in that of the pack `art.table.assets_from` names, the pack's own
//!   file first, as the web looks.
//! - One battle in every scenario, AI against AI, twice: it must end, every AI
//!   command must be accepted, and both runs must agree.
//!
//! This is host tooling: it reads files and knows where the web looks for art.
//! The engines never see art.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use cw_game::{BattleEntry, battles, trial};
use cw_pack::{Content, Library, Node, parse};
use warsim::{Era, Problem, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Error,
    Warning,
}

/// One thing the check found.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub level: Level,
    /// The file at fault, under the packs folder: `napoleonic/blocks.ron`.
    pub file: String,
    pub message: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = match self.level {
            Level::Error => "error",
            Level::Warning => "warning",
        };
        write!(f, "{level}: {}: {}", self.file, self.message)
    }
}

/// The images the web can load from a pack's `art/` folder.
const WEB_IMAGES: [&str; 3] = ["jpg", "png", "webp"];
/// What counts as an image name in an `art` section.
const IMAGES: [&str; 6] = ["jpg", "jpeg", "png", "webp", "gif", "svg"];

/// Checks the packs in `files` (their RON files, as `cw_pack::read_dir` reads
/// them). `art` holds the path of every file in a pack's `art/` folder, such as
/// `zama/art/battle.jpg`. With `fight`, it also fights a battle in each scenario.
pub fn check(files: &BTreeMap<String, String>, art: &BTreeSet<String>, fight: bool) -> Vec<Finding> {
    let mut out = Vec::new();
    let (library, problems) = Library::load(files);
    for e in problems {
        let (file, message) = e.0.split_once(": ").unwrap_or(("packs", &e.0));
        out.push(Finding { level: Level::Error, file: file.into(), message: message.into() });
    }
    let mut report = Reporter { files, library: &library, seen: BTreeMap::new() };

    // Eras, dependencies first, so a problem is reported where it first appears.
    let mut packs: Vec<(String, Content)> =
        library.manifests().filter_map(|m| library.resolve(&m.id).ok().map(|c| (m.id.clone(), c))).collect();
    packs.sort_by_key(|(id, c)| (c.packs.len(), id.clone()));
    for (id, content) in &packs {
        if content.section("blocks").is_some()
            && let Err(e) = Era::load(|s| content.section_ron(s))
        {
            for p in &e.0 {
                report.problem(&mut out, id, content, p);
            }
        }
    }

    // Scenarios.
    let mut loaded: Vec<(BattleEntry, Content, World)> = Vec::new();
    let mut broken: BTreeSet<String> = BTreeSet::new();
    for b in battles(&library) {
        let Ok(content) = library.resolve(&b.pack) else { continue };
        match World::load_with_hooks(|s| content.section_ron(s), &content.hooks, &b.id, 1) {
            Ok(world) => loaded.push((b, content, world)),
            Err(e) => {
                for p in &e.0 {
                    report.problem(&mut out, &b.pack, &content, p);
                }
                broken.extend(content.packs.iter().cloned());
            }
        }
    }

    unused(&mut out, &report, &packs, &loaded, &broken);
    check_art(&mut out, &report, &loaded, art);
    overlapping(&mut out, &report, &loaded);

    if fight {
        for (b, content, _) in &loaded {
            if let Err(e) = trial(&library, &b.id, 1) {
                let file = report.locate(content, "scenarios", Some(&b.id));
                out.push(Finding { level: Level::Error, file, message: e });
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Warns about blocks of one side that overlap where the battle starts (by more
/// than a metre, which the engine lets be). They ease apart once it begins, but
/// that is surely not where the author meant them.
fn overlapping(out: &mut Vec<Finding>, report: &Reporter, loaded: &[(BattleEntry, Content, World)]) {
    for (b, content, w) in loaded {
        let file = report.locate(content, "scenarios", Some(&b.id));
        for (k, a) in w.units.iter().enumerate() {
            for c in w.units[k + 1..].iter().filter(|c| c.side == a.side) {
                let gap = w.footprint(a.id).gap(&w.footprint(c.id)).to_f64();
                if gap < -1.0 {
                    let message = format!(
                        "scenarios.{}: {} and {} overlap by {:.0} m where the battle starts",
                        b.id, a.name, c.name, -gap
                    );
                    out.push(Finding { level: Level::Warning, file: file.clone(), message });
                }
            }
        }
    }
}

/// Reports problems against the file they are in, each once.
struct Reporter<'a> {
    files: &'a BTreeMap<String, String>,
    library: &'a Library,
    /// Problems already reported, by the pack they were reported in.
    seen: BTreeMap<String, BTreeSet<String>>,
}

impl Reporter<'_> {
    /// Reports `p`, found in pack `pack`, unless it was reported in a pack this
    /// one builds on.
    fn problem(&mut self, out: &mut Vec<Finding>, pack: &str, content: &Content, p: &Problem) {
        let text = p.to_string();
        if content.packs.iter().any(|d| self.seen.get(d).is_some_and(|s| s.contains(&text))) {
            return;
        }
        let file = self.locate(content, &p.section, p.key.as_deref());
        out.push(Finding { level: Level::Error, file, message: text.clone() });
        self.seen.entry(pack.to_string()).or_default().insert(text);
    }

    /// The last file in `content`'s packs that sets entry `key` of `section`, or
    /// the section itself when there is no key (or it is a path, such as
    /// `command.links`).
    fn locate(&self, content: &Content, section: &str, key: Option<&str>) -> String {
        for pack in content.packs.iter().rev() {
            let Some(m) = self.library.manifest(pack) else { continue };
            for file in m.files.iter().rev() {
                let path = format!("{pack}/{file}");
                let Some(node) = self.files.get(&path).and_then(|src| parse(src).ok()) else { continue };
                let Some(found) = node.field(section) else { continue };
                let sets_it = match (key, found) {
                    (Some(k), Node::Map(entries)) if !k.contains('.') => entries.iter().any(|(e, _)| e.key_text() == k),
                    _ => true,
                };
                if sets_it {
                    return path;
                }
            }
        }
        format!("{}/pack.ron", content.packs.last().map_or("packs", String::as_str))
    }
}

/// Warns about block types, weapons, formations and terrain that a pack defines
/// and none of the scenarios built on it uses. Packs with a scenario that didn't
/// load are skipped: what it uses is unknown.
fn unused(
    out: &mut Vec<Finding>,
    report: &Reporter,
    packs: &[(String, Content)],
    loaded: &[(BattleEntry, Content, World)],
    broken: &BTreeSet<String>,
) {
    for (id, content) in packs {
        let on_it: Vec<&World> = loaded.iter().filter(|(_, c, _)| c.packs.contains(id)).map(|(_, _, w)| w).collect();
        if on_it.is_empty() || broken.contains(id) {
            continue;
        }
        let mut used: BTreeSet<(&str, String)> = BTreeSet::new();
        for w in &on_it {
            let era = &w.era;
            for u in &w.units {
                let t = era.unit_type(u.kind);
                used.insert(("blocks", t.key.clone()));
                if let Some(wp) = t.weapon {
                    used.insert(("weapons", era.weapon_keys[usize::from(wp.0)].clone()));
                }
                for f in &t.formation_ids {
                    used.insert(("formations", era.formation(*f).key.clone()));
                }
            }
            for t in w.map.terrain.iter().collect::<BTreeSet<_>>() {
                used.insert(("terrain", era.terrain(*t).key.clone()));
            }
        }
        let Some(own) = report.library.own(id) else { continue };
        for section in ["blocks", "weapons", "formations", "terrain"] {
            for key in own.keys(section) {
                // Reported in the first pack that defines it, not in each that tunes it.
                let first = content.packs.iter().find(|p| report.library.defining(section, &key).contains(&p.as_str()));
                if first != Some(id) || used.contains(&(section, key.clone())) {
                    continue;
                }
                out.push(Finding {
                    level: Level::Warning,
                    file: report.locate(&own, section, Some(&key)),
                    message: format!("{section}.{key}: no scenario uses it"),
                });
            }
        }
    }
}

/// Checks the art of each pack that holds a scenario, as the web reads it.
fn check_art(
    out: &mut Vec<Finding>,
    report: &Reporter,
    loaded: &[(BattleEntry, Content, World)],
    art: &BTreeSet<String>,
) {
    let mut done = BTreeSet::new();
    for (b, content, world) in loaded {
        if !done.insert(&b.pack) {
            continue;
        }
        let Some(section) = content.section("art") else { continue };
        let file = report.locate(content, "art", None);
        let mut push = |level, message| out.push(Finding { level, file: file.clone(), message });
        let from = section.field("table").and_then(|t| t.field("assets_from")).and_then(Node::as_str);
        if let Some(from) = &from
            && report.library.manifest(from).is_none()
        {
            push(Level::Error, format!("art.table.assets_from: no pack named {from}"));
        }
        let mut leaves = Vec::new();
        walk(section, "art", &mut leaves);
        for (path, node) in leaves {
            if let Node::Map(entries) = node
                && path.ends_with(".troops")
            {
                for (k, _) in entries {
                    let key = k.key_text();
                    if world.era.unit_type_id(&key).is_none() {
                        push(Level::Warning, format!("{path}: no block type named {key}"));
                    }
                }
                continue;
            }
            let Some(name) = node.as_str() else { continue };
            let Some((_, ext)) = name.rsplit_once('.') else { continue };
            let ext = ext.to_ascii_lowercase();
            if !IMAGES.contains(&ext.as_str()) {
                continue;
            }
            let here = |pack: &str| art.contains(&format!("{pack}/art/{name}"));
            if !here(&b.pack) && !from.as_deref().is_some_and(here) {
                let places = match &from {
                    Some(f) if *f != b.pack => format!("{}/art/ or {f}/art/", b.pack),
                    _ => format!("{}/art/", b.pack),
                };
                push(Level::Error, format!("{path}: {name} is not in {places}"));
            } else if !WEB_IMAGES.contains(&ext.as_str()) {
                push(Level::Warning, format!("{path}: the web loads only .jpg, .png and .webp art"));
            }
        }
    }
}

/// Every value under `node`, with its path (`art.table.camp.lamp`), maps
/// included as well as their contents.
fn walk<'a>(node: &'a Node, path: &str, out: &mut Vec<(String, &'a Node)>) {
    match node {
        Node::Struct { fields, .. } => {
            for (name, v) in fields {
                walk(v, &format!("{path}.{name}"), out);
            }
        }
        Node::Map(entries) => {
            out.push((path.to_string(), node));
            for (k, v) in entries {
                walk(v, &format!("{path}.{}", k.key_text()), out);
            }
        }
        Node::List(items) => {
            for (i, v) in items.iter().enumerate() {
                walk(v, &format!("{path}[{i}]"), out);
            }
        }
        Node::Tuple { items, .. } => {
            for (i, v) in items.iter().enumerate() {
                walk(v, &format!("{path}.{i}"), out);
            }
        }
        Node::Atom(_) => out.push((path.to_string(), node)),
    }
}

/// Every file in a pack's `art/` folder under `root`, as `pack/art/name`.
pub fn art_files(root: &std::path::Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Ok(packs) = std::fs::read_dir(root) else { return out };
    for pack in packs.flatten() {
        let Ok(files) = std::fs::read_dir(pack.path().join("art")) else { continue };
        for f in files.flatten() {
            if f.path().is_file() {
                out.insert(format!("{}/art/{}", pack.file_name().to_string_lossy(), f.file_name().to_string_lossy()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packs_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs")
    }

    fn errors(findings: &[Finding]) -> Vec<String> {
        findings.iter().filter(|f| f.level == Level::Error).map(ToString::to_string).collect()
    }

    /// The packs in this repository pass. Their battles are fought by cw-game's
    /// own test, so this one skips them.
    #[test]
    fn the_packs_pass() {
        let root = packs_dir();
        let findings = check(&cw_pack::read_dir(&root).unwrap(), &art_files(&root), false);
        assert_eq!(errors(&findings), Vec::<String>::new());
    }

    /// A child of The Ridge, with its battle under a new name, and mistakes in
    /// three places: each is reported in its own file, all at once.
    #[test]
    fn mistakes_are_reported_in_their_files() {
        let root = packs_dir();
        let mut files = cw_pack::read_dir(&root).unwrap();
        let manifest = r#"(id: "faulty", name: "Faulty", version: "0.1.0", license: "CC-BY-SA-4.0",
            depends: ["the_ridge"], files: ["battle.ron", "blocks.ron", "art.ron"])"#;
        files.insert("faulty/pack.ron".into(), manifest.into());
        let battle = files["the_ridge/battle.ron"].replace(r#""the_ridge": ("#, r#""faulty_ridge": ("#);
        files.insert("faulty/battle.ron".into(), battle);
        files.insert(
            "faulty/blocks.ron".into(),
            r#"(blocks: { "line_infantry": (weapon: "muskett", armor: 1.5) })"#.into(),
        );
        files.insert("faulty/art.ron".into(), r#"(art: (table: (assets_from: "nowhere", map: "gone.jpg")))"#.into());
        files.insert("broken/pack.ron".into(), "(id: \"broken\",".into());
        let found = errors(&check(&files, &art_files(&root), false));
        for wanted in [
            "error: faulty/blocks.ron: blocks.line_infantry: unknown weapon muskett",
            "error: faulty/blocks.ron: blocks.line_infantry: armor must be in 0..1",
            "error: broken/pack.ron:1:",
        ] {
            assert!(found.iter().any(|f| f.starts_with(wanted)), "no {wanted} in {found:#?}");
        }
        // The era is broken, so the scenario (and its art) can't be checked yet.
        assert!(!found.iter().any(|f| f.contains("gone.jpg")), "{found:#?}");

        // With the era fixed, the art is checked, a spare weapon no block
        // carries is noticed, and so are two lines set down on top of each other.
        let musket = Library::load(&files).0.resolve("napoleonic").unwrap().entry_ron("weapons", "musket");
        files.insert("faulty/blocks.ron".into(), format!(r#"(weapons: {{ "spare_musket": {} }})"#, musket.unwrap()));
        let crowded = files["faulty/battle.ron"].replace(
            r#"(name: "2nd Line", command: "blue_left", type: "line_infantry", pos: (x: 1450, y: 2350)"#,
            r#"(name: "2nd Line", command: "blue_left", type: "line_infantry", pos: (x: 1150, y: 2350)"#,
        );
        files.insert("faulty/battle.ron".into(), crowded);
        let findings = check(&files, &art_files(&root), false);
        let found = errors(&findings);
        for wanted in [
            "error: faulty/art.ron: art.table.assets_from: no pack named nowhere",
            "error: faulty/art.ron: art.table.map: gone.jpg is not in faulty/art/ or nowhere/art/",
        ] {
            assert!(found.contains(&wanted.to_string()), "no {wanted} in {found:#?}");
        }
        let warnings: Vec<String> =
            findings.iter().filter(|f| f.level == Level::Warning).map(ToString::to_string).collect();
        assert_eq!(
            warnings,
            [
                "warning: faulty/battle.ron: scenarios.faulty_ridge: 1st Line and 2nd Line overlap by 20 m where the \
                 battle starts",
                "warning: faulty/blocks.ron: weapons.spare_musket: no scenario uses it",
            ]
        );
    }
}
