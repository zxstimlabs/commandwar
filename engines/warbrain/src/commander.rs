//! A commander below the general: carries out his directive with his own
//! blocks, passes it on to the commanders under him, and rides behind his
//! command. He sees only his own picture, so he reacts to what happens in his
//! sector before the general hears of it.

use cw_math::{Fx, Vec2};
use warsim::{Command, Directive, Order, OwnUnit, Perception, Phase, Task};

use crate::Commander;
use crate::general::Personality;
use crate::lead::{Lead, center, direction_to_enemy, known_enemies, lead_blocks, order};

/// A command counts as on its station within this many metres of it.
const ON_STATION: i64 = 250;

/// WarBrain playing one commander.
pub struct CommanderAi {
    pub personality: Personality,
}

impl CommanderAi {
    pub fn new(personality: Personality) -> Self {
        CommanderAi { personality }
    }

    fn battle(&mut self, view: &Perception) -> Vec<Command> {
        let mut cmds = Vec::new();
        let Some(me) = view.me else { return cmds };
        // His directive goes down to the commanders under him.
        if let Some(d) = view.directive {
            for l in view.leaders.iter().filter(|l| l.superior == Some(me) && !l.directive_pending) {
                if l.directive != Some(d) {
                    cmds.push(Command::Direct { leader: l.id, directive: d });
                }
            }
        }
        let blocks: Vec<&OwnUnit> = view.own.iter().filter(|u| u.leader == Some(me)).collect();
        let Some(middle) = center(&blocks) else { return cmds };
        let known = known_enemies(view, self.personality.memory_ticks);
        let aggression = view.aggression.unwrap_or(self.personality.aggression);
        // With no directive, he holds where his command stands.
        let d = view.directive.unwrap_or(Directive::new(Task::Hold, middle));
        let lead = |attacking, goal| Lead { attacking, aggression, goal, limit: d.limit };
        match d.task {
            Task::Attack => lead_blocks(view, &blocks, &known, &lead(true, Some(d.at)), &mut cmds),
            Task::Withdraw => march(view, &blocks, middle, d.at, &mut cmds),
            // Hold, advance, screen, hold back and wait in reserve: take up the
            // station, then fight what comes.
            _ if middle.distance(d.at) > Fx::from_int(ON_STATION) => march(view, &blocks, middle, d.at, &mut cmds),
            _ => lead_blocks(view, &blocks, &known, &lead(false, None), &mut cmds),
        }
        // Ride 300 m behind the middle of the command.
        let spot = view.map.bounds().clamp(middle - direction_to_enemy(view) * Fx::from_int(300));
        if spot.distance(view.at) > Fx::from_int(200) {
            cmds.push(Command::MoveGeneral { to: spot });
        }
        cmds
    }
}

impl Commander for CommanderAi {
    fn think_every(&self) -> u32 {
        self.personality.think_every
    }

    fn think(&mut self, view: &Perception) -> Vec<Command> {
        match view.phase {
            Phase::Battle => self.battle(view),
            _ => Vec::new(),
        }
    }
}

/// Moves the command so its middle is at `to`, each block keeping its place.
/// Blocks hand to hand, running, or with orders on the way are left alone.
fn march(view: &Perception, blocks: &[&OwnUnit], middle: Vec2, to: Vec2, cmds: &mut Vec<Command>) {
    let d = view.directive;
    for u in blocks.iter().filter(|u| !u.order_pending && !u.in_melee && u.state.will_advance()) {
        let mut slot = view.map.bounds().clamp(to + (u.pos - middle));
        if let Some(limit) = d.and_then(|d| d.limit) {
            slot = limit.keep(slot);
        }
        let already = matches!(u.order, Order::Move { to, .. } if to.distance(slot) < Fx::from_int(100));
        if !already && u.pos.distance(slot) > Fx::from_int(100) {
            cmds.push(order(u.id, Order::move_to(slot)));
        }
    }
}
