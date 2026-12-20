//! Odds and combat power: what WarComputer predicts before a fight. WarBrain uses
//! these to decide whether to attack, hold or pull back, so its judgement
//! always matches the rules that will actually resolve the fight.

use cw_math::Fx;

use crate::morale::{ShockInput, shock_from_losses};
use crate::{Aspect, Combatant, FireInput, Rules, WeaponProfile, expected_fire, expected_melee};

/// A unit as the odds calculator sees it.
#[derive(Clone, Copy, Debug)]
pub struct Force<'a> {
    pub men: u32,
    pub weapon: Option<&'a WeaponProfile>,
    pub melee: Fx,
    pub morale: Fx,
    pub discipline: Fx,
    /// How packed the unit is as a target (see `FireInput::target_density`).
    pub density: Fx,
    pub cover: Fx,
    pub armor: Fx,
    pub elevation: Fx,
    /// Multiplies its fire's lethality, from modifiers (see `modifiers::effects`).
    pub lethality: Fx,
}

/// Predicted course of a fight between A and B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Odds {
    pub a_losses_per_min: Fx,
    pub b_losses_per_min: Fx,
    /// Minutes until each side is expected to rout; `Fx::MAX` if it never would.
    pub a_breaks_after: Fx,
    pub b_breaks_after: Fx,
}

impl Odds {
    /// How much longer A holds out than B: above 1 favours A.
    pub fn ratio(&self) -> Fx {
        if self.a_breaks_after == Fx::MAX && self.b_breaks_after == Fx::MAX {
            return Fx::ONE;
        }
        if self.b_breaks_after.is_zero() {
            return Fx::MAX;
        }
        self.a_breaks_after / self.b_breaks_after
    }

    pub fn favours_a(&self) -> bool {
        self.a_breaks_after > self.b_breaks_after
    }
}

fn minutes_to_break(f: &Force, losses_per_min: Fx, weapon_shock: Fx, height_adv: Fx, rules: &Rules) -> Fx {
    let shock = shock_from_losses(
        losses_per_min,
        &ShockInput {
            losses: 0,
            men_before: f.men,
            weapon_shock,
            aspect: Aspect::Front,
            supported: false,
            height_advantage: height_adv,
            discipline: f.discipline,
        },
        rules,
    );
    let margin = f.morale - rules.morale.rout_below;
    if margin <= Fx::ZERO {
        return Fx::ZERO;
    }
    if shock.is_zero() { Fx::MAX } else { margin / shock }
}

fn fire_per_min(shooter: &Force, target: &Force, range: Fx, rules: &Rules) -> (Fx, Fx) {
    match shooter.weapon {
        None => (Fx::ZERO, Fx::ONE),
        Some(w) => {
            let input = FireInput {
                weapon: w,
                men: shooter.men,
                range,
                seconds: Fx::from_int(60),
                effectiveness: crate::morale_state(shooter.morale, false, &rules.morale).effectiveness(&rules.morale)
                    * shooter.lethality,
                height_diff: shooter.elevation - target.elevation,
                target_cover: target.cover,
                target_armor: target.armor,
                target_density: target.density,
            };
            (expected_fire(&input, rules), w.shock)
        }
    }
}

/// Two units trading fire at `range`, front to front.
pub fn firefight(a: &Force, b: &Force, range: Fx, rules: &Rules) -> Odds {
    let (on_b, a_shock) = fire_per_min(a, b, range, rules);
    let (on_a, b_shock) = fire_per_min(b, a, range, rules);
    Odds {
        a_losses_per_min: on_a,
        b_losses_per_min: on_b,
        a_breaks_after: minutes_to_break(a, on_a, b_shock, a.elevation - b.elevation, rules),
        b_breaks_after: minutes_to_break(b, on_b, a_shock, b.elevation - a.elevation, rules),
    }
}

