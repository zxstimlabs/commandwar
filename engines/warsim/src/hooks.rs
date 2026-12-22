//! Hooks: a War Pack's own code, for rules its data can't express (spec §5.5).
//!
//! A pack names a WebAssembly module in its manifest (`hooks: "hooks.wasm"`).
//! WarSim runs it in an interpreter compiled into the engine, so the web, the
//! desktop build and every other front-end run it the same way, bit for bit.
//! The first set of hook points and calls is small on purpose: more come as
//! pack authors show what they need.
//!
//! ## What a module exports
//!
//! - `on_event(event: i32, subject: i32, target: i32)`, called after the
//!   reactions for each event of the second: `0` a block starts to rout, `1` a
//!   block charges home (`target` is the block charged), `2` a block is lost,
//!   `3` the weather turns. `subject` and `target` are block numbers, or `-1`.
//! - `on_minute(minute: i32)`, once a minute of battle, after the events.
//! - `memory`, if it passes text to the engine.
//!
//! It needs at least one of the two functions.
//!
//! ## What it imports, from module `cw`
//!
//! Numbers with fractions are fixed point: an `i64` with 32 bits after the
//! point, so 1.0 is `1 << 32` and 0.25 is `1 << 30`. Blocks are numbered from 0
//! to `blocks() - 1`, sides from 0. Text is a pointer and a length in bytes, in
//! the module's memory, in UTF-8.
//!
//! | Call | Gives |
//! |---|---|
//! | `now() -> i32` | seconds since the battle began |
//! | `blocks() -> i32` | how many blocks there are, lost ones included |
//! | `side(b) -> i32` | the block's side |
//! | `state(b) -> i32` | `0` steady, `1` shaken, `2` wavering, `3` routing, `4` lost to the battle |
//! | `men(b) -> i32` | men still in the ranks |
//! | `x(b) -> i64`, `y(b) -> i64` | where it is, in metres |
//! | `distance(a, b) -> i64` | metres between two blocks' centres |
//! | `morale(b) -> i64`, `disorder(b) -> i64`, `fatigue(b) -> i64` | 0 to 1 |
//! | `tagged(b, text, len) -> i32` | `1` if its block type or formation has the tag |
//! | `weather(text, len) -> i32` | `1` if the weather is that kind or has that tag |
//! | `ground(text, len) -> i64` | how thick that ground cover lies |
//! | `add_morale(b, v)`, `add_disorder(b, v)`, `add_fatigue(b, v)` | an effect, `v` within -1..1 |
//! | `get(slot) -> i64`, `set(slot, v)` | the hook's own numbers, slots 0 to 15 |
//!
//! ## Rules
//!
//! - **Truth, not knowledge.** A hook sees the battle as it is. What it decides
//!   reaches players only through the battle itself.
//! - **Effects only.** A hook changes nothing directly. Its effects apply when
//!   the call returns, in the order given, as a reaction's would: morale,
//!   disorder and fatigue held within 0..1, morale never past the block's cap,
//!   lost blocks untouched.
//! - **Nothing kept but its slots.** Each call starts from the module as loaded.
//!   The slots are part of the battle: in its checksum, saves and replays.
//! - **Determinism.** Modules that use floating point are refused when the pack
//!   loads. Each call may do [`BUDGET`] units of work and use [`MEMORY`] bytes. A
//!   call that runs out, traps, or asks after a block or slot that doesn't exist
//!   is undone, and the hook is switched off for the rest of the battle, the
//!   same on every machine, with a `HookStopped` event saying why.
//! - **Order.** Hooks run after reactions, in pack order, dependencies first.

use std::fmt;
use std::sync::Arc;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use warcomputer::reactions::{Effect, To};
use wasmi::{
    Caller, CompilationMode, Config, Engine, Error, Extern, ExternType, Linker, Module, Store, StoreLimits,
    StoreLimitsBuilder, TrapCode, ValType,
};

use crate::data::{Era, FormationId, UnitTypeId, WeatherId};
use crate::event::Event;
use crate::world::World;
use warcomputer::MoraleState;

