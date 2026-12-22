//! # WarComputer: the rules
//!
//! One of the game's three engines, beside WarSim (the battle) and WarBrain (the
//! commanders). It turns a situation into an outcome: when these troops meet those
//! troops, here, what happens to them?
//!
//! - **Combat** (`resolve_fire`, `resolve_melee`, `charge_shock`, `resolve_pursuit`,
//!   `split_hits`, `split_pursuit`): resolve a span of fighting into killed,
//!   wounded and captured.
//! - **Morale** (`casualty_shock`, `recover`, `morale_state`, `rout_contagion`,
//!   `morale_cap`): how losses, flank and rear attacks, support, high ground,
//!   discipline and leadership move a unit between Steady, Shaken, Wavering and
//!   Routing.
//! - **Cohesion** (`cohesion`): disorder, fatigue and surprise.
//! - **Movement** (`movement`): slopes, and how fast routing men run.
//! - **Modifiers** (`modifiers`): era rules written as data in War Packs.
//! - **Intelligence** (`intel`): how well observers judge what they see, and how
//!   sightings age.
//! - **Links** (`links`): how orders, reports and signals travel, and what can
//!   stop them.
//! - **Outcome** (`outcome`): when a unit or an army is finished, and who wins.
//! - **Odds and power** (`odds`): predictions without randomness, used by WarBrain
//!   to weigh a fight before taking it.
//!
//! WarComputer holds no state and knows nothing about maps, orders or the world.
//! Callers describe the situation with plain input structs (range, cover, height
//! difference, aspect), so any host can drive it. All maths is fixed-point and all
//! randomness comes from the caller's `Rng`, so the same inputs give the same
//! result on every platform.
//!
//! Every number it uses lives in [`Rules`], a War Pack's `rules` section. Each one
//! has a default, so a pack lists only what its era changes. Rules a pack adds
//! without code are [`modifiers::Modifier`]s, its `modifiers` section.

pub mod cohesion;
pub mod intel;
pub mod links;
pub mod modifiers;
mod morale;
pub mod movement;
pub mod odds;
pub mod outcome;
pub mod reactions;
mod resolve;
mod rules;
pub mod weather;

pub use morale::{
    MoraleState, RecoveryInput, ShockInput, casualty_shock, direct_shock, discipline_factor, morale_cap, morale_state,
    recover, rout_contagion,
};
pub use resolve::{
    Aspect, ChargeInput, Combatant, FireInput, Losses, charge_shock, expected_fire, expected_melee, resolve_fire,
    resolve_melee, resolve_pursuit, split_hits, split_pursuit,
};
pub use rules::{
    CohesionRules, CombatRules, CommandRules, ElevationRules, IntelRules, MoraleRules, MovementRules, OutcomeRules,
    Rules, WeaponProfile,
};
