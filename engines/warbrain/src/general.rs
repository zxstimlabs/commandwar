use std::collections::BTreeMap;

use cw_math::{Fx, Rng, Vec2};
use warcomputer::MoraleState;
use warsim::{Command, Order, OwnUnit, Perception, Phase, SeenEnemy, UnitId};

use crate::Commander;
use crate::assess::{Sized, attack_score, guess_morale};
use crate::role::{Role, role};

/// Foot forms square when enemy horse comes this close, in metres...
const SQUARE_ALARM: i64 = 800;
/// ...and re-forms once no horse is within this distance.
const SQUARE_RELEASE: i64 = 1200;

/// Character traits that make one AI general play differently from another.
#[derive(Clone, Debug)]
pub struct Personality {
    /// 0 = waits to be attacked, 1 = attacks at any odds.
    pub aggression: Fx,
    /// Ticks between decisions. Lower reacts faster.
    pub think_every: u32,
    /// How long (ticks) an enemy seen once is remembered.
    pub memory_ticks: u32,
}

impl Default for Personality {
    fn default() -> Self {
        Personality { aggression: Fx::ratio(55, 100), think_every: 15, memory_ticks: 180 }
    }
}

#[derive(Clone, Copy, Debug)]
struct Sighting {
    enemy: Sized,
    seen: u32,
}

/// The opponent AI: deploys guns on good ground, then each turn weighs every
/// fight it knows about with WarComputer's odds and sends orders by courier
/// like any player.
pub struct GeneralAi {
    pub personality: Personality,
    rng: Rng,
    deployed: bool,
    /// Last known whereabouts of enemies, so units out of sight aren't forgotten.
    memory: BTreeMap<UnitId, Sighting>,
}

impl GeneralAi {
    pub fn new(seed: u64, personality: Personality) -> Self {
        GeneralAi { personality, rng: Rng::new(seed, 0xA1), deployed: false, memory: BTreeMap::new() }
    }