/// A frontal melee between two units.
pub fn melee(a: &Force, b: &Force, rules: &Rules) -> Odds {
    let c = |f: &Force| Combatant {
        men: f.men,
        melee: f.melee,
        effectiveness: crate::morale_state(f.morale, false, &rules.morale).effectiveness(&rules.morale),
        elevation: f.elevation,
        struck_on: Aspect::Front,
        cover: f.cover,
        armor: f.armor,
    };
    let (on_a, on_b) = expected_melee(&c(a), &c(b), Fx::from_int(60), rules);
    Odds {
        a_losses_per_min: on_a,
        b_losses_per_min: on_b,
        a_breaks_after: minutes_to_break(a, on_a, Fx::ONE, a.elevation - b.elevation, rules),
        b_breaks_after: minutes_to_break(b, on_b, Fx::ONE, b.elevation - a.elevation, rules),
    }
}

/// A rough single-number strength for force ratios: men × morale × discipline ×
/// (melee + firepower at 100 m × `CombatRules::power_fire_weight`). With the default
/// weight of 25, a musket line's ~0.06 casualties per man per minute counts about
/// the same as melee value 1.5. Use `firefight`/`melee` for actual matchups.
pub fn power(f: &Force, rules: &Rules) -> Fx {
    let fire_per_man = f.weapon.map_or(Fx::ZERO, |w| {
        let one_man = FireInput {
            weapon: w,
            men: 1,
            range: Fx::from_int(100),
            seconds: Fx::from_int(60),
            effectiveness: Fx::ONE,
            height_diff: Fx::ZERO,
            target_cover: Fx::ZERO,
            target_armor: Fx::ZERO,
            target_density: Fx::ONE,
        };
        expected_fire(&one_man, rules)
    });
    // Armour multiplies staying power: it divides the casualties a unit takes.
    let quality = (Fx::ONE + f.discipline / 2) / (Fx::ONE - f.armor.clamp(Fx::ZERO, Fx::ratio(9, 10)));
    Fx::from_int(i64::from(f.men)) * f.morale * quality * (f.melee + fire_per_man * rules.combat.power_fire_weight)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn musket() -> WeaponProfile {
        WeaponProfile {
            name: "musket".into(),
            rate_per_min: Fx::from_int(2),
            men_per_shooter: Fx::ONE,
            lethality: vec![(Fx::ZERO, Fx::ratio(6, 100)), (Fx::from_int(200), Fx::ZERO)],
            shock: Fx::ONE,
            ammo: None,
            on_the_move: false,
            penetration: Fx::ZERO,
        }
    }

    fn line(w: &WeaponProfile, men: u32) -> Force<'_> {
        Force {
            men,
            weapon: Some(w),
            melee: Fx::ONE,
            morale: Fx::ratio(75, 100),
            discipline: Fx::HALF,
            density: Fx::ONE,
            cover: Fx::ZERO,
            armor: Fx::ZERO,
            elevation: Fx::ZERO,
            lethality: Fx::ONE,
        }
    }

    #[test]
    fn even_fight_is_even() {
        let rules = Rules::default();
        let w = musket();
        let o = firefight(&line(&w, 600), &line(&w, 600), Fx::from_int(100), &rules);
        assert_eq!(o.a_losses_per_min, o.b_losses_per_min);
        assert_eq!(o.ratio(), Fx::ONE);
        // 36 losses/min on 600 men is 6 %/min → 0.15 morale/min; 0.5 margin → ~3.3 min.
        let mins = o.a_breaks_after.to_f64();
        assert!((3.0..3.6).contains(&mins), "{mins}");
    }

    #[test]
    fn numbers_cover_and_height_matter() {
        let rules = Rules::default();
        let w = musket();
        let range = Fx::from_int(100);
        assert!(firefight(&line(&w, 900), &line(&w, 600), range, &rules).favours_a());
        let in_woods = Force { cover: Fx::ratio(4, 10), ..line(&w, 600) };
        assert!(firefight(&in_woods, &line(&w, 600), range, &rules).favours_a());
        let on_hill = Force { elevation: Fx::from_int(25), ..line(&w, 600) };
        assert!(firefight(&on_hill, &line(&w, 600), range, &rules).favours_a());
        assert!(power(&line(&w, 900), &rules) > power(&line(&w, 600), &rules));
    }

    #[test]
    fn melee_odds() {
        let rules = Rules::default();
        let w = musket();
        let cav = Force { melee: Fx::ratio(16, 10), weapon: None, ..line(&w, 400) };
        assert!(melee(&line(&w, 600), &cav, &rules).ratio() > Fx::ZERO);
    }
}
