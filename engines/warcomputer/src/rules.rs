use cw_math::Fx;
use serde::{Deserialize, Serialize};

/// A weapon as WarComputer sees it. Eras define these in data files: a pike,
/// a musket, a rifle and a machine gun differ only in their numbers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WeaponProfile {
    pub name: String,
    /// Shots per firing element per minute.
    pub rate_per_min: Fx,
    /// Men per firing element: 1 for small arms, the crew size for a gun.
    #[serde(default = "one")]
    pub men_per_shooter: Fx,
    /// `(range in metres, expected casualties per shot)`, sorted by range and
    /// interpolated linearly. Beyond the last point the weapon cannot hit.
    /// Values above 1 are allowed (canister at close range).
    pub lethality: Vec<(Fx, Fx)>,
    /// Multiplies the morale shock of casualties this weapon causes. Artillery
    /// frightens more than musketry for the same losses.
    #[serde(default = "one")]
    pub shock: Fx,
    /// Shots each man carries; none means effectively unlimited for one battle.
    #[serde(default)]
    pub ammo: Option<Fx>,
    /// Can be used while advancing (javelins and pila thrown on the run).
    #[serde(default)]
    pub on_the_move: bool,
    /// Share of the target's armour this weapon ignores, 0..1.
    #[serde(default)]
    pub penetration: Fx,
}

impl WeaponProfile {
    pub fn max_range(&self) -> Fx {
        self.lethality.last().map_or(Fx::ZERO, |p| p.0)
    }

    /// Expected casualties per shot at `range`.
    pub fn lethality_at(&self, range: Fx) -> Fx {
        let pts = &self.lethality;
        match pts.first() {
            None => return Fx::ZERO,
            Some(&(r0, v0)) if range <= r0 => return v0,
            _ => {}
        }
        for w in pts.windows(2) {
            let (r0, v0) = w[0];
            let (r1, v1) = w[1];
            if range <= r1 {
                let span = r1 - r0;
                if span.is_zero() {
                    return v1;
                }
                return v0.lerp(v1, (range - r0) / span);
            }
        }
        Fx::ZERO
    }
}

/// Era-wide rules for WarComputer. Every field has a default, so era files
/// only list what they change.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CombatRules {
    /// Share of casualties killed outright; the rest are wounded.
    pub killed_ratio: Fx,
    /// Casualties inflicted per man per minute in melee at melee value 1.0.
    pub melee_rate_per_min: Fx,
    /// Men caught per pursuing man per minute (times the pursuer's `pursuit`) when
    /// running down a routing unit.
    pub pursuit_rate_per_min: Fx,
    /// Share of men caught in pursuit who are killed; the rest are taken prisoner.
    /// Ancient pursuits were slaughters; later armies took prisoners.
    pub pursuit_killed_ratio: Fx,
    /// Morale shock multiplier for melee casualties (cold steel frightens more than
    /// the same losses to musketry).
    pub melee_shock: Fx,
    /// Damage and shock multipliers for hits on a unit's flank or rear.
    pub flank_mult: Fx,
    pub rear_mult: Fx,
    pub elevation: ElevationRules,
    pub morale: MoraleRules,
}

impl Default for CombatRules {
    fn default() -> Self {
        CombatRules {
            killed_ratio: Fx::ratio(1, 4),
            melee_rate_per_min: Fx::ratio(3, 100),
            pursuit_rate_per_min: Fx::ratio(2, 100),
            pursuit_killed_ratio: Fx::ZERO,
            melee_shock: Fx::ratio(15, 10),
            flank_mult: Fx::ratio(16, 10),
            rear_mult: Fx::ratio(22, 10),
            elevation: ElevationRules::default(),
            morale: MoraleRules::default(),
        }
    }
}

/// How height differences change combat. "Per 10 m" values scale with the height
/// difference and are capped by `max_effect`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ElevationRules {
    /// Lethality bonus for firing downhill (penalty uphill), per 10 m of height.
    pub fire_per_10m: Fx,
    /// Charge impact and melee power change per 10 m (attacking downhill is stronger).
    pub melee_per_10m: Fx,
    /// Shock reduction for a defender on higher ground, per 10 m.
    pub resolve_per_10m: Fx,
    /// Cap on any single elevation effect, as a fraction (0.3 means ±30 %).
    pub max_effect: Fx,
}

