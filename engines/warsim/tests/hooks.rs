//! Hooks: a pack's own WebAssembly code, run by the engine. The hooks here are
//! written as WebAssembly text; a pack author would more likely compile Rust.

mod common;

use common::unit_named;
use cw_math::Fx;
use warsim::{Command, Event, SideId, World};

const BLUE: SideId = SideId(0);
const RED: SideId = SideId(1);

/// Blue's Guard with two lines, one near and one far; one Red line.
const FIELD: &str = r##"(
    blocks: { "guard_infantry": (tags: ["foot", "guard"]) },
    scenarios: {
        "hook_field": (
            name: "Hook field",
            era: "Napoleonic Wars",
            max_minutes: 60,
            map: (width: 8000, height: 4000, cell: 100),
            sides: [
                (
                    name: "Blue", color: "#2f5fb3", general: (x: 1000, y: 3900),
                    deploy_zone: (min: (x: 0, y: 2000), max: (x: 8000, y: 4000)),
                    units: [
                        (name: "Guard", type: "guard_infantry", pos: (x: 1000, y: 3000), facing: (x: 0, y: -1)),
                        (name: "Near", type: "line_infantry", pos: (x: 2000, y: 3000), facing: (x: 0, y: -1)),
                        (name: "Far", type: "line_infantry", pos: (x: 5000, y: 3000), facing: (x: 0, y: -1)),
                    ],
                ),
                (
                    name: "Red", color: "#b33a2f", general: (x: 7000, y: 100),
                    deploy_zone: (min: (x: 0, y: 0), max: (x: 8000, y: 2000)),
                    units: [(name: "Foe", type: "line_infantry", pos: (x: 7000, y: 1100), facing: (x: 0, y: -1))],
                ),
            ],
        ),
    },
)"##;

/// When the Guard routs, every other Blue block loses a quarter of its morale;
/// slot 0 counts the Guard's routs.
const GUARD_RECOILS: &str = r#"(module
  (import "cw" "blocks" (func $blocks (result i32)))
  (import "cw" "side" (func $side (param i32) (result i32)))
  (import "cw" "tagged" (func $tagged (param i32 i32 i32) (result i32)))
  (import "cw" "add_morale" (func $add_morale (param i32 i64)))
  (import "cw" "get" (func $get (param i32) (result i64)))
  (import "cw" "set" (func $set (param i32 i64)))
  (memory (export "memory") 1)
  (data (i32.const 0) "guard")
  (func (export "on_event") (param $event i32) (param $subject i32) (param $target i32)
    (local $b i32)
    (br_if 0 (i32.ne (local.get $event) (i32.const 0)))
    (br_if 0 (i32.eqz (call $tagged (local.get $subject) (i32.const 0) (i32.const 5))))
    (call $set (i32.const 0) (i64.add (call $get (i32.const 0)) (i64.const 1)))
    (block $done
      (loop $next
        (br_if $done (i32.ge_s (local.get $b) (call $blocks)))
        (if (i32.and (i32.eq (call $side (local.get $b)) (call $side (local.get $subject)))
                     (i32.ne (local.get $b) (local.get $subject)))
          (then (call $add_morale (local.get $b) (i64.const -1073741824))))
        (local.set $b (i32.add (local.get $b) (i32.const 1)))
        (br $next)))))"#;

/// Notes the time and the minute it is called for, in slots 0 and 1.
const CLOCK: &str = r#"(module
  (import "cw" "now" (func $now (result i32)))
  (import "cw" "set" (func $set (param i32 i64)))
  (func (export "on_minute") (param $minute i32)
    (call $set (i32.const 0) (i64.extend_i32_s (call $now)))
    (call $set (i32.const 1) (i64.extend_i32_s (local.get $minute)))))"#;

