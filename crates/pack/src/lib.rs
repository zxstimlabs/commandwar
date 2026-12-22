//! # cw-pack: War Packs
//!
//! A War Pack is a folder of content: rules, block types, maps, scenarios, art. It
//! can be an era, a battle or anything else, and it can build on other packs.
//!
//! This crate finds packs, orders them by dependency and merges their files into
//! one set of named sections. It knows nothing about what a section means: each
//! engine reads, compiles and validates the sections it owns. It reads no files
//! itself either (except through [`read_dir`], for hosts with a file system), so
//! it works the same in the browser, the CLI and a desktop build.
//!
//! ## Layout
//!
//! ```text
//! packs/<id>/pack.ron     the manifest
//! packs/<id>/*.ron        content files listed in the manifest
//! packs/<id>/hooks.wasm   the pack's hooks, if the manifest names them
//! ```
//!
//! Files reach a library as text, keyed by path, so a front-end can pass them as
//! one JSON object. A binary file (a `.wasm` module) travels as base64 text: see
//! [`encode_binary`].
//!
//! Each content file is one unnamed struct whose fields are sections:
//!
//! ```ron
//! (
//!     weapons: { "pilum": ( .. ) },
//!     scenarios: { "the_brook": ( .. ) },
//! )
//! ```
//!
//! ## Merging
//!
//! A pack's files merge in the order its manifest lists them, after the packs it
//! depends on. A later value overrides an earlier one by key: maps and structs
//! merge key by key, all the way down; any other value (a number, a list, an enum
//! variant) is replaced whole. So a pack lists only what it changes:
//!
//! ```ron
//! ( blocks: { "guard_infantry": (morale: 0.95) } )
//! ```

mod tree;

use std::collections::BTreeMap;
use std::fmt;

pub use tree::{Node, SyntaxError, parse};

/// Something wrong with a pack, its manifest or one of its files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackError(pub String);

impl fmt::Display for PackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PackError {}

fn syntax(path: &str, src: &str, e: &SyntaxError) -> PackError {
    let (line, col) = e.line_col(src);
    PackError(format!("{path}:{line}:{col}: {}", e.message))
}

/// A pack's `pack.ron`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Must match the pack's folder name.
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    /// An SPDX licence identifier, such as `CC-BY-SA-4.0`.
    pub license: String,
    /// Packs this one builds on. They load first, in this order.
    pub depends: Vec<String>,
    /// Content files, relative to the pack's folder, in the order they merge.
    pub files: Vec<String>,
    /// Not balanced or finished yet; front-ends may list it separately.
    pub experimental: bool,
    /// The pack's hooks: a WebAssembly module, relative to the pack's folder.
    /// Empty if it has none.
    pub hooks: String,
}

impl Manifest {
    fn read(path: &str, src: &str) -> Result<Manifest, PackError> {
        let node = parse(src).map_err(|e| syntax(path, src, &e))?;
        if !matches!(node, Node::Struct { .. }) {
            return Err(PackError(format!("{path}: a manifest is a struct: ( id: .., name: .., .. )")));
        }
        let text = |field: &str, required: bool| -> Result<String, PackError> {
            match node.field(field) {
                Some(v) => v.as_str().ok_or_else(|| PackError(format!("{path}: `{field}` must be a string"))),
                None if required => Err(PackError(format!("{path}: `{field}` is missing"))),
                None => Ok(String::new()),
            }
        };
        let list = |field: &str| -> Result<Vec<String>, PackError> {
            let Some(v) = node.field(field) else { return Ok(Vec::new()) };
            let items = v.as_list().ok_or_else(|| PackError(format!("{path}: `{field}` must be a list")))?;
            items
                .iter()
                .map(|s| s.as_str().ok_or_else(|| PackError(format!("{path}: `{field}` must list strings"))))
                .collect()
        };
        let experimental = match node.field("experimental") {
            None => false,
            Some(v) => v.as_bool().ok_or_else(|| PackError(format!("{path}: `experimental` must be true or false")))?,
        };
        for (field, _) in match &node {
            Node::Struct { fields, .. } => fields.as_slice(),
            _ => &[],
        } {
            const KNOWN: [&str; 10] = [
                "id",
                "name",
                "version",
                "description",
                "authors",
                "license",
                "depends",
                "files",
                "experimental",
                "hooks",
            ];
            if !KNOWN.contains(&field.as_str()) {
                return Err(PackError(format!("{path}: unknown field `{field}`")));
            }
        }
        Ok(Manifest {
            id: text("id", true)?,
            name: text("name", true)?,
            version: text("version", true)?,
            description: text("description", false)?,
            authors: list("authors")?,
            license: text("license", true)?,
            depends: list("depends")?,
            files: list("files")?,
            experimental,
            hooks: text("hooks", false)?,
        })
    }
}

