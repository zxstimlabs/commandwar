//! Intelligence: how well an observer judges what it sees. Positions come with an
//! area of uncertainty, numbers as a range and types as a guess with a confidence,
//! all sharper the closer and more skilled the observer.

use cw_math::Fx;

use crate::IntelRules;

/// How well one sighting judges its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estimate {
    /// Metres the reported position may be off by.
    pub position_error: Fx,
    /// Share of the true strength the reported number may be off by, each way.
    pub strength_spread: Fx,
    /// 0..1: how sure the observer is of the type.
    pub type_confidence: Fx,
}

/// How hard a sighting is, 0..1: the share of its sight range the target stands
/// at, eased by skill (0..1).
pub fn blur(distance: Fx, sight: Fx, skill: Fx) -> Fx {
    let reach = if sight > Fx::ZERO { (distance / sight).clamp01() } else { Fx::ONE };
    reach * (Fx::ONE - skill.clamp01() * Fx::ratio(7, 10))
}

/// How well an observer of `skill` judges a target `distance` metres away, when
/// it could see that target out to `sight` metres.
pub fn estimate(distance: Fx, sight: Fx, skill: Fx, rules: &IntelRules) -> Estimate {
    let b = blur(distance, sight, skill);
    Estimate {
        position_error: distance * rules.position_error * b,
        strength_spread: rules.strength_error * b,
        type_confidence: Fx::ONE - rules.type_error * b,
    }
}

/// The area of uncertainty around a sighting `age_secs` old: the enemy may have
/// moved since.
pub fn aged_error(error: Fx, age_secs: Fx, rules: &IntelRules) -> Fx {
    error + rules.drift * age_secs
}

/// An unconfirmed sighting this old is a lost contact.
pub fn lost(age_secs: Fx, rules: &IntelRules) -> bool {
    age_secs > rules.lost_after
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closer_and_better_observers_judge_better() {
        let r = IntelRules::default();
        let sight = Fx::from_int(1500);
        let far = estimate(Fx::from_int(1400), sight, Fx::ZERO, &r);
        let near = estimate(Fx::from_int(300), sight, Fx::ZERO, &r);
        let scout = estimate(Fx::from_int(1400), sight, Fx::ONE, &r);
        assert!(near.position_error < far.position_error);
        assert!(scout.position_error < far.position_error);
        assert!(near.strength_spread < far.strength_spread);
        assert!(scout.type_confidence > far.type_confidence);
        let touching = estimate(Fx::ZERO, sight, Fx::ZERO, &r);
        assert_eq!((touching.position_error, touching.type_confidence), (Fx::ZERO, Fx::ONE));
    }

    #[test]
    fn sightings_age() {
        let r = IntelRules::default();
        assert!(aged_error(Fx::from_int(50), Fx::from_int(60), &r) > Fx::from_int(50));
        assert!(!lost(r.lost_after, &r));
        assert!(lost(r.lost_after + Fx::ONE, &r));
    }
}
