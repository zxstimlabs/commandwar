use cw_math::{Fx, Rng, Vec2};
use warcomputer::MoraleState;
use warsim::{Command, Directive, OwnUnit, Perception, Phase, Task};

use crate::Commander;
use crate::assess::Sized;
use crate::lead::{Lead, direction_to_enemy, enemy_center, known_enemies, lead_blocks, sized_own};
use crate::role::{Role, role};

/// Character traits that make one AI general play differently from another.
#[derive(Clone, Debug)]
pub struct Personality {
    /// 0 = waits to be attacked, 1 = attacks at any odds.
    pub aggression: Fx,
    /// Ticks between decisions. Lower reacts faster.
    pub think_every: u32,
    /// How long (ticks) it acts on a sighting before treating it as stale.
    pub memory_ticks: u32,
}

impl Default for Personality {
    fn default() -> Self {
        Personality { aggression: Fx::ratio(55, 100), think_every: 15, memory_ticks: 180 }
    }
}

/// The opponent AI: deploys guns on good ground, then each turn weighs every
/// fight it knows about with WarComputer's odds and sends orders by courier
/// like any player. Its commanders get directives: attack while it is
/// attacking, hold otherwise.
pub struct GeneralAi {
    pub personality: Personality,
    rng: Rng,
    deployed: bool,
}

impl GeneralAi {
    pub fn new(seed: u64, personality: Personality) -> Self {
        GeneralAi { personality, rng: Rng::new(seed, 0xA1), deployed: false }
    }

    fn deploy(&mut self, view: &Perception) -> Vec<Command> {
        let mut cmds = Vec::new();
        let toward_enemy = direction_to_enemy(view);
        let mut taken: Vec<Vec2> = Vec::new();
        for u in view.own.iter().filter(|u| role(view.era.unit_type(u.kind)) == Role::Guns) {
            if let Some(pos) = best_gun_position(view, u.pos, &taken) {
                taken.push(pos);
                cmds.push(Command::Deploy { unit: u.id, pos, facing: Some(toward_enemy) });
            }
        }
        cmds.push(Command::Ready);
        cmds
    }

    fn battle(&mut self, view: &Perception) -> Vec<Command> {
        let mut cmds = Vec::new();
        let known = known_enemies(view, self.personality.memory_ticks);

        // Overall posture: attack if strong enough or aggressive enough.
        let own_power: Fx = view
            .own
            .iter()
            .filter(|u| u.state != MoraleState::Routing)
            .map(|u| power(view, &sized_own(u)))
            .fold(Fx::ZERO, |a, b| a + b);
        let enemy_power: Fx = known
            .iter()
            .filter(|(_, e)| e.state != MoraleState::Routing)
            .map(|(_, e)| power(view, e))
            .fold(Fx::ZERO, |a, b| a + b);
        let ratio = if enemy_power.is_zero() { Fx::from_int(2) } else { own_power / enemy_power };
        let jitter = self.rng.range(Fx::ratio(-1, 10), Fx::ratio(1, 10));
        let aggression = view.aggression.unwrap_or(self.personality.aggression);
        let attacking = ratio + aggression + jitter > Fx::ratio(16, 10);

        // Directives to the commanders who answer to him, and orders to the
        // blocks that do.
        self.direct(view, attacking, &mut cmds);
        let mine: Vec<&OwnUnit> = view.own.iter().filter(|u| u.leader.is_none()).collect();
        lead_blocks(view, &mine, &known, &Lead { attacking, aggression, goal: None, limit: None }, &mut cmds);

        // Ride to stay close behind the army: shorter courier rides, steadier troops.
        if let Some(spot) = general_spot(view)
            && spot.distance(view.at) > Fx::from_int(250)
        {
            cmds.push(Command::MoveGeneral { to: spot });
        }
        cmds
    }

    /// Directs the commanders who answer to the general: towards the enemy while
    /// attacking, holding where they stand otherwise.
    fn direct(&mut self, view: &Perception, attacking: bool, cmds: &mut Vec<Command>) {
        for l in view.leaders.iter().filter(|l| l.superior.is_none() && !l.directive_pending) {
            let task = l.directive.map(|d| d.task);
            let directive = match (attacking, task) {
                (true, Some(Task::Attack)) | (false, None | Some(Task::Hold)) => continue,
                (true, _) => Directive::new(Task::Attack, enemy_center(view)),
                (false, _) => Directive::new(Task::Hold, l.pos),
            };
            cmds.push(Command::Direct { leader: l.id, directive });
        }
    }
}

impl Commander for GeneralAi {
    fn think_every(&self) -> u32 {
        self.personality.think_every
    }

    fn think(&mut self, view: &Perception) -> Vec<Command> {
        match view.phase {
            Phase::Deployment if !self.deployed => {
                self.deployed = true;
                self.deploy(view)
            }
            Phase::Battle => self.battle(view),
            _ => Vec::new(),
        }
    }
}

fn power(view: &Perception, u: &Sized) -> Fx {
    warcomputer::odds::power(&crate::assess::force(view, u), &view.era.rules)
}

/// Highest ground in the deployment zone with a view towards the enemy, at least
/// 150 m from other guns.
fn best_gun_position(view: &Perception, current: Vec2, taken: &[Vec2]) -> Option<Vec2> {
    let zone = view.own_zone;
    let target = enemy_center(view);
    let step = Fx::from_int(100);
    let mut best: Option<(Fx, Vec2)> = None;
    let mut y = zone.min.y + step / 2;
    while y < zone.max.y {
        let mut x = zone.min.x + step / 2;
        while x < zone.max.x {
            let p = Vec2::new(x, y);
            x += step;
            if taken.iter().any(|t| t.distance(p) < Fx::from_int(150)) {
                continue;
            }
            if view.map.terrain_at(p) != view.map.base_ground {
                continue;
            }
            // Height, plus a clear line of fire 800 m towards the enemy.
            let ahead = p + (target - p).normalize_or_zero() * Fx::from_int(800);
            let sees = view.map.line_of_sight(p, Fx::from_int(2), ahead, Fx::from_int(2));
            let mut score = view.map.height_at(p);
            if sees {
                score += Fx::from_int(30);
            }
            // Don't drag the guns across the whole field.
            score -= p.distance(current) / 100;
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, p));
            }
        }
        y += step;
    }
    best.map(|(_, p)| p)
}

/// 400 m behind the middle of the fighting units.
fn general_spot(view: &Perception) -> Option<Vec2> {
    let fighting: Vec<&OwnUnit> = view.own.iter().filter(|u| u.state != MoraleState::Routing).collect();
    if fighting.is_empty() {
        return None;
    }
    let n = fighting.len() as i64;
    let center = fighting.iter().fold(Vec2::ZERO, |acc, u| acc + u.pos * (Fx::ONE / n));
    let back = -direction_to_enemy(view) * Fx::from_int(400);
    Some(view.map.bounds().clamp(center + back))
}