/// The work one call may do, in the interpreter's units (about one per
/// instruction).
pub const BUDGET: u64 = 1_000_000;
/// The most memory a hook may have, in bytes.
pub const MEMORY: usize = 4 << 20;
/// The numbers a hook keeps between calls.
pub const SLOTS: usize = 16;
/// The most effects one call may give.
const MOST_EFFECTS: usize = 1024;

/// What the engine offers a module, from module `cw`.
const IMPORTS: [&str; 19] = [
    "now",
    "blocks",
    "side",
    "state",
    "men",
    "x",
    "y",
    "distance",
    "morale",
    "disorder",
    "fatigue",
    "tagged",
    "weather",
    "ground",
    "add_morale",
    "add_disorder",
    "add_fatigue",
    "get",
    "set",
];

/// A hook's own state in the battle.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookState {
    /// The numbers it keeps between calls (`get`, `set`).
    pub slots: [i64; SLOTS],
    /// Switched off for the rest of the battle.
    pub off: bool,
    /// Why it was switched off, for the pack's author.
    pub why: Option<String>,
}

/// One call of a hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    Event { event: i32, subject: i32, target: i32 },
    Minute(i32),
}

/// One pack's hooks, checked and compiled.
#[derive(Clone)]
pub struct Hook {
    /// The pack that carries it.
    pub pack: String,
    wasm: Arc<[u8]>,
    module: Module,
    linker: Arc<Linker<Host>>,
    on_event: bool,
    on_minute: bool,
}

impl fmt::Debug for Hook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hook").field("pack", &self.pack).field("bytes", &self.wasm.len()).finish()
    }
}

/// Saved as the pack and its module; compiled again when read.
impl Serialize for Hook {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (&self.pack, &*self.wasm).serialize(s)
    }
}

impl<'de> Deserialize<'de> for Hook {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Hook, D::Error> {
        let (pack, wasm) = <(String, Vec<u8>)>::deserialize(d)?;
        Hook::new(&pack, &wasm).map_err(serde::de::Error::custom)
    }
}

/// The interpreter as hooks get it: no floating point, metered, compiled whole
/// before it runs so the work counted never depends on what ran before.
fn interpreter(floats: bool) -> Engine {
    let mut config = Config::default();
    config.floats(floats).consume_fuel(true).compilation_mode(CompilationMode::Eager).allow_start_fn(false);
    Engine::new(&config)
}

impl Hook {
    /// Pack `pack`'s module, checked: what's wrong with it if it can't run.
    pub fn new(pack: &str, wasm: &[u8]) -> Result<Hook, String> {
        let engine = interpreter(false);
        let module = Module::new(&engine, wasm).map_err(|e| {
            // The same checks with floating point allowed: if it passes them,
            // floating point is what's wrong.
            if Module::new(&interpreter(true), wasm).is_ok() {
                "uses floating point, which hooks can't: use fixed point (see the spec, section 5.5)".to_string()
            } else {
                format!("is not a WebAssembly module the engine can run: {e}")
            }
        })?;
        for import in module.imports() {
            if import.module() != "cw" || !IMPORTS.contains(&import.name()) {
                return Err(format!("imports {}.{}, which the engine doesn't offer", import.module(), import.name()));
            }
        }
        let export = |name: &str, params: &[ValType]| -> Result<bool, String> {
            match module.exports().find(|e| e.name() == name).map(|e| e.ty().clone()) {
                None => Ok(false),
                Some(ExternType::Func(f)) if f.params() == params && f.results().is_empty() => Ok(true),
                Some(_) => Err(format!("exports {name}, but it must take {} i32 and return nothing", params.len())),
            }
        };
        let on_event = export("on_event", &[ValType::I32; 3])?;
        let on_minute = export("on_minute", &[ValType::I32])?;
        if !on_event && !on_minute {
            return Err("exports neither on_event nor on_minute, so it would never run".into());
        }
        let hook = Hook {
            pack: pack.to_string(),
            wasm: wasm.into(),
            linker: Arc::new(linker(&engine)),
            module,
            on_event,
            on_minute,
        };
        // Started once now, so a module that can't start fails as the pack loads.
        hook.start(View::default(), [0; SLOTS])
            .map_err(|e| format!("can't start ({e}); a hook may have {} MiB of memory", MEMORY >> 20))?;
        Ok(hook)
    }

