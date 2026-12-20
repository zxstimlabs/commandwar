use cw_math::{Fx, Rng, Vec2};
use serde::{Deserialize, Serialize};

use crate::{CombatRules, Rules, WeaponProfile};

/// Which side of a unit a blow lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Aspect {
    Front,
    Flank,
    Rear,
}

impl Aspect {
    /// Where an attack from `attacker_pos` lands on a unit at `target_pos` facing
    /// `target_facing` (a unit vector). Front is ±60° of the facing, rear is the
    /// opposite 120°, and the rest is flank.
    pub fn of(target_pos: Vec2, target_facing: Vec2, attacker_pos: Vec2) -> Aspect {
        let dir = (attacker_pos - target_pos).normalize_or_zero();
        let d = target_facing.dot(dir);
        if d >= Fx::HALF {
            Aspect::Front
        } else if d <= -Fx::HALF {
            Aspect::Rear
        } else {
            Aspect::Flank
        }
    }

    pub fn multiplier(self, rules: &CombatRules) -> Fx {
        match self {
            Aspect::Front => Fx::ONE,
            Aspect::Flank => rules.flank_mult,
            Aspect::Rear => rules.rear_mult,
        }
    }
}

/// Casualties split by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Losses {
    pub killed: u32,
    pub wounded: u32,
    /// Taken prisoner or scattered, mostly while routing.
    pub captured: u32,
}

impl Losses {
    pub fn total(&self) -> u32 {
        self.killed + self.wounded + self.captured
    }

    pub fn add(&mut self, o: Losses) {
        self.killed += o.killed;
        self.wounded += o.wounded;
        self.captured += o.captured;
    }
}

/// Splits battle casualties into killed and wounded.
pub fn split_hits(hits: u32, rules: &CombatRules, rng: &mut Rng) -> Losses {
    let killed = rng.round_stochastic(rules.killed_ratio * i64::from(hits)).min(hits);
    Losses { killed, wounded: hits - killed, captured: 0 }
}

/// Splits men caught in a pursuit into killed and captured.
pub fn split_pursuit(caught: u32, rules: &CombatRules, rng: &mut Rng) -> Losses {
    let killed = rng.round_stochastic(Fx::from_int(i64::from(caught)) * rules.pursuit_killed_ratio).min(caught);
    Losses { killed, wounded: 0, captured: caught - killed }
}

/// Random spread around an expected value: uniform between (1 − randomness) and
/// (1 + randomness) times it, mean 1. Then rounded stochastically to whole men.
fn noisy_count(expected: Fx, rules: &CombatRules, rng: &mut Rng) -> u32 {
    let r = rules.randomness;
    let v = expected * ((Fx::ONE - r) + rng.unit() * (r * 2));
    rng.round_stochastic(v)
}

/// One unit firing at another for a span of time.
#[derive(Clone, Copy, Debug)]
pub struct FireInput<'a> {
    pub weapon: &'a WeaponProfile,
    /// Men in the firing unit.
    pub men: u32,
    pub range: Fx,
    pub seconds: Fx,
    /// Morale and readiness multiplier, 0..1.
    pub effectiveness: Fx,
    /// Firer's height minus the target's height, in metres.
    pub height_diff: Fx,
    /// Target's protection from terrain, 0 (open) to 1 (untouchable).
    pub target_cover: Fx,
    /// Target's shields and body armour, 0..1; reduced by the weapon's penetration.
    pub target_armor: Fx,
    /// How packed the target is: 1 for a line, more for columns and cavalry.
    pub target_density: Fx,
}

/// Expected casualties without randomness. The AI uses this to weigh options.
pub fn expected_fire(f: &FireInput, rules: &Rules) -> Fx {
    let lethality = f.weapon.lethality_at(f.range);
    if lethality.is_zero() || f.men == 0 || f.weapon.men_per_shooter <= Fx::ZERO {
        return Fx::ZERO;
    }
    let shooters = Fx::from_int(i64::from(f.men)) / f.weapon.men_per_shooter;
    let shots = shooters * f.weapon.rate_per_min * f.seconds / 60;
    let e = &rules.elevation;
    let armor = f.target_armor.clamp01() * (Fx::ONE - f.weapon.penetration.clamp01());
    shots
        * lethality
        * f.effectiveness
        * (Fx::ONE - f.target_cover.clamp01())
        * (Fx::ONE - armor)
        * f.target_density
        * e.factor(e.fire_per_10m, f.height_diff)
}

