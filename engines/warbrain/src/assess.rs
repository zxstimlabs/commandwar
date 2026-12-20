//! Judging fights with WarComputer's own odds, so the AI's estimates always
//! match the rules that will resolve the fight.

use cw_math::{Fx, Vec2};
use warcomputer::odds::{self, Force};
use warcomputer::{Aspect, MoraleState};
use warsim::{Perception, UnitClass, UnitTypeId};

/// What the AI knows about a unit, own or enemy, for weighing a fight.
#[derive(Clone, Copy, Debug)]
pub struct Sized {
    pub kind: UnitTypeId,
    pub pos: Vec2,
    pub facing: Vec2,
    pub men: u32,
    pub morale: Fx,
    pub state: MoraleState,
    /// Its missiles are spent (own units only; the enemy's supply is unknown).
    pub out_of_ammo: bool,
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
    let rules = &view.era.combat;
    let mut score = if t.engage_range > Fx::ZERO && !me.out_of_ammo {
        odds::firefight(&a, &b, t.engage_range, rules).ratio()
    } else {
        let mut o = odds::melee(&a, &b, rules).ratio();
        // Charges are decided by shock: count the impact.
        if t.charge_impact > Fx::ZERO {
            o *= Fx::ONE + t.charge_impact * 2;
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
    let enemy_class = view.era.unit_type(enemy.kind).class;
    if t.class == UnitClass::Cavalry {
        if enemy_class == UnitClass::Artillery {
            score *= Fx::from_int(2);
        }
        if enemy_class == UnitClass::Infantry && enemy.state == MoraleState::Steady {
            score *= Fx::ratio(6, 10);
        }
    }
    let km = me.pos.distance(enemy.pos) / 1000;
    score / (Fx::ONE + km)
}