    /// The module, freshly started, with `view` to look at.
    fn start(&self, view: View, slots: [i64; SLOTS]) -> Result<(Store<Host>, wasmi::Instance), String> {
        let limits = StoreLimitsBuilder::new().memory_size(MEMORY).memories(1).tables(1).instances(1).build();
        let mut store = Store::new(self.module.engine(), Host { view, slots, effects: Vec::new(), limits });
        store.limiter(|h| &mut h.limits);
        store.set_fuel(BUDGET).map_err(|e| e.to_string())?;
        let instance = self.linker.instantiate_and_start(&mut store, &self.module).map_err(describe)?;
        Ok((store, instance))
    }

    /// Runs one call: the slots after it and the effects it gave.
    fn run(&self, view: View, slots: [i64; SLOTS], call: Call) -> Result<([i64; SLOTS], Vec<Given>), String> {
        let (mut store, instance) = self.start(view, slots)?;
        let ran = match call {
            Call::Event { event, subject, target } => instance
                .get_typed_func::<(i32, i32, i32), ()>(&store, "on_event")
                .and_then(|f| f.call(&mut store, (event, subject, target))),
            Call::Minute(minute) => {
                instance.get_typed_func::<i32, ()>(&store, "on_minute").and_then(|f| f.call(&mut store, minute))
            }
        };
        ran.map_err(describe)?;
        let host = store.into_data();
        Ok((host.slots, host.effects))
    }
}

/// Why a call failed, for the pack's author.
fn describe(e: Error) -> String {
    match e.as_trap_code() {
        Some(TrapCode::OutOfFuel) => format!("ran past its budget of {BUDGET} units of work in one call"),
        _ => e.to_string(),
    }
}

/// An effect a hook gave: block, what, how much.
type Given = (usize, Stat, Fx);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stat {
    Morale,
    Disorder,
    Fatigue,
}

/// The battle as a hook sees it, copied for the call.
#[derive(Default)]
pub(crate) struct View {
    era: Option<Arc<Era>>,
    tick: u32,
    blocks: Vec<Block>,
    weather: Option<WeatherId>,
    ground: Vec<Fx>,
}

struct Block {
    side: i32,
    state: i32,
    kind: UnitTypeId,
    formation: Option<FormationId>,
    pos: Vec2,
    men: u32,
    morale: Fx,
    disorder: Fx,
    fatigue: Fx,
}

impl View {
    fn tagged(&self, b: &Block, tag: &str) -> bool {
        let Some(era) = &self.era else { return false };
        era.unit_type(b.kind)
            .tags
            .iter()
            .chain(b.formation.iter().flat_map(|&f| &era.formation(f).tags))
            .any(|t| t == tag)
    }

    fn weather_is(&self, name: &str) -> bool {
        let (Some(era), Some(w)) = (&self.era, self.weather) else { return false };
        let w = era.weather(w);
        w.key == name || w.def.tags.iter().any(|t| t == name)
    }

    fn ground(&self, cover: &str) -> Fx {
        let Some(era) = &self.era else { return Fx::ZERO };
        era.ground_keys.iter().position(|k| k == cover).and_then(|i| self.ground.get(i)).copied().unwrap_or(Fx::ZERO)
    }
}

/// What a running module's calls reach.
struct Host {
    view: View,
    slots: [i64; SLOTS],
    effects: Vec<Given>,
    limits: StoreLimits,
}

fn block<'a>(c: &'a Caller<'_, Host>, b: i32) -> Result<&'a Block, Error> {
    usize::try_from(b)
        .ok()
        .and_then(|i| c.data().view.blocks.get(i))
        .ok_or_else(|| Error::new(format!("asked after block {b}, which doesn't exist")))
}

fn slot(s: i32) -> Result<usize, Error> {
    usize::try_from(s).ok().filter(|&s| s < SLOTS).ok_or_else(|| Error::new(format!("there is no slot {s}")))
}

fn text(c: &Caller<'_, Host>, at: i32, len: i32) -> Result<String, Error> {
    let Some(Extern::Memory(memory)) = c.get_export("memory") else {
        return Err(Error::new("passes text but exports no memory"));
    };
    let (at, len) = (at as u32 as usize, len as u32 as usize);
    let bytes = memory.data(c).get(at..at.saturating_add(len)).ok_or_else(|| Error::new("text outside its memory"))?;
    std::str::from_utf8(bytes).map(str::to_owned).map_err(|_| Error::new("text that isn't UTF-8"))
}

