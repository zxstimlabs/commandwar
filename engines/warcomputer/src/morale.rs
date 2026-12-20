use cw_math::Fx;
use serde::{Deserialize, Serialize};

use crate::{Aspect, CombatRules, MoraleRules};

/// What a unit's morale lets it do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum MoraleState {
    /// Fights at full effect.
    Steady,
    /// Fights less well.
    Shaken,
    /// Fights badly and will not advance or attack.
    Wavering,
    /// Runs from the enemy and ignores orders.
    Routing,
}

impl MoraleState {
    /// Multiplier on fire and melee output.
    pub fn effectiveness(self) -> Fx {
        match self {
            MoraleState::Steady => Fx::ONE,
            MoraleState::Shaken => Fx::ratio(8, 10),
            MoraleState::Wavering => Fx::ratio(55, 100),
            MoraleState::Routing => Fx::ZERO,
        }
    }

    /// Whether the unit will obey an order to advance or attack.
    pub fn will_advance(self) -> bool {
        matches!(self, MoraleState::Steady | MoraleState::Shaken)
    }
}

/// Morale state from the morale value. A routing unit stays routing until morale
/// climbs back above `rally_above` (hysteresis), so units don't flicker between states.
pub fn morale_state(morale: Fx, was_routing: bool, rules: &MoraleRules) -> MoraleState {
    if was_routing && morale < rules.rally_above {
        return MoraleState::Routing;
    }
    if morale < rules.rout_below {
        MoraleState::Routing
    } else if morale < rules.wavering_below {
        MoraleState::Wavering
    } else if morale < rules.shaken_below {
        MoraleState::Shaken
    } else {
        MoraleState::Steady
    }
}

/// Everything that decides how much a blow hurts a unit's morale.
#[derive(Clone, Copy, Debug)]
pub struct ShockInput {
    /// Casualties just suffered.
    pub losses: u32,
    /// Strength before those casualties.
    pub men_before: u32,
    /// The weapon's shock multiplier (1 for melee).
    pub weapon_shock: Fx,
    /// Where the blow landed.
    pub aspect: Aspect,
    /// Friendly units close by.
    pub supported: bool,
    /// The victim's height minus the attacker's height, in metres. Holding higher
    /// ground steadies a unit.
    pub height_advantage: Fx,
    /// Unit training and cohesion, 0..1. Veterans shrug off what breaks recruits.
    pub discipline: Fx,
}

/// Morale lost from casualties.
pub fn casualty_shock(input: &ShockInput, rules: &CombatRules) -> Fx {
    shock_from_losses(Fx::from_int(i64::from(input.losses)), input, rules)
}

/// Like `casualty_shock`, with fractional (expected) losses; `input.losses` is ignored.
pub(crate) fn shock_from_losses(losses: Fx, input: &ShockInput, rules: &CombatRules) -> Fx {
    if losses <= Fx::ZERO || input.men_before == 0 {
        return Fx::ZERO;
    }
    let pct_lost = losses * 100 / i64::from(input.men_before);
    let mut shock = pct_lost * rules.morale.loss_shock * input.weapon_shock;
    shock *= input.aspect.multiplier(rules);
    shock *= discipline_factor(input.discipline);
    if input.supported {
        shock *= Fx::ONE - rules.morale.support_reduction;
    }
    // Higher ground reduces shock (factor < 1 when the victim is higher).
    let e = &rules.elevation;
    shock * e.factor(-e.resolve_per_10m, input.height_advantage)
}

/// 1.3 for a rabble (0) down to 0.7 for the best troops (1).
pub fn discipline_factor(discipline: Fx) -> Fx {
    Fx::ratio(13, 10) - Fx::ratio(6, 10) * discipline.clamp01()
}