fn hooked(wat: &str) -> Result<World, String> {
    let manifest = common::ridge_pack("hooking")
        .replace(r#"files: ["hooking.ron"])"#, r#"files: ["hooking.ron"], hooks: "hooks.wasm")"#);
    let wasm = cw_pack::encode_binary(&wat::parse_str(wat).expect("valid WebAssembly text"));
    common::try_load(
        "hooking",
        "hook_field",
        &[("hooking/pack.ron", &manifest), ("hooking/hooking.ron", FIELD), ("hooking/hooks.wasm", &wasm)],
        1,
    )
}

fn start(w: &mut World) {
    w.update_spotting();
    w.apply(BLUE, &Command::Ready).unwrap();
    w.apply(RED, &Command::Ready).unwrap();
}

fn morale(w: &World, name: &str) -> Fx {
    w.unit(unit_named(w, name)).morale
}

#[test]
fn a_hook_reacts_to_a_rout_and_remembers_it() {
    let mut w = hooked(GUARD_RECOILS).expect("loads");
    start(&mut w);
    let guard = unit_named(&w, "Guard");
    w.units[guard.index()].morale = Fx::ratio(1, 100);
    let before = [morale(&w, "Near"), morale(&w, "Far"), morale(&w, "Foe")];
    w.step();
    assert_eq!(morale(&w, "Near"), before[0] - Fx::ratio(1, 4));
    assert_eq!(morale(&w, "Far"), before[1] - Fx::ratio(1, 4));
    assert_eq!(morale(&w, "Foe"), before[2], "Red is no friend of the Guard");
    assert_eq!(w.hooks[0].slots[0], 1, "one rout counted");
    assert!(!w.hooks[0].off);
}

#[test]
fn a_hook_runs_once_a_minute_and_keeps_only_its_slots() {
    let mut w = hooked(CLOCK).expect("loads");
    start(&mut w);
    for _ in 0..130 {
        w.step();
    }
    assert_eq!(w.hooks[0].slots[..2], [120, 2]);
}

#[test]
fn the_same_battle_with_hooks_comes_out_the_same() {
    let run = |mut w: World| {
        for _ in 0..200 {
            w.step();
        }
        w.checksum()
    };
    let mut w = hooked(GUARD_RECOILS).unwrap();
    start(&mut w);
    let guard = unit_named(&w, "Guard");
    w.units[guard.index()].morale = Fx::ratio(1, 100);
    assert_eq!(run(w.clone()), run(w.clone()));
    let mut changed = w.clone();
    changed.hooks[0].slots[5] = 1;
    assert_ne!(run(w), run(changed), "the slots are part of the battle");
}

/// A hook that fails is undone and switched off; the battle goes on.
#[test]
fn a_hook_that_fails_is_switched_off_and_undone() {
    let failing = |body: &str| {
        let mut w = hooked(&format!(
            r#"(module
              (import "cw" "add_morale" (func $add_morale (param i32 i64)))
              (import "cw" "men" (func $men (param i32) (result i32)))
              (func (export "on_minute") (param i32)
                (call $add_morale (i32.const 0) (i64.const -4294967296))
                {body}))"#
        ))
        .expect("loads");
        start(&mut w);
        let before = morale(&w, "Guard");
        let mut stopped = Vec::new();
        for _ in 0..130 {
            stopped.extend(w.step().into_iter().filter(|e| matches!(e, Event::HookStopped { .. })));
        }
        assert_eq!(stopped.len(), 1, "stopped once: {stopped:?}");
        assert!(w.hooks[0].off);
        assert!(morale(&w, "Guard") > before - Fx::ratio(1, 10), "its effects undone");
        w.hooks[0].why.clone().unwrap()
    };
    assert!(failing("(loop $forever (br $forever))").contains("budget"));
    assert!(failing("(drop (call $men (i32.const 99)))").contains("block 99"));
    assert!(failing("unreachable").contains("unreachable"));
}

#[test]
fn packs_are_told_what_is_wrong_with_their_hooks() {
    let wrong = |wat: &str| hooked(wat).map(|_| ()).unwrap_err();
    let minute = r#"(func (export "on_minute") (param i32))"#;
    for (wat, says) in [
        ("(module (func (export \"on_minute\") (param i32) (drop (f32.const 1.5))))".to_string(), "floating point"),
        (format!("(module (import \"cw\" \"teleport\" (func)) {minute})"), "imports cw.teleport"),
        (format!("(module (import \"env\" \"now\" (func (result i32))) {minute})"), "imports env.now"),
        ("(module (func (export \"go\")))".to_string(), "neither on_event nor on_minute"),
        ("(module (func (export \"on_minute\")))".to_string(), "must take 1 i32"),
        (format!("(module (memory 100) {minute})"), "a hook may have 4 MiB"),
        (format!("(module (func $s) (start $s) {minute})"), "start"),
    ] {
        let e = wrong(&wat);
        assert!(e.contains("hooks") && e.contains(says), "{wat}: {e}");
    }
    let manifest = common::ridge_pack("hooking")
        .replace(r#"files: ["hooking.ron"])"#, r#"files: ["hooking.ron"], hooks: "hooks.wasm")"#);
    let garbage = cw_pack::encode_binary(b"not a module");
    let e = common::try_load(
        "hooking",
        "hook_field",
        &[("hooking/pack.ron", &manifest), ("hooking/hooking.ron", FIELD), ("hooking/hooks.wasm", &garbage)],
        1,
    )
    .map(|_| ())
    .unwrap_err();
    assert!(e.contains("not a WebAssembly module"), "{e}");
}