fn give(mut c: Caller<'_, Host>, b: i32, stat: Stat, v: i64) -> Result<(), Error> {
    block(&c, b)?;
    let effects = &mut c.data_mut().effects;
    if effects.len() >= MOST_EFFECTS {
        return Err(Error::new(format!("gave more than {MOST_EFFECTS} effects in one call")));
    }
    effects.push((b as usize, stat, Fx::from_raw(v).clamp(-Fx::ONE, Fx::ONE)));
    Ok(())
}

fn linker(engine: &Engine) -> Linker<Host> {
    type C<'a> = Caller<'a, Host>;
    let mut linker = Linker::new(engine);
    linker
        .func_wrap("cw", "now", |c: C| c.data().view.tick as i32)
        .and_then(|l| l.func_wrap("cw", "blocks", |c: C| c.data().view.blocks.len() as i32))
        .and_then(|l| l.func_wrap("cw", "side", |c: C, b: i32| block(&c, b).map(|b| b.side)))
        .and_then(|l| l.func_wrap("cw", "state", |c: C, b: i32| block(&c, b).map(|b| b.state)))
        .and_then(|l| l.func_wrap("cw", "men", |c: C, b: i32| block(&c, b).map(|b| b.men as i32)))
        .and_then(|l| l.func_wrap("cw", "x", |c: C, b: i32| block(&c, b).map(|b| b.pos.x.raw())))
        .and_then(|l| l.func_wrap("cw", "y", |c: C, b: i32| block(&c, b).map(|b| b.pos.y.raw())))
        .and_then(|l| {
            l.func_wrap("cw", "distance", |c: C, a: i32, b: i32| {
                Ok::<_, Error>(block(&c, a)?.pos.distance(block(&c, b)?.pos).raw())
            })
        })
        .and_then(|l| l.func_wrap("cw", "morale", |c: C, b: i32| block(&c, b).map(|b| b.morale.raw())))
        .and_then(|l| l.func_wrap("cw", "disorder", |c: C, b: i32| block(&c, b).map(|b| b.disorder.raw())))
        .and_then(|l| l.func_wrap("cw", "fatigue", |c: C, b: i32| block(&c, b).map(|b| b.fatigue.raw())))
        .and_then(|l| {
            l.func_wrap("cw", "tagged", |c: C, b: i32, at: i32, len: i32| {
                let tag = text(&c, at, len)?;
                Ok::<_, Error>(c.data().view.tagged(block(&c, b)?, &tag) as i32)
            })
        })
        .and_then(|l| {
            l.func_wrap("cw", "weather", |c: C, at: i32, len: i32| {
                let name = text(&c, at, len)?;
                Ok::<_, Error>(c.data().view.weather_is(&name) as i32)
            })
        })
        .and_then(|l| {
            l.func_wrap("cw", "ground", |c: C, at: i32, len: i32| {
                let cover = text(&c, at, len)?;
                Ok::<_, Error>(c.data().view.ground(&cover).raw())
            })
        })
        .and_then(|l| l.func_wrap("cw", "add_morale", |c: C, b: i32, v: i64| give(c, b, Stat::Morale, v)))
        .and_then(|l| l.func_wrap("cw", "add_disorder", |c: C, b: i32, v: i64| give(c, b, Stat::Disorder, v)))
        .and_then(|l| l.func_wrap("cw", "add_fatigue", |c: C, b: i32, v: i64| give(c, b, Stat::Fatigue, v)))
        .and_then(|l| l.func_wrap("cw", "get", |c: C, s: i32| slot(s).map(|s| c.data().slots[s])))
        .and_then(|l| l.func_wrap("cw", "set", |mut c: C, s: i32, v: i64| slot(s).map(|s| c.data_mut().slots[s] = v)))
        .expect("each call is defined once");
    linker
}

