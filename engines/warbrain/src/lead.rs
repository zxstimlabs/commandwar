//! The block's level of command, shared by the general and his commanders: for
//! each block, whether to form square, fall back, keep up an attack, pick a new
//! target or advance.

use std::collections::BTreeMap;

use cw_math::{Fx, Vec2};
use warcomputer::MoraleState;
use warsim::{Command, ContactId, Limit, Order, OwnUnit, Perception, SeenEnemy, UnitId};

use crate::assess::{Sized, attack_score, guess_morale};
use crate::role::{Role, role};

/// Foot forms square when enemy horse comes this close, in metres...
const SQUARE_ALARM: i64 = 800;
/// ...and re-forms once no horse is within this distance.
const SQUARE_RELEASE: i64 = 1200;

/// How a set of blocks is to be led.
pub(crate) struct Lead {
    /// Out to find and fight the enemy, rather than waiting for him.
    pub attacking: bool,
    /// 0..1: how readily to attack at poor odds.
    pub aggression: Fx,
    /// Where foot advances to when nothing is in reach; straight at the enemy
    /// when `None`.
    pub goal: Option<Vec2>,
    /// The blocks go no further than this line.
    pub limit: Option<Limit>,
}

/// The enemies a commander acts on: his picture's contacts, less stale ones.
pub(crate) fn known_enemies(view: &Perception, horizon: u32) -> Vec<(ContactId, Sized)> {
    view.enemies
        .iter()
        .filter(|e| !e.lost && view.tick.saturating_sub(e.seen) <= horizon)
        .map(|e| (e.id, sized_enemy(e)))
        .collect()
}

/// Orders for `blocks`.
pub(crate) fn lead_blocks(
    view: &Perception,
    blocks: &[&OwnUnit],
    known: &[(ContactId, Sized)],
    lead: &Lead,
    cmds: &mut Vec<Command>,
) {
    let allowed = |p: Vec2| lead.limit.is_none_or(|l| l.allows(p));
    let keep = |p: Vec2| lead.limit.map_or(p, |l| l.keep(p));
    let mut targeted: BTreeMap<ContactId, u32> = BTreeMap::new();
    for u in blocks {
        if let Order::Attack { target } = u.order {
            *targeted.entry(target).or_default() += 1;
        }
    }

    for &u in blocks {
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
                let back = u.pos + (view.at - u.pos).normalize_or_zero() * Fx::from_int(300);
                cmds.push(order(u.id, Order::move_to(keep(back))));
            }
            continue;
        }

        // Skirmishers with nothing left to throw fall back behind the line.
        if t.engage_range > Fx::ZERO && me.out_of_ammo && t.melee < Fx::ONE {
            let from_general = u.pos.distance(view.at);
            if !matches!(u.order, Order::Move { .. }) && from_general > Fx::from_int(250) {
                let step = Fx::from_int(400).min(from_general - Fx::from_int(150));
                let back = u.pos + (view.at - u.pos).normalize_or_zero() * step;
                cmds.push(order(u.id, Order::move_to(keep(view.map.bounds().clamp(back)))));
            }
            continue;
        }

        // Keep a valid attack going rather than dithering between targets.
        // Infantry can't catch routing men, so it doesn't try. A group must be
        // told apart before any of it can be attacked.
        let worth_chasing = |e: &Sized| !e.group && (my_role != Role::Foot || e.state != MoraleState::Routing);
        let reach = match my_role {
            Role::Mounted => Fx::from_int(1400),
            Role::Guns => Fx::from_int(1600),
            Role::Foot if lead.attacking => Fx::from_int(3000),
            Role::Foot => Fx::from_int(450),
        };
        // When a line has opposition ahead, don't send the men across their
        // neighbours to chase a better match on the far wing. Only use the
        // commander's own reports. Horse remains free to work round the ends.
        let viable = |e: &Sized| e.pos.distance(u.pos) <= reach && worth_chasing(e) && allowed(e.pos);
        let in_file = |e: &Sized| {
            let delta = e.pos - u.pos;
            delta.dot(u.facing) > Fx::ZERO && delta.cross(u.facing).abs() <= t.frontage
        };
        let keep_file = view.era.rules.movement.keep_ranks
            && my_role == Role::Foot
            && known.iter().any(|(_, e)| viable(e) && in_file(e));
        let suitable = |e: &Sized| !keep_file || in_file(e);
        if let Order::Attack { target } = u.order
            && known.iter().any(|(id, e)| *id == target && worth_chasing(e) && suitable(e))
        {
            continue;
        }
        let best = known
            .iter()
            .filter(|(_, e)| viable(e) && suitable(e))
            .map(|(id, e)| {
                // Spread out: each unit already on a target makes it less attractive.
                let crowd = Fx::ONE + Fx::from_int(i64::from(targeted.get(id).copied().unwrap_or(0))) / 2;
                (*id, attack_score(view, &me, e) / crowd)
            })
            .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)));

        let threshold = match my_role {
            Role::Mounted => Fx::ratio(13, 10) - lead.aggression / 2,
            _ => Fx::ratio(7, 10) - lead.aggression / 2,
        };
        match best {
            Some((id, score)) if score >= threshold => {
                *targeted.entry(id).or_default() += 1;
                cmds.push(order(u.id, Order::Attack { target: id }));
            }
            _ if lead.attacking && my_role != Role::Mounted => {
                // Nothing worth hitting in reach: advance to find the enemy.
                let goal = match lead.goal {
                    // Towards the objective, 400 m at a time.
                    Some(g) => u.pos + (g - u.pos).normalize_or_zero() * Fx::from_int(400).min(u.pos.distance(g)),
                    None => advance_point(view, u),
                };
                let goal = keep(goal);
                let already = matches!(u.order, Order::Move { to, .. } if to.distance(goal) < Fx::from_int(150));
                if !already && u.pos.distance(goal) > Fx::from_int(100) {
                    cmds.push(order(u.id, Order::move_to(goal)));
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn order(unit: UnitId, order: Order) -> Command {
    Command::Order { unit, order }
}

pub(crate) fn sized_own(u: &OwnUnit) -> Sized {
    Sized {
        kind: u.kind,
        pos: u.pos,
        facing: u.facing,
        men: u.men,
        morale: u.morale,
        state: u.state,
        formation: u.formation,
        out_of_ammo: u.ammo.is_some_and(|a| a <= Fx::ZERO),
        group: false,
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
        group: e.blocks.is_some(),
    }
}

pub(crate) fn enemy_center(view: &Perception) -> Vec2 {
    let n = view.enemy_zones.len().max(1) as i64;
    view.enemy_zones.iter().fold(Vec2::ZERO, |acc, z| acc + z.center() * (Fx::ONE / n))
}

pub(crate) fn direction_to_enemy(view: &Perception) -> Vec2 {
    (enemy_center(view) - view.own_zone.center()).normalize_or_zero()
}

/// Where to advance to: straight towards the enemy, 400 m at a time, keeping the
/// unit's place in the line.
fn advance_point(view: &Perception, u: &OwnUnit) -> Vec2 {
    let dir = direction_to_enemy(view);
    view.map.bounds().clamp(u.pos + dir * Fx::from_int(400))
}

/// The middle of some blocks.
pub(crate) fn center(blocks: &[&OwnUnit]) -> Option<Vec2> {
    if blocks.is_empty() {
        return None;
    }
    let n = blocks.len() as i64;
    Some(blocks.iter().fold(Vec2::ZERO, |acc, u| acc + u.pos * (Fx::ONE / n)))
}
