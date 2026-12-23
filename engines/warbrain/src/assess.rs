//! Judging fights with WarComputer's own odds, so the AI's estimates always
//! match the rules that will resolve the fight.

use cw_math::{Fx, Vec2};
use warcomputer::modifiers::{self, Attack, Effects, Party, Situation};
use warcomputer::odds::{self, Force};
use warcomputer::{Aspect, MoraleState};
use warsim::{FormationId, Perception, UnitTypeId};

use crate::role::{Role, role};

/// What the AI knows about a unit, own or enemy, for weighing a fight.
#[derive(Clone, Copy, Debug)]
pub struct Sized {
    pub kind: UnitTypeId,
    pub pos: Vec2,
    pub facing: Vec2,
    pub men: u32,
    pub morale: Fx,
    pub state: MoraleState,
    pub formation: Option<FormationId>,
    /// Its missiles are spent (own units only; the enemy's supply is unknown).
    pub out_of_ammo: bool,
    /// An enemy group not yet told apart into blocks: not to be attacked, and
    /// `men` is the whole group's.
    pub group: bool,
}

fn party<'a>(view: &Perception<'a>, u: &Sized) -> Party<'a> {
    let era = view.era;
    let t = era.unit_type(u.kind);
    let f = u.formation.map(|f| era.formation(f));
    Party {
        tags: [&t.tags, f.map_or(&[][..], |f| &f.tags[..])],
        formation: f.map(|f| f.key.as_str()),
        terrain: &era.terrain(view.map.terrain_at(u.pos)).key,
        state: u.state,
    }
}

/// The modifiers' effects on a blow of kind `attack` from `me` on `target`: the
/// same rules WarSim will apply.
pub fn effects(view: &Perception, attack: Attack, me: &Sized, target: &Sized) -> Effects {
    let era = view.era;
    if era.modifiers.is_empty() {
        return Effects::default();
    }
    let all_round = target.formation.is_some_and(|f| era.formation(f).all_round);
    let weapon = match attack {
        Attack::Fire => era.unit_type(me.kind).weapon.map(|w| era.weapon_keys[w.0 as usize].as_str()),
        _ => None,
    };
    let s = Situation {
        attack: Some(attack),
        attacker: party(view, me),
        target: Some(party(view, target)),
        weapon,
        aspect: if all_round { Aspect::Front } else { Aspect::of(target.pos, target.facing, me.pos) },
        range: me.pos.distance(target.pos),
        surprised: false,
        conditions: view.conditions,
        ground: view.ground,
    };
    modifiers::effects(&era.modifiers, &s)
}

pub fn force<'a>(view: &Perception<'a>, u: &Sized) -> Force<'a> {
    let t = view.era.unit_type(u.kind);
    Force {
        men: u.men,
        weapon: t.weapon.map(|w| view.era.weapon(w)),
        melee: t.melee,
        morale: u.morale,
        discipline: t.discipline,
        density: t.density,
        cover: view.era.terrain(view.map.terrain_at(u.pos)).cover,
        armor: t.armor,
        elevation: view.map.height_at(u.pos),
        lethality: Fx::ONE,
    }
}

/// Enemy morale isn't visible, only its behaviour. Estimate from its state.
pub fn guess_morale(state: MoraleState) -> Fx {
    match state {
        MoraleState::Steady => Fx::ratio(7, 10),
        MoraleState::Shaken => Fx::ratio(5, 10),
        MoraleState::Wavering => Fx::ratio(32, 100),
        MoraleState::Routing => Fx::ratio(15, 100),
    }
}

/// How attractive it is for `me` to attack `enemy`: the predicted odds ratio, with
/// bonuses for hitting a flank or a wavering unit and a penalty for distance.
/// Higher is better; below 1 means the fight is expected to go badly.
pub fn attack_score(view: &Perception, me: &Sized, enemy: &Sized) -> Fx {
    let t = view.era.unit_type(me.kind);
    let (a, b) = (force(view, me), force(view, enemy));
    let rules = &view.era.rules;
    let mut score = if t.engage_range > Fx::ZERO && !me.out_of_ammo {
        let a = Force { lethality: effects(view, Attack::Fire, me, enemy).lethality, ..a };
        let b = Force { lethality: effects(view, Attack::Fire, enemy, me).lethality, ..b };
        odds::firefight(&a, &b, t.engage_range, rules).ratio()
    } else {
        let a = Force { melee: a.melee * effects(view, Attack::Melee, me, enemy).power, ..a };
        let b = Force { melee: b.melee * effects(view, Attack::Melee, enemy, me).power, ..b };
        let mut o = odds::melee(&a, &b, rules).ratio();
        // Charges are decided by shock: count the impact.
        if t.charge_impact > Fx::ZERO {
            o *= Fx::ONE + t.charge_impact * effects(view, Attack::Charge, me, enemy).impact * 2;
        }
        o
    }
    .min(Fx::from_int(20));

    match Aspect::of(enemy.pos, enemy.facing, me.pos) {
        Aspect::Front => {}
        Aspect::Flank => score *= Fx::ratio(16, 10),
        Aspect::Rear => score *= Fx::from_int(2),
    }
    score *= match enemy.state {
        MoraleState::Steady => Fx::ONE,
        MoraleState::Shaken => Fx::ratio(13, 10),
        MoraleState::Wavering => Fx::ratio(17, 10),
        MoraleState::Routing => Fx::from_int(3),
    };
    // Guns are prized targets for cavalry; formed infantry is not.
    let enemy_role = role(view.era.unit_type(enemy.kind));
    if role(t) == Role::Mounted {
        if enemy_role == Role::Guns {
            score *= Fx::from_int(2);
        }
        if enemy_role == Role::Foot && enemy.state == MoraleState::Steady {
            score *= Fx::ratio(6, 10);
        }
    }
    let km = me.pos.distance(enemy.pos) / 1000;
    score / (Fx::ONE + km)
}