/// Casualties caused by fire, with randomness.
pub fn resolve_fire(f: &FireInput, rules: &Rules, rng: &mut Rng) -> u32 {
    let expected = expected_fire(f, rules);
    noisy_count(expected, &rules.combat, rng)
}

/// One side of a melee.
#[derive(Clone, Copy, Debug)]
pub struct Combatant {
    pub men: u32,
    /// Melee value per man (1.0 = line infantry).
    pub melee: Fx,
    /// Morale multiplier, 0..1.
    pub effectiveness: Fx,
    /// Height above sea level, in metres.
    pub elevation: Fx,
    /// Where this unit is being struck from.
    pub struck_on: Aspect,
    /// Terrain protection, 0..1. Counts in melee as `CombatRules::melee_cover` of it.
    pub cover: Fx,
    /// Shields and body armour, 0..1. Counts in full.
    pub armor: Fx,
}

impl Combatant {
    fn power_against(&self, other: &Combatant, rules: &Rules) -> Fx {
        let e = &rules.elevation;
        Fx::from_int(i64::from(self.men))
            * self.melee
            * self.effectiveness
            * e.factor(e.melee_per_10m, self.elevation - other.elevation)
    }
}

/// Expected melee casualties per side over `seconds`: `(on_a, on_b)`.
pub fn expected_melee(a: &Combatant, b: &Combatant, seconds: Fx, rules: &Rules) -> (Fx, Fx) {
    let c = &rules.combat;
    let rate = c.melee_rate_per_min * seconds / 60;
    let hit = |striker: &Combatant, victim: &Combatant| {
        striker.power_against(victim, rules)
            * rate
            * victim.struck_on.multiplier(c)
            * (Fx::ONE - victim.cover.clamp01() * c.melee_cover)
            * (Fx::ONE - victim.armor.clamp01())
    };
    (hit(b, a), hit(a, b))
}

/// Melee casualties with randomness: `(on_a, on_b)`.
pub fn resolve_melee(a: &Combatant, b: &Combatant, seconds: Fx, rules: &Rules, rng: &mut Rng) -> (u32, u32) {
    let (on_a, on_b) = expected_melee(a, b, seconds, rules);
    let on_a = noisy_count(on_a, &rules.combat, rng).min(a.men);
    let on_b = noisy_count(on_b, &rules.combat, rng).min(b.men);
    (on_a, on_b)
}

/// The moment a charge strikes home.
#[derive(Clone, Copy, Debug)]
pub struct ChargeInput {
    /// The charging unit type's impact (morale damage on contact).
    pub impact: Fx,
    pub effectiveness: Fx,
    /// Charger's height minus the defender's height. Charging uphill blunts it.
    pub height_diff: Fx,
    pub struck_on: Aspect,
    pub defender_discipline: Fx,
}

/// One-off morale shock dealt to the defender when a charge makes contact.
pub fn charge_shock(c: &ChargeInput, rules: &Rules) -> Fx {
    let e = &rules.elevation;
    c.impact
        * c.effectiveness
        * e.factor(e.melee_per_10m, c.height_diff)
        * c.struck_on.multiplier(&rules.combat)
        * crate::morale::discipline_factor(c.defender_discipline, &rules.morale)
}