/// The event codes hooks get, as reactions see events.
fn call_for(event: &Event) -> Option<Call> {
    let index = |u: crate::UnitId| u.index() as i32;
    Some(match *event {
        Event::MoraleChanged { unit, to: MoraleState::Routing, .. } => {
            Call::Event { event: 0, subject: index(unit), target: -1 }
        }
        Event::Charge { unit, target, .. } => Call::Event { event: 1, subject: index(unit), target: index(target) },
        Event::UnitLost { unit, .. } => Call::Event { event: 2, subject: index(unit), target: -1 },
        Event::WeatherChanged { .. } => Call::Event { event: 3, subject: -1, target: -1 },
        _ => return None,
    })
}

impl World {
    /// The battle as hooks see it now.
    fn hook_view(&self) -> View {
        View {
            era: Some(self.era.clone()),
            tick: self.tick,
            blocks: self
                .units
                .iter()
                .map(|u| Block {
                    side: i32::from(u.side.0),
                    state: if u.active() { u.state as i32 } else { 4 },
                    kind: u.kind,
                    formation: u.formation,
                    pos: u.pos,
                    men: u.men,
                    morale: u.morale,
                    disorder: u.cohesion.disorder,
                    fatigue: u.cohesion.fatigue,
                })
                .collect(),
            weather: self.weather,
            ground: self.ground.clone(),
        }
    }

    /// Runs the packs' hooks for this second's `events`, and once a minute.
    pub(crate) fn run_hooks(&mut self, events: &mut Vec<Event>) {
        if self.era.hooks.is_empty() {
            return;
        }
        let era = self.era.clone();
        let happened: Vec<Call> = events.iter().filter_map(call_for).collect();
        let minute = self.tick.is_multiple_of(60).then_some(Call::Minute((self.tick / 60) as i32));
        for (h, hook) in era.hooks.iter().enumerate() {
            let calls = happened.iter().filter(|_| hook.on_event).chain(minute.iter().filter(|_| hook.on_minute));
            for &call in calls {
                if self.hooks[h].off {
                    break;
                }
                match hook.run(self.hook_view(), self.hooks[h].slots, call) {
                    Ok((slots, given)) => {
                        self.hooks[h].slots = slots;
                        for (b, stat, v) in given {
                            self.give(b, stat, v);
                        }
                    }
                    Err(why) => {
                        self.hooks[h].off = true;
                        self.hooks[h].why = Some(why.clone());
                        events.push(Event::HookStopped { pack: hook.pack.clone(), why });
                    }
                }
            }
        }
    }

    /// One effect from a hook, as a reaction's would land.
    fn give(&mut self, b: usize, stat: Stat, v: Fx) {
        if !self.units[b].active() {
            return;
        }
        let mut effect = Effect {
            to: To::Subject,
            tags: Vec::new(),
            within: None,
            morale: Fx::ZERO,
            disorder: Fx::ZERO,
            fatigue: Fx::ZERO,
        };
        *match stat {
            Stat::Morale => &mut effect.morale,
            Stat::Disorder => &mut effect.disorder,
            Stat::Fatigue => &mut effect.fatigue,
        } = v;
        let cap = self.morale_cap(self.units[b].id);
        let u = &mut self.units[b];
        let c = &mut u.cohesion;
        (u.morale, c.disorder, c.fatigue) = effect.apply(u.morale, c.disorder, c.fatigue, cap);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COUNTER: &str = r#"(module
      (import "cw" "get" (func $get (param i32) (result i64)))
      (import "cw" "set" (func $set (param i32 i64)))
      (func (export "on_minute") (param $m i32)
        (call $set (i32.const 3) (i64.add (call $get (i32.const 3)) (i64.extend_i32_s (local.get $m))))))"#;

    #[test]
    fn a_saved_hook_loads_and_runs_the_same() {
        let hook = Hook::new("counting", &wat::parse_str(COUNTER).unwrap()).unwrap();
        let saved = ron::to_string(&hook).unwrap();
        let loaded: Hook = ron::from_str(&saved).unwrap();
        assert_eq!(loaded.pack, "counting");
        let run = |h: &Hook| h.run(View::default(), [0; SLOTS], Call::Minute(7)).unwrap().0[3];
        assert_eq!((run(&hook), run(&loaded)), (7, 7));
        let broken = saved.replacen("0,", "1,", 1);
        assert!(ron::from_str::<Hook>(&broken).is_err(), "a damaged module is refused as it loads");
    }
}