impl Default for ElevationRules {
    fn default() -> Self {
        ElevationRules {
            fire_per_10m: Fx::ratio(6, 100),
            melee_per_10m: Fx::ratio(10, 100),
            resolve_per_10m: Fx::ratio(5, 100),
            max_effect: Fx::ratio(3, 10),
        }
    }
}

impl ElevationRules {
    /// `1 + per_10m * height_diff / 10`, capped to `1 ± max_effect`.
    pub fn factor(&self, per_10m: Fx, height_diff: Fx) -> Fx {
        let effect = (per_10m * height_diff / 10).clamp(-self.max_effect, self.max_effect);
        Fx::ONE + effect
    }
}

/// Morale thresholds and dynamics. Morale is 0..1; each unit starts at its type's
/// `morale` and can recover up to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MoraleRules {
    /// Below this a unit is Shaken: it fights less well.
    pub shaken_below: Fx,
    /// Below this a unit Wavers: it fights badly and refuses to advance.
    pub wavering_below: Fx,
    /// Below this a unit Routs: it runs and takes no orders.
    pub rout_below: Fx,
    /// A routing unit rallies once morale recovers above this.
    pub rally_above: Fx,
    /// Morale lost per 1 % of current strength lost.
    pub loss_shock: Fx,
    /// Morale regained per minute when not under fire.
    pub recovery_per_min: Fx,
    /// Recovery multiplier within `leader_radius` of the army's general.
    pub leader_recovery_mult: Fx,
    pub leader_radius: Fx,
    /// Shock reduction (0..1) for a unit with friendly units within `support_radius`.
    pub support_reduction: Fx,
    pub support_radius: Fx,
    /// One-off shock to friendly units within `support_radius` when a unit routs.
    pub rout_contagion: Fx,
    /// Seconds without being hit before a unit counts as no longer under fire.
    pub calm_after_secs: Fx,
}

impl Default for MoraleRules {
    fn default() -> Self {
        MoraleRules {
            shaken_below: Fx::ratio(6, 10),
            wavering_below: Fx::ratio(4, 10),
            rout_below: Fx::ratio(25, 100),
            rally_above: Fx::ratio(5, 10),
            loss_shock: Fx::ratio(25, 1000),
            recovery_per_min: Fx::ratio(4, 100),
            leader_recovery_mult: Fx::from_int(2),
            leader_radius: Fx::from_int(600),
            support_reduction: Fx::ratio(25, 100),
            support_radius: Fx::from_int(300),
            rout_contagion: Fx::ratio(8, 100),
            calm_after_secs: Fx::from_int(30),
        }
    }
}

fn one() -> Fx {
    Fx::ONE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn musket() -> WeaponProfile {
        WeaponProfile {
            name: "musket".into(),
            rate_per_min: Fx::from_int(2),
            men_per_shooter: Fx::ONE,
            lethality: vec![
                (Fx::ZERO, Fx::ratio(6, 100)),
                (Fx::from_int(100), Fx::ratio(2, 100)),
                (Fx::from_int(200), Fx::ratio(1, 200)),
            ],
            shock: Fx::ONE,
            ammo: None,
            on_the_move: false,
            penetration: Fx::ZERO,
        }
    }

    #[test]
    fn lethality_curve() {
        let w = musket();
        assert_eq!(w.max_range(), Fx::from_int(200));
        assert_eq!(w.lethality_at(Fx::ZERO), Fx::ratio(6, 100));
        assert_eq!(w.lethality_at(Fx::from_int(50)), Fx::ratio(4, 100));
        assert_eq!(w.lethality_at(Fx::from_int(100)), Fx::ratio(2, 100));
        assert_eq!(w.lethality_at(Fx::from_int(201)), Fx::ZERO);
    }

    #[test]
    fn elevation_factor_is_capped() {
        let e = ElevationRules::default();
        assert_eq!(e.factor(e.fire_per_10m, Fx::from_int(10)), Fx::ONE + e.fire_per_10m);
        assert_eq!(e.factor(e.fire_per_10m, Fx::from_int(500)), Fx::ONE + e.max_effect);
        assert_eq!(e.factor(e.fire_per_10m, Fx::from_int(-500)), Fx::ONE - e.max_effect);
    }
}