#[derive(Clone, Debug)]
struct Pack {
    manifest: Manifest,
    /// The pack's own files, merged (no dependencies).
    own: Node,
    /// Its hooks module, if it has one.
    hooks: Option<Vec<u8>>,
}

impl Pack {
    /// The pack in folder `dir`, whose manifest is at `path`; every problem in
    /// its files if it has any.
    fn read(dir: &str, path: &str, src: &str, files: &BTreeMap<String, String>) -> Result<Pack, Vec<PackError>> {
        let manifest = Manifest::read(path, src).map_err(|e| vec![e])?;
        if manifest.id != dir {
            return Err(vec![PackError(format!(
                "{path}: id \"{}\" must match the folder name \"{dir}\"",
                manifest.id
            ))]);
        }
        let mut own = Node::Struct { name: None, fields: Vec::new() };
        let mut problems = Vec::new();
        for file in &manifest.files {
            let file_path = format!("{dir}/{file}");
            let Some(src) = files.get(&file_path) else {
                problems.push(PackError(format!("{path}: lists {file}, which does not exist")));
                continue;
            };
            match parse(src) {
                Ok(node @ Node::Struct { name: None, .. }) => own.merge(node),
                Ok(_) => {
                    problems.push(PackError(format!("{file_path}: a content file is a struct of sections: ( .. )")))
                }
                Err(e) => problems.push(syntax(&file_path, src, &e)),
            }
        }
        let mut hooks = None;
        if !manifest.hooks.is_empty() {
            let file_path = format!("{dir}/{}", manifest.hooks);
            match files.get(&file_path) {
                _ if !manifest.hooks.ends_with(".wasm") => {
                    problems.push(PackError(format!("{path}: hooks must name a WebAssembly module (.wasm)")))
                }
                None => problems.push(PackError(format!("{path}: hooks {}, which does not exist", manifest.hooks))),
                Some(text) => match decode_binary(text) {
                    Some(bytes) => hooks = Some(bytes),
                    None => {
                        problems.push(PackError(format!("{file_path}: a binary file must reach the library as base64")))
                    }
                },
            }
        }
        if problems.is_empty() { Ok(Pack { manifest, own, hooks }) } else { Err(problems) }
    }
}

/// Every pack available, read and checked, ready to resolve.
#[derive(Clone, Debug, Default)]
pub struct Library {
    packs: BTreeMap<String, Pack>,
}

impl Library {
    /// Builds a library from file contents keyed by path relative to the packs
    /// folder, with `/` separators: `"roman/pack.ron"`, `"roman/rules.ron"`. Files
    /// a manifest does not list (art, notes) are ignored. Fails if any pack has a
    /// problem, listing them all, one per line.
    pub fn new(files: &BTreeMap<String, String>) -> Result<Library, PackError> {
        let (library, problems) = Library::load(files);
        if problems.is_empty() {
            Ok(library)
        } else {
            Err(PackError(problems.into_iter().map(|e| e.0).collect::<Vec<_>>().join("\n")))
        }
    }

    /// Like [`Library::new`], but keeps every pack that reads cleanly and lists
    /// what is wrong with the others: a broken manifest or file, or packs it
    /// builds on that are missing, broken, or depend on it in turn. For tools
    /// that check packs.
    pub fn load(files: &BTreeMap<String, String>) -> (Library, Vec<PackError>) {
        let mut packs = BTreeMap::new();
        let mut problems = Vec::new();
        let mut ok: BTreeMap<String, bool> = BTreeMap::new();
        for (path, src) in files {
            let Some((dir, "pack.ron")) = path.split_once('/') else { continue };
            if dir.contains('/') {
                continue;
            }
            match Pack::read(dir, path, src, files) {
                Ok(pack) => {
                    packs.insert(dir.to_string(), pack);
                }
                Err(e) => {
                    problems.extend(e);
                    ok.insert(dir.to_string(), false);
                }
            }
        }
        let mut library = Library { packs };
        // A pack is only as good as the packs it builds on.
        fn check(
            lib: &Library,
            id: &str,
            visiting: &mut Vec<String>,
            ok: &mut BTreeMap<String, bool>,
            problems: &mut Vec<PackError>,
        ) -> bool {
            if let Some(&known) = ok.get(id) {
                return known;
            }
            visiting.push(id.to_string());
            let mut good = true;
            for dep in &lib.packs[id].manifest.depends {
                let problem = if visiting.iter().any(|v| v == dep) {
                    Some(format!(
                        "depends on {dep}, which depends on {id} in turn: packs can't depend on each other in a circle"
                    ))
                } else if !lib.packs.contains_key(dep) && !ok.contains_key(dep) {
                    Some(format!("depends on {dep}, which is not installed"))
                } else if !check(lib, dep, visiting, ok, problems) {
                    Some(format!("depends on {dep}, which has problems"))
                } else {
                    None
                };
                if let Some(p) = problem {
                    problems.push(PackError(format!("{id}/pack.ron: {p}")));
                    good = false;
                }
            }
            visiting.pop();
            ok.insert(id.to_string(), good);
            good
        }
        let ids: Vec<String> = library.packs.keys().cloned().collect();
        for id in &ids {
            check(&library, id, &mut Vec::new(), &mut ok, &mut problems);
        }
        library.packs.retain(|id, _| ok.get(id) == Some(&true));
        (library, problems)
    }

