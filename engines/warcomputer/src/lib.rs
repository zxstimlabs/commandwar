//! # WarComputer: the combat engine (casualties, odds, power and morale)
//!
//! One of the game's two engines (the other is WarBrain, the opponent AI in
//! `engines/warbrain`).
//! It answers a single question: when these troops meet those troops, here, what
//! happens to them?
//!
//! - **Casualties** (`resolve_fire`, `resolve_melee`, `charge_shock`, `resolve_pursuit`,
//!   `split_hits`): resolve a span of combat into killed, wounded and captured.
//! - **Morale** (`casualty_shock`, `recover`, `morale_state`): how losses, flank and
//!   rear attacks, support, high ground, discipline and leadership move a unit
//!   between Steady, Shaken, Wavering and Routing.
//! - **Odds and power** (`odds`): predictions without randomness, used by the AI to
//!   weigh a fight before taking it.
//!
//! The engine knows nothing about maps, orders or the world. Callers describe the
//! situation with plain input structs (range, cover, height difference, aspect), so
//! the engine can be driven by the web prototype, a desktop engine or a balance tool
//! alike. All maths is fixed-point and all randomness comes from the caller's `Rng`,
//! so the same inputs always give the same result on every platform.
//!
//! Era data (weapons, rules) is plain serde data, loaded from files by the caller.

mod morale;
pub mod odds;
mod resolve;
mod rules;

pub use morale::{MoraleState, RecoveryInput, ShockInput, casualty_shock, discipline_factor, morale_state, recover};
pub use resolve::{
    Aspect, ChargeInput, Combatant, FireInput, Losses, charge_shock, expected_fire, expected_melee, resolve_fire,
    resolve_melee, resolve_pursuit, split_hits,
};
pub use rules::{CombatRules, ElevationRules, MoraleRules, WeaponProfile};