/// Conditions for morale recovery over a span of time.
#[derive(Clone, Copy, Debug)]
pub struct RecoveryInput {
    pub seconds: Fx,
    /// Hit recently (see `MoraleRules::calm_after_secs`). No recovery under fire.
    pub under_fire: bool,
    /// An enemy is close. A routing unit can't recover while pursued.
    pub enemy_near: bool,
    pub routing: bool,
    /// Within reach of the army's general.
    pub leader_near: bool,
    /// The unit's maximum morale (its type's starting morale).
    pub cap: Fx,
}

/// Morale after recovering for `input.seconds`.
pub fn recover(morale: Fx, input: &RecoveryInput, rules: &MoraleRules) -> Fx {
    if input.under_fire || (input.routing && input.enemy_near) || morale >= input.cap {
        return morale;
    }
    let mut rate = rules.recovery_per_min * input.seconds / 60;
    if input.leader_near {
        rate *= rules.leader_recovery_mult;
    }
    (morale + rate).min(input.cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(losses: u32) -> ShockInput {
        ShockInput {
            losses,
            men_before: 500,
            weapon_shock: Fx::ONE,
            aspect: Aspect::Front,
            supported: false,
            height_advantage: Fx::ZERO,
            discipline: Fx::HALF,
        }
    }

    #[test]
    fn states_with_hysteresis() {
        let r = MoraleRules::default();
        assert_eq!(morale_state(Fx::ratio(7, 10), false, &r), MoraleState::Steady);
        assert_eq!(morale_state(Fx::ratio(5, 10), false, &r), MoraleState::Shaken);
        assert_eq!(morale_state(Fx::ratio(3, 10), false, &r), MoraleState::Wavering);
        assert_eq!(morale_state(Fx::ratio(2, 10), false, &r), MoraleState::Routing);
        // A routing unit at 0.45 is still routing; a steady one at 0.45 is shaken.
        assert_eq!(morale_state(Fx::ratio(45, 100), true, &r), MoraleState::Routing);
        assert_eq!(morale_state(Fx::ratio(45, 100), false, &r), MoraleState::Shaken);
        assert_eq!(morale_state(Fx::ratio(55, 100), true, &r), MoraleState::Shaken);
    }

    #[test]
    fn shock_scales_with_aspect_support_and_height() {
        let rules = CombatRules::default();
        // 5 % losses, average discipline: 5 * 0.025 = 0.125.
        let base = casualty_shock(&input(25), &rules);
        assert!((base.to_f64() - 0.125).abs() < 1e-6, "{base}");

        let flank = casualty_shock(&ShockInput { aspect: Aspect::Flank, ..input(25) }, &rules);
        let rear = casualty_shock(&ShockInput { aspect: Aspect::Rear, ..input(25) }, &rules);
        assert!(flank > base && rear > flank);

        let supported = casualty_shock(&ShockInput { supported: true, ..input(25) }, &rules);
        assert!(supported < base);

        let uphill = casualty_shock(&ShockInput { height_advantage: Fx::from_int(20), ..input(25) }, &rules);
        assert!(uphill < base);

        let veterans = casualty_shock(&ShockInput { discipline: Fx::ONE, ..input(25) }, &rules);
        assert!(veterans < base);
    }

    #[test]
    fn recovery_needs_calm() {
        let r = MoraleRules::default();
        let calm = RecoveryInput {
            seconds: Fx::from_int(60),
            under_fire: false,
            enemy_near: false,
            routing: false,
            leader_near: false,
            cap: Fx::ratio(8, 10),
        };
        let m = Fx::HALF;
        assert_eq!(recover(m, &calm, &r), m + r.recovery_per_min);
        assert_eq!(recover(m, &RecoveryInput { under_fire: true, ..calm }, &r), m);
        assert_eq!(
            recover(m, &RecoveryInput { leader_near: true, ..calm }, &r),
            m + r.recovery_per_min * r.leader_recovery_mult
        );
        assert_eq!(recover(Fx::ratio(79, 100), &calm, &r), Fx::ratio(8, 10));
        assert_eq!(recover(m, &RecoveryInput { routing: true, enemy_near: true, ..calm }, &r), m);
    }
}