    /// Every pack's manifest, by id.
    pub fn manifests(&self) -> impl Iterator<Item = &Manifest> {
        self.packs.values().map(|p| &p.manifest)
    }

    pub fn manifest(&self, id: &str) -> Option<&Manifest> {
        self.packs.get(id).map(|p| &p.manifest)
    }

    /// A pack's own content, without what it builds on.
    pub fn own(&self, id: &str) -> Option<Content> {
        self.packs.get(id).map(|p| Content {
            root: p.own.clone(),
            packs: vec![id.to_string()],
            hooks: p.hooks.iter().map(|h| (id.to_string(), h.clone())).collect(),
        })
    }

    /// Packs whose own content defines `key` in the map section `section`, such as
    /// the pack that holds a scenario.
    pub fn defining(&self, section: &str, key: &str) -> Vec<&str> {
        self.packs
            .iter()
            .filter(|(_, p)| match p.own.field(section) {
                Some(Node::Map(entries)) => entries.iter().any(|(k, _)| k.key_text() == key),
                _ => false,
            })
            .map(|(id, _)| id.as_str())
            .collect()
    }

    /// A pack merged over everything it depends on.
    pub fn resolve(&self, id: &str) -> Result<Content, PackError> {
        let order = self.order(id)?;
        let mut root = Node::Struct { name: None, fields: Vec::new() };
        let mut hooks = Vec::new();
        for pack in &order {
            root.merge(self.packs[pack].own.clone());
            if let Some(h) = &self.packs[pack].hooks {
                hooks.push((pack.clone(), h.clone()));
            }
        }
        Ok(Content { root, packs: order, hooks })
    }

    /// `id` and its dependencies, dependencies first, each once.
    fn order(&self, id: &str) -> Result<Vec<String>, PackError> {
        fn visit(lib: &Library, id: &str, path: &mut Vec<String>, out: &mut Vec<String>) -> Result<(), PackError> {
            if out.iter().any(|d| d == id) {
                return Ok(());
            }
            if path.iter().any(|d| d == id) {
                path.push(id.to_string());
                return Err(PackError(format!("packs depend on each other in a circle: {}", path.join(" → "))));
            }
            let pack = lib.packs.get(id).ok_or_else(|| match path.last() {
                Some(parent) => PackError(format!("{parent} depends on {id}, which is not installed")),
                None => PackError(format!("no pack named {id}")),
            })?;
            path.push(id.to_string());
            for dep in &pack.manifest.depends {
                visit(lib, dep, path, out)?;
            }
            path.pop();
            out.push(id.to_string());
            Ok(())
        }
        let mut out = Vec::new();
        visit(self, id, &mut Vec::new(), &mut out)?;
        Ok(out)
    }
}

/// The merged content of one or more packs.
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    root: Node,
    /// The packs merged, in order.
    pub packs: Vec<String>,
    /// The hooks modules of those packs that have one, by pack, in the same
    /// order. Unlike sections they don't merge: each pack's hooks run.
    pub hooks: Vec<(String, Vec<u8>)>,
}

impl Content {
    pub fn section(&self, name: &str) -> Option<&Node> {
        self.root.field(name)
    }

    /// A section as RON text, for an engine to read with its own types.
    pub fn section_ron(&self, name: &str) -> Option<String> {
        self.section(name).map(Node::to_ron)
    }

    /// A section as JSON, for front-ends.
    pub fn section_json(&self, name: &str) -> Option<String> {
        self.section(name).map(Node::to_json)
    }

