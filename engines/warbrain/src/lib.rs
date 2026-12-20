//! # WarBrain: the commanders
//!
//! One of the game's three engines, beside WarComputer (the rules) and WarSim (the
//! battle). Today it plays the opponent general, and every commander below a
//! general on either side. Each reads only its own `Perception` (its picture of
//! its army and of the enemy) and returns the same `Command`s a player can give.
//! Orders and directives still travel over links, so the AI is bound by the same
//! delays and fog of war.
//!
//! It weighs fights with WarComputer's `odds`, so its judgement matches the
//! rules that resolve them. Any randomness comes from a generator seeded by the
//! host, so a replay or lockstep peer makes exactly the same decisions.
//!
//! Hosts drive it through the `Commander` trait. `GeneralAi` is the first general,
//! and `CommanderAi` the first commander below one; new ones (stronger,
//! era-specific, scripted for a scenario) are new implementors.

mod assess;
mod commander;
mod general;
mod lead;
mod role;

pub use assess::{Sized, attack_score};
pub use commander::CommanderAi;
pub use general::{GeneralAi, Personality};
pub use role::{Role, role};

use warsim::{Command, Perception};

/// Anything that can command a side, or a command within one.
pub trait Commander: Send {
    /// How many ticks between calls to `think` during the battle.
    fn think_every(&self) -> u32;

    /// Look at the situation and decide. During deployment this is called every time
    /// the host steps; it should place troops and send `Command::Ready` once.
    fn think(&mut self, view: &Perception) -> Vec<Command>;
}