/// Prisoners taken from a routing unit by a pursuer over `seconds`.
pub fn resolve_pursuit(
    pursuer_men: u32,
    pursuit: Fx,
    victim_men: u32,
    seconds: Fx,
    rules: &CombatRules,
    rng: &mut Rng,
) -> u32 {
    let expected = Fx::from_int(i64::from(pursuer_men)) * pursuit * rules.pursuit_rate_per_min * seconds / 60;
    noisy_count(expected, rules, rng).min(victim_men)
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

    fn volley(w: &WeaponProfile) -> FireInput<'_> {
        FireInput {
            weapon: w,
            men: 600,
            range: Fx::from_int(100),
            seconds: Fx::from_int(60),
            effectiveness: Fx::ONE,
            height_diff: Fx::ZERO,
            target_cover: Fx::ZERO,
            target_armor: Fx::ZERO,
            target_density: Fx::ONE,
        }
    }

    #[test]
    fn aspect_from_geometry() {
        let pos = Vec2::from_int(0, 0);
        let north = Vec2::from_int(0, -1);
        assert_eq!(Aspect::of(pos, north, Vec2::from_int(0, -100)), Aspect::Front);
        assert_eq!(Aspect::of(pos, north, Vec2::from_int(100, 0)), Aspect::Flank);
        assert_eq!(Aspect::of(pos, north, Vec2::from_int(10, 100)), Aspect::Rear);
    }

    #[test]
    fn expected_fire_matches_hand_calculation() {
        let rules = Rules::default();
        let w = musket();
        // 600 men * 2 shots * 0.03 lethality at 100 m = 36 per minute.
        let close = |a: Fx, b: f64| (a.to_f64() - b).abs() < 1e-5;
        assert!(close(expected_fire(&volley(&w), &rules), 36.0));
        let woods = FireInput { target_cover: Fx::HALF, ..volley(&w) };
        assert!(close(expected_fire(&woods, &rules), 18.0));
        let downhill = FireInput { height_diff: Fx::from_int(20), ..volley(&w) };
        assert!(expected_fire(&downhill, &rules) > Fx::from_int(37));
        let out_of_range = FireInput { range: Fx::from_int(300), ..volley(&w) };
        assert_eq!(expected_fire(&out_of_range, &rules), Fx::ZERO);
        // Armour stops a share of hits; penetration gives some of it back.
        let armored = FireInput { target_armor: Fx::HALF, ..volley(&w) };
        assert!(close(expected_fire(&armored, &rules), 18.0));
        let pilum = WeaponProfile { penetration: Fx::HALF, ..w.clone() };
        let pierced = FireInput { weapon: &pilum, target_armor: Fx::HALF, ..volley(&w) };
        assert!(close(expected_fire(&pierced, &rules), 27.0));
    }

    #[test]
    fn random_fire_averages_to_expected() {
        let rules = Rules::default();
        let w = musket();
        let mut rng = Rng::new(1, 0);
        let f = FireInput { seconds: Fx::ONE, ..volley(&w) };
        let total: u32 = (0..6000).map(|_| resolve_fire(&f, &rules, &mut rng)).sum();
        // 0.6 expected per second over 6000 seconds = 3600.
        assert!((3450..3750).contains(&total), "{total}");
    }

    #[test]
    fn same_seed_same_battle() {
        let rules = Rules::default();
        let w = musket();
        let run = || {
            let mut rng = Rng::new(99, 3);
            (0..100).map(|_| resolve_fire(&volley(&w), &rules, &mut rng)).collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn melee_favours_the_high_ground_and_flank_attacks() {
        let rules = Rules::default();
        let side = |elevation: i64, struck_on| Combatant {
            men: 500,
            melee: Fx::ONE,
            effectiveness: Fx::ONE,
            elevation: Fx::from_int(elevation),
            struck_on,
            cover: Fx::ZERO,
            armor: Fx::ZERO,
        };
        let minute = Fx::from_int(60);
        let (on_a, on_b) = expected_melee(&side(0, Aspect::Front), &side(0, Aspect::Front), minute, &rules);
        assert_eq!(on_a, on_b);
        let (on_low, on_high) = expected_melee(&side(0, Aspect::Front), &side(20, Aspect::Front), minute, &rules);
        assert!(on_low > on_high);
        let (_, on_flanked) = expected_melee(&side(0, Aspect::Front), &side(0, Aspect::Flank), minute, &rules);
        assert!(on_flanked > on_b);
        let armored = Combatant { armor: Fx::HALF, ..side(0, Aspect::Front) };
        let (_, on_armored) = expected_melee(&side(0, Aspect::Front), &armored, minute, &rules);
        assert!(on_armored < on_b);
    }

    #[test]
    fn charges_hit_harder_downhill_and_in_the_rear() {
        let rules = Rules::default();
        let c = ChargeInput {
            impact: Fx::ratio(3, 10),
            effectiveness: Fx::ONE,
            height_diff: Fx::ZERO,
            struck_on: Aspect::Front,
            defender_discipline: Fx::HALF,
        };
        let level = charge_shock(&c, &rules);
        assert!(charge_shock(&ChargeInput { height_diff: Fx::from_int(-20), ..c }, &rules) < level);
        assert!(charge_shock(&ChargeInput { struck_on: Aspect::Rear, ..c }, &rules) > level);
    }
}
