//! Directives: what a general (or a commander) asks of a command. Orders tell a
//! block what to do; a directive tells its commander what to achieve, and leaves
//! the how to him. WarSim carries directives and fires their triggers; WarBrain
//! decides how a commander carries one out.

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};

use crate::data::SignalId;

/// The first set of tasks a command can be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Task {
    /// Hold the area around `at`.
    Hold,
    /// Advance to a line through `at`, then hold it.
    Advance,
    /// Attack the enemy at `at`.
    Attack,
    /// Watch a sector from `at`, and give ground rather than fight.
    Screen,
    /// Hold a flank back at `at`, out of the fight until the enemy comes.
    HoldBack,
    /// Wait in reserve at `at`.
    Reserve,
    /// Fall back to `at`.
    Withdraw,
}

/// A line a command goes no further than ("no further than the brook"). The
/// command keeps to the left of the line from `from` to `to`, looking along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Limit {
    pub from: Vec2,
    pub to: Vec2,
}

impl Limit {
    /// `p` is on the side of the line the command may be on. Map y grows south,
    /// so "left, looking along the line" is where the cross product is negative.
    pub fn allows(&self, p: Vec2) -> bool {
        let d = self.to - self.from;
        d.cross(p - self.from) <= Fx::ZERO
    }

    /// `p`, or the nearest point to it on the line when it is beyond.
    pub fn keep(&self, p: Vec2) -> Vec2 {
        if self.allows(p) {
            return p;
        }
        let d = self.to - self.from;
        let len_sq = d.dot(d);
        if len_sq.is_zero() {
            return self.from;
        }
        self.from + d * ((p - self.from).dot(d) / len_sq)
    }
}

/// What a directive waits for before its commander takes it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Trigger {
    /// A time: this many seconds into the battle.
    At { tick: u32 },
    /// A signal, given after the directive was sent.
    Signal { signal: SignalId },
    /// The commander learns of an enemy within `radius` metres of `at`: "when
    /// the enemy reaches the farm".
    EnemyNear {
        at: Vec2,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        radius: Fx,
    },
}

/// What a command is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Directive {
    pub task: Task,
    /// The place: the area to hold, the line to reach, the objective.
    pub at: Vec2,
    /// The frontage of the line, or the breadth of the area, in metres; zero
    /// leaves it to the commander.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub width: Fx,
    /// Which way to face; zero means towards the enemy.
    #[serde(default)]
    pub facing: Vec2,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub limit: Option<Limit>,
    /// Without one, the commander takes it up as soon as it arrives, and drops
    /// any directives still waiting.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub trigger: Option<Trigger>,
}

impl Directive {
    /// A directive with no width, facing, limit or trigger.
    pub fn new(task: Task, at: Vec2) -> Directive {
        Directive { task, at, width: Fx::ZERO, facing: Vec2::ZERO, limit: None, trigger: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_keeps_to_its_left() {
        // A brook running east along y = 1000: looking east, left is north (y < 1000).
        let brook = Limit { from: Vec2::from_int(0, 1000), to: Vec2::from_int(4000, 1000) };
        assert!(brook.allows(Vec2::from_int(500, 900)));
        assert!(!brook.allows(Vec2::from_int(500, 1100)));
        assert_eq!(brook.keep(Vec2::from_int(500, 1100)), Vec2::from_int(500, 1000));
        assert_eq!(brook.keep(Vec2::from_int(500, 800)), Vec2::from_int(500, 800));
    }
}