    /// The keys of a map section, in order.
    pub fn keys(&self, section: &str) -> Vec<String> {
        match self.section(section) {
            Some(Node::Map(entries)) => entries.iter().map(|(k, _)| k.key_text()).collect(),
            _ => Vec::new(),
        }
    }

    /// One entry of a map section as RON text.
    pub fn entry_ron(&self, section: &str, key: &str) -> Option<String> {
        match self.section(section) {
            Some(Node::Map(entries)) => entries.iter().find(|(k, _)| k.key_text() == key).map(|(_, v)| v.to_ron()),
            _ => None,
        }
    }

    /// Everything, as one RON document.
    pub fn to_ron(&self) -> String {
        self.root.to_ron()
    }
}

/// Reads every file under `root` that a library can use, keyed as
/// [`Library::new`] expects: RON files as text, WebAssembly modules as base64.
/// For hosts with a file system.
pub fn read_dir(root: &std::path::Path) -> Result<BTreeMap<String, String>, PackError> {
    fn walk(
        root: &std::path::Path,
        dir: &std::path::Path,
        out: &mut BTreeMap<String, String>,
    ) -> Result<(), PackError> {
        let entries = std::fs::read_dir(dir).map_err(|e| PackError(format!("{}: {e}", dir.display())))?;
        let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                walk(root, &path, out)?;
            } else if let Some(ext @ ("ron" | "wasm")) = path.extension().and_then(|e| e.to_str()) {
                let rel = path.strip_prefix(root).map_err(|e| PackError(e.to_string()))?;
                let key = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                let failed = |e: std::io::Error| PackError(format!("{}: {e}", path.display()));
                let text = match ext {
                    "ron" => std::fs::read_to_string(&path).map_err(failed)?,
                    _ => encode_binary(&std::fs::read(&path).map_err(failed)?),
                };
                out.insert(key, text);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// A binary pack file as the text a library takes: standard base64, padded.
pub fn encode_binary(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { BASE64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// The bytes [`encode_binary`] made, or `None` if `text` isn't base64.
/// Whitespace is ignored.
pub fn decode_binary(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !digits.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(digits.len() / 4 * 3);
    for (q, quad) in digits.chunks(4).enumerate() {
        let pad = quad.iter().rev().take_while(|&&b| b == b'=').count();
        if pad > 2 || (pad > 0 && q + 1 != digits.len() / 4) {
            return None;
        }
        let mut n = 0u32;
        for &b in &quad[..4 - pad] {
            n = n << 6 | BASE64.iter().position(|&c| c == b)? as u32;
        }
        n <<= 6 * pad as u32;
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter().map(|(p, s)| (p.to_string(), s.to_string())).collect()
    }

    fn manifest(id: &str, depends: &[&str], files: &[&str]) -> String {
        let q = |v: &[&str]| v.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ");
        format!(
            r#"(id: "{id}", name: "{id}", version: "0.1.0", license: "CC-BY-SA-4.0", depends: [{}], files: [{}])"#,
            q(depends),
            q(files)
        )
    }

    #[test]
    fn packs_build_on_each_other_in_order() {
        let era = manifest("era", &[], &["rules.ron", "units.ron"]);
        let battle = manifest("battle", &["era"], &["battle.ron"]);
        let lib = Library::new(&files(&[
            ("era/pack.ron", &era),
            ("era/rules.ron", "(rules: (killed: 0.25, morale: (rout: 0.25, rally: 0.5)))"),
            ("era/units.ron", r#"(units: {"line": (men: 600, morale: 0.75), "guard": (men: 500, morale: 0.9)})"#),
            ("battle/pack.ron", &battle),
            (
                "battle/battle.ron",
                r#"(rules: (morale: (rout: 0.2)), units: {"guard": (morale: 0.95)}, scenarios: {"field": (name: "A field")})"#,
            ),
            ("battle/notes.txt.ron", "this is not listed, so never read: ((("),
        ]))
        .unwrap();
        let content = lib.resolve("battle").unwrap();
        assert_eq!(content.packs, ["era", "battle"]);
        assert_eq!(content.section_ron("rules").unwrap(), "(killed: 0.25, morale: (rout: 0.2, rally: 0.5))");
        assert_eq!(content.entry_ron("units", "guard").unwrap(), "(men: 500, morale: 0.95)");
        assert_eq!(content.keys("units"), ["line", "guard"]);
        assert_eq!(lib.defining("scenarios", "field"), ["battle"]);
        assert_eq!(lib.own("battle").unwrap().keys("units"), ["guard"]);
        assert!(content.section_json("units").unwrap().contains(r#""guard":{"men":500,"morale":0.95}"#));
    }

    #[test]
    fn explains_what_is_wrong() {
        let err = |list: &[(&str, &str)]| Library::new(&files(list)).unwrap_err().0;
        let a = manifest("a", &["b"], &[]);
        let b = manifest("b", &["a"], &[]);
        assert!(err(&[("a/pack.ron", &a), ("b/pack.ron", &b)]).contains("circle"));
        assert!(err(&[("a/pack.ron", &a)]).contains("depends on b, which is not installed"));
        assert!(err(&[("x/pack.ron", &manifest("a", &[], &[]))]).contains("must match the folder name"));
        let c = manifest("c", &[], &["missing.ron"]);
        assert!(err(&[("c/pack.ron", &c)]).contains("lists missing.ron, which does not exist"));
        let d = manifest("d", &[], &["bad.ron"]);
        assert_eq!(
            err(&[("d/pack.ron", &d), ("d/bad.ron", "(\n  a: [1,\n)")]),
            "d/bad.ron:3:1: expected a value, found `)`"
        );
        assert!(
            err(&[("e/pack.ron", r#"(id: "e", name: "e", version: "1", license: "x", colour: 1)"#)])
                .contains("unknown field `colour`")
        );
        assert!(Library::default().resolve("nothing").unwrap_err().0.contains("no pack named nothing"));
    }

    #[test]
    fn binary_files_travel_as_base64() {
        for bytes in [&b""[..], b"\0", b"as", b"asm", b"\0asm\x01\0\0\0", &[255, 254, 253, 0, 1]] {
            assert_eq!(decode_binary(&encode_binary(bytes)).as_deref(), Some(bytes));
        }
        assert_eq!(encode_binary(b"\0asm"), "AGFzbQ==");
        assert_eq!(decode_binary("AGFz\nbQ==").unwrap(), b"\0asm");
        for bad in ["AGFzbQ=", "AG=zbQ==", "AGFz!Q==", "A==="] {
            assert_eq!(decode_binary(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_pack_carries_its_hooks_and_each_pack_keeps_its_own() {
        let hooked = |id: &str, depends: &[&str]| {
            manifest(id, depends, &[]).replace("files: [])", r#"files: [], hooks: "hooks.wasm")"#)
        };
        let (era, battle) = (hooked("era", &[]), hooked("battle", &["era"]));
        let lib = Library::new(&files(&[
            ("era/pack.ron", &era),
            ("era/hooks.wasm", &encode_binary(b"\0asm era")),
            ("battle/pack.ron", &battle),
            ("battle/hooks.wasm", &encode_binary(b"\0asm battle")),
        ]))
        .unwrap();
        let content = lib.resolve("battle").unwrap();
        assert_eq!(content.hooks, [("era".into(), b"\0asm era".to_vec()), ("battle".into(), b"\0asm battle".to_vec())]);
        assert_eq!(lib.own("battle").unwrap().hooks.len(), 1);
        let err = |list: &[(&str, &str)]| Library::new(&files(list)).unwrap_err().0;
        assert!(err(&[("era/pack.ron", &era)]).contains("hooks hooks.wasm, which does not exist"));
        assert!(err(&[("era/pack.ron", &era), ("era/hooks.wasm", "\0asm")]).contains("as base64"));
        let ron = era.replace("hooks.wasm", "hooks.ron");
        assert!(err(&[("era/pack.ron", &ron), ("era/hooks.ron", "()")]).contains("WebAssembly module (.wasm)"));
    }

    #[test]
    fn loading_keeps_good_packs_and_lists_every_problem() {
        let good = manifest("good", &[], &["a.ron"]);
        let broken = manifest("broken", &[], &["a.ron", "b.ron"]);
        let child = manifest("child", &["broken"], &[]);
        let orphan = manifest("orphan", &["gone"], &[]);
        let (lib, problems) = Library::load(&files(&[
            ("good/pack.ron", &good),
            ("good/a.ron", "(units: {})"),
            ("broken/pack.ron", &broken),
            ("broken/a.ron", "(units: {"),
            ("broken/b.ron", "[1]"),
            ("child/pack.ron", &child),
            ("orphan/pack.ron", &orphan),
        ]));
        assert_eq!(lib.manifests().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["good"]);
        let problems: Vec<&str> = problems.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(problems.len(), 4, "{problems:#?}");
        for wanted in [
            "broken/a.ron:1:",
            "broken/b.ron: a content file is a struct",
            "child/pack.ron: depends on broken, which has problems",
            "orphan/pack.ron: depends on gone, which is not installed",
        ] {
            assert!(problems.iter().any(|p| p.starts_with(wanted)), "no {wanted} in {problems:#?}");
        }
    }
}
