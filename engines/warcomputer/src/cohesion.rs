//! Cohesion: disorder, fatigue and surprise. How formed, fresh and ready troops
//! are, apart from their morale.

use cw_math::Fx;
use serde::{Deserialize, Serialize};

use crate::weather::WeatherDef;
use crate::{CohesionRules, MoraleRules, discipline_factor};

/// How formed and how fresh a unit is, each 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cohesion {
    /// 0 is in good order, 1 is a mob: just off the march, re-forming, in column.
    pub disorder: Fx,
    /// 0 is fresh, 1 is spent.
    pub fatigue: Fx,
}

/// What a unit did over a span of time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// Standing out of the fight: it rests and dresses its ranks.
    Resting,
    /// Standing under fire, or shooting: it neither tires nor rests.
    Standing,
    Marching,
    /// Charging home or running away.
    Running,
    /// Hand to hand.
    Fighting,
}

impl Cohesion {
    /// Share of its fire it still delivers.
    pub fn fire_factor(self, rules: &CohesionRules) -> Fx {
        (Fx::ONE - self.disorder.clamp01() * rules.disorder_fire) * self.fight_factor(rules)
    }

    /// Share of its weight it still puts into hand-to-hand fighting and charges.
    pub fn melee_factor(self, rules: &CohesionRules) -> Fx {
        (Fx::ONE - self.disorder.clamp01() * rules.disorder_melee) * self.fight_factor(rules)
    }

    fn fight_factor(self, rules: &CohesionRules) -> Fx {
        Fx::ONE - self.fatigue.clamp01() * rules.fatigue_fight
    }

    /// Share of its speed it still has.
    pub fn speed_factor(self, rules: &CohesionRules) -> Fx {
        Fx::ONE - self.fatigue.clamp01() * rules.fatigue_speed
    }

    /// A morale shock as this unit feels it: disordered troops break more easily.
    pub fn shock(self, shock: Fx, rules: &CohesionRules) -> Fx {
        shock * (Fx::ONE + self.disorder.clamp01() * rules.disorder_shock)
    }

    /// The unit takes up a new formation: its ranks are in disorder.
    pub fn re_form(&mut self, rules: &CohesionRules) {
        self.disorder = self.disorder.max(rules.forming_disorder);
    }

    /// Cohesion after `seconds` of `activity`. `floor` is the least disorder its
    /// formation allows (a column is never in battle order). The weather may
    /// tire troops faster, and let them recover slower.
    pub fn update(
        &mut self,
        activity: Activity,
        floor: Fx,
        seconds: Fx,
        weather: Option<&WeatherDef>,
        rules: &CohesionRules,
    ) {
        let (tiring, recovery) = weather.map_or((Fx::ONE, Fx::ONE), |w| (w.fatigue, w.recovery));
        let per_min = |rate: Fx| rate * seconds / 60;
        let floor = match activity {
            Activity::Marching | Activity::Running => floor.max(rules.marching_disorder),
            _ => floor,
        };
        self.disorder =
            if self.disorder > floor { (self.disorder - per_min(rules.reorder_per_min)).max(floor) } else { floor };
        let tiring = match activity {
            Activity::Resting => -rules.rest_per_min * recovery,
            Activity::Standing => Fx::ZERO,
            Activity::Marching => rules.march_fatigue_per_min * tiring,
            Activity::Running => rules.run_fatigue_per_min * tiring,
            Activity::Fighting => rules.fight_fatigue_per_min * tiring,
        };
        self.fatigue = (self.fatigue + per_min(tiring)).clamp01();
    }
}

/// The shock to troops of this discipline when an enemy they hadn't seen falls on
/// them while they weren't already fighting.
pub fn surprise_shock(discipline: Fx, cohesion: &CohesionRules, morale: &MoraleRules) -> Fx {
    cohesion.surprise_shock * discipline_factor(discipline, morale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> CohesionRules {
        CohesionRules {
            marching_disorder: Fx::ratio(3, 10),
            forming_disorder: Fx::ratio(6, 10),
            reorder_per_min: Fx::ratio(3, 10),
            disorder_fire: Fx::HALF,
            disorder_melee: Fx::ratio(4, 10),
            disorder_shock: Fx::HALF,
            march_fatigue_per_min: Fx::ratio(1, 100),
            run_fatigue_per_min: Fx::ratio(5, 100),
            fight_fatigue_per_min: Fx::ratio(4, 100),
            rest_per_min: Fx::ratio(2, 100),
            fatigue_speed: Fx::ratio(3, 10),
            fatigue_fight: Fx::ratio(3, 10),
            surprise_shock: Fx::ratio(15, 100),
        }
    }

    #[test]
    fn nothing_changes_by_default() {
        let r = CohesionRules::default();
        let mut c = Cohesion::default();
        c.update(Activity::Running, Fx::ZERO, Fx::from_int(600), None, &r);
        c.re_form(&r);
        assert_eq!(c, Cohesion::default());
        let tired = Cohesion { disorder: Fx::ONE, fatigue: Fx::ONE };
        assert_eq!(tired.fire_factor(&r), Fx::ONE);
        assert_eq!(tired.melee_factor(&r), Fx::ONE);
        assert_eq!(tired.speed_factor(&r), Fx::ONE);
        assert_eq!(tired.shock(Fx::ratio(7, 100), &r), Fx::ratio(7, 100));
    }

    #[test]
    fn marching_disorders_and_standing_restores() {
        let r = rules();
        let mut c = Cohesion::default();
        c.update(Activity::Marching, Fx::ZERO, Fx::ONE, None, &r);
        assert_eq!(c.disorder, r.marching_disorder);
        assert!(c.fire_factor(&r) < Fx::ONE);
        c.update(Activity::Resting, Fx::ZERO, Fx::from_int(30), None, &r);
        assert_eq!(c.disorder, r.marching_disorder - r.reorder_per_min / 2);
        c.update(Activity::Resting, Fx::ZERO, Fx::from_int(600), None, &r);
        assert_eq!(c.disorder, Fx::ZERO);
        // A column never gets below its own disorder.
        c.update(Activity::Resting, Fx::ratio(4, 10), Fx::from_int(600), None, &r);
        assert_eq!(c.disorder, Fx::ratio(4, 10));
        c.re_form(&r);
        assert_eq!(c.disorder, r.forming_disorder);
    }

    #[test]
    fn running_and_fighting_tire() {
        let r = rules();
        let mut c = Cohesion::default();
        c.update(Activity::Running, Fx::ZERO, Fx::from_int(60), None, &r);
        assert_eq!(c.fatigue, r.run_fatigue_per_min);
        c.update(Activity::Fighting, Fx::ZERO, Fx::from_int(6000), None, &r);
        assert_eq!(c.fatigue, Fx::ONE);
        assert!(c.speed_factor(&r) < Fx::ONE && c.melee_factor(&r) < Fx::ONE);
        c.update(Activity::Resting, Fx::ZERO, Fx::from_int(60), None, &r);
        assert_eq!(c.fatigue, Fx::ONE - r.rest_per_min);
    }

    #[test]
    fn disordered_troops_break_sooner_and_recruits_fear_surprise() {
        let r = rules();
        let shock = Fx::ratio(1, 10);
        let formed = Cohesion::default();
        let mob = Cohesion { disorder: Fx::ONE, fatigue: Fx::ZERO };
        assert!(mob.shock(shock, &r) > formed.shock(shock, &r));
        let m = MoraleRules::default();
        assert!(surprise_shock(Fx::ZERO, &r, &m) > surprise_shock(Fx::ONE, &r, &m));
    }
}