    fn remember(&mut self, view: &Perception) {
        for e in &view.enemies {
            self.memory.insert(e.id, Sighting { enemy: sized_enemy(e), seen: view.tick });
        }
        let horizon = self.personality.memory_ticks;
        self.memory.retain(|id, s| view.tick.saturating_sub(s.seen) <= horizon && !view.departed.contains(id));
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
        let known: Vec<(UnitId, Sized)> = self.memory.iter().map(|(id, s)| (*id, s.enemy)).collect();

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

        let mut targeted: BTreeMap<UnitId, u32> = BTreeMap::new();
        for u in &view.own {
            if let Order::Attack { target } = u.order {
                *targeted.entry(target).or_default() += 1;
            }
        }

        for u in &view.own {
            if u.order_pending || u.in_melee || u.state == MoraleState::Routing {
                continue;
            }
            let t = view.era.unit_type(u.kind);
            let my_role = role(t);
            let me = sized_own(u);

            // Foot that knows a formation facing every way (a square) forms it when
            // enemy horse comes close, stands fast in it, and returns to its first
            // formation once the horse has gone.
            if my_role == Role::Foot
                && let Some(guard) = t.formation_ids.iter().copied().find(|&f| view.era.formation(f).all_round)
            {
                let horse_within = |d: i64| {
                    known.iter().any(|(_, e)| {
                        e.state != MoraleState::Routing
                            && role(view.era.unit_type(e.kind)) == Role::Mounted
                            && e.pos.distance(u.pos) < Fx::from_int(d)
                    })
                };
                if u.formation == Some(guard) {
                    if horse_within(SQUARE_RELEASE) {
                        continue;
                    }
                    cmds.push(Command::Form { unit: u.id, formation: t.formation_ids[0] });
                    continue;
                }
                if horse_within(SQUARE_ALARM) {
                    cmds.push(Command::Form { unit: u.id, formation: guard });
                    continue;
                }
            }

            // Pull wavering units back to the general to recover.
            if u.state == MoraleState::Wavering {
                let near_enemy = known.iter().any(|(_, e)| e.pos.distance(u.pos) < Fx::from_int(350));
                if near_enemy && !matches!(u.order, Order::Move { .. }) {
                    let back = u.pos + (view.general - u.pos).normalize_or_zero() * Fx::from_int(300);
                    cmds.push(order(u.id, Order::Move { to: back }));
                }
                continue;
            }

            // Skirmishers with nothing left to throw fall back behind the line.
            if t.engage_range > Fx::ZERO && me.out_of_ammo && t.melee < Fx::ONE {
                let from_general = u.pos.distance(view.general);
                if !matches!(u.order, Order::Move { .. }) && from_general > Fx::from_int(250) {
                    let step = Fx::from_int(400).min(from_general - Fx::from_int(150));
                    let back = u.pos + (view.general - u.pos).normalize_or_zero() * step;
                    cmds.push(order(u.id, Order::Move { to: view.map.bounds().clamp(back) }));
                }
                continue;
            }

            // Keep a valid attack going rather than dithering between targets.
            // Infantry can't catch routing men, so it doesn't try.
            let worth_chasing = |e: &Sized| my_role != Role::Foot || e.state != MoraleState::Routing;
            if let Order::Attack { target } = u.order
                && known.iter().any(|(id, e)| *id == target && worth_chasing(e))
            {
                continue;
            }

            let reach = match my_role {
                Role::Mounted => Fx::from_int(1400),
                Role::Guns => Fx::from_int(1600),
                Role::Foot if attacking => Fx::from_int(3000),
                Role::Foot => Fx::from_int(450),
            };
            let best = known
                .iter()
                .filter(|(_, e)| e.pos.distance(u.pos) <= reach && worth_chasing(e))
                .map(|(id, e)| {
                    // Spread out: each unit already on a target makes it less attractive.
                    let crowd = Fx::ONE + Fx::from_int(i64::from(targeted.get(id).copied().unwrap_or(0))) / 2;
                    (*id, attack_score(view, &me, e) / crowd)
                })
                .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)));

            let threshold = match my_role {
                Role::Mounted => Fx::ratio(13, 10) - aggression / 2,
                _ => Fx::ratio(7, 10) - aggression / 2,
            };
            match best {
                Some((id, score)) if score >= threshold => {
                    *targeted.entry(id).or_default() += 1;
                    cmds.push(order(u.id, Order::Attack { target: id }));
                }
                _ if attacking && my_role != Role::Mounted => {
                    // Nothing worth hitting in reach: advance to find the enemy.
                    let goal = advance_point(view, u);
                    let already = matches!(u.order, Order::Move { to } if to.distance(goal) < Fx::from_int(150));
                    if !already && u.pos.distance(goal) > Fx::from_int(100) {
                        cmds.push(order(u.id, Order::Move { to: goal }));
                    }
                }
                _ => {}
            }
        }

        // Ride to stay close behind the army: shorter courier rides, steadier troops.
        if let Some(spot) = general_spot(view)
            && spot.distance(view.general) > Fx::from_int(250)
        {
            cmds.push(Command::MoveGeneral { to: spot });
        }
        cmds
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
            Phase::Battle => {
                self.remember(view);
                self.battle(view)
            }
            _ => Vec::new(),
        }
    }
}

fn order(unit: UnitId, order: Order) -> Command {
    Command::Order { unit, order }
}

fn sized_own(u: &OwnUnit) -> Sized {
    Sized {
        kind: u.kind,
        pos: u.pos,
        facing: u.facing,
        men: u.men,
        morale: u.morale,
        state: u.state,
        formation: u.formation,
        out_of_ammo: u.ammo.is_some_and(|a| a <= Fx::ZERO),
    }
}

fn sized_enemy(e: &SeenEnemy) -> Sized {
    Sized {
        kind: e.kind,
        pos: e.pos,
        facing: e.facing,
        men: e.men,
        morale: guess_morale(e.state),
        state: e.state,
        formation: e.formation,
        out_of_ammo: false,
    }
}

fn power(view: &Perception, u: &Sized) -> Fx {
    warcomputer::odds::power(&crate::assess::force(view, u), &view.era.rules)
}

fn enemy_center(view: &Perception) -> Vec2 {
    let n = view.enemy_zones.len().max(1) as i64;
    view.enemy_zones.iter().fold(Vec2::ZERO, |acc, z| acc + z.center() * (Fx::ONE / n))
}

fn direction_to_enemy(view: &Perception) -> Vec2 {
    (enemy_center(view) - view.own_zone.center()).normalize_or_zero()
}

/// Where to advance to: straight towards the enemy, 400 m at a time, keeping the
/// unit's place in the line.
fn advance_point(view: &Perception, u: &OwnUnit) -> Vec2 {
    let dir = direction_to_enemy(view);
    view.map.bounds().clamp(u.pos + dir * Fx::from_int(400))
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
