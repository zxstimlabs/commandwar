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

/// A sighting this clear tells one block from its neighbours (see
/// `IntelRules::resolve`); a fainter one sees only a group.
pub fn resolves(distance: Fx, sight: Fx, skill: Fx, rules: &IntelRules) -> bool {
    blur(distance, sight, skill) <= rules.resolve
}

/// How many blocks a group of `n` seems to hold, as a range. `spread` is how
/// loosely it is judged, a share each way like `Estimate::strength_spread`, and
/// `lean` (−1..1) which way this observer errs. The true count is always in the
/// range, and the range always holds at least two counts, so a group is never
/// certainly one block, or any other number.
pub fn count(n: u32, spread: Fx, lean: Fx) -> (u32, u32) {
    let n = Fx::from_int(i64::from(n.max(1)));
    let spread = spread.clamp01();
    let judged = n + n * lean.clamp(-Fx::ONE, Fx::ONE) * spread * Fx::HALF;
    let low = (judged - judged * spread).floor_int().max(1);
    let high = (-(-(judged + judged * spread)).floor_int()).max(low + 1);
    let fit = |v: i64| v.clamp(1, i64::from(u32::MAX)) as u32;
    (fit(low), fit(high))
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
    fn only_clear_sightings_tell_blocks_apart() {
        let r = IntelRules { resolve: Fx::ratio(3, 10), ..IntelRules::default() };
        let sight = Fx::from_int(1000);
        assert!(resolves(Fx::from_int(250), sight, Fx::ZERO, &r));
        assert!(!resolves(Fx::from_int(400), sight, Fx::ZERO, &r));
        assert!(resolves(Fx::from_int(400), sight, Fx::ONE, &r), "a scout tells them apart further off");
        let all = IntelRules::default();
        assert!(resolves(sight, sight, Fx::ZERO, &all), "by default every sighting tells blocks apart");
    }

    #[test]
    fn a_count_holds_the_truth_and_never_one_number() {
        for n in 1..=12 {
            for spread in [0, 1, 3, 5, 10].map(|k| Fx::ratio(k, 10)) {
                for lean in [-10, -3, 0, 4, 10].map(|k| Fx::ratio(k, 10)) {
                    let (low, high) = count(n, spread, lean);
                    assert!(low <= n && n <= high && low < high && low >= 1, "{n} as {low}..{high}");
                }
            }
        }
        assert_eq!(count(1, Fx::ratio(4, 10), Fx::ZERO), (1, 2));
        let (low, high) = count(10, Fx::ratio(4, 10), Fx::ZERO);
        assert!(high - low >= 6, "a loose judgement of a large group is wide: {low}..{high}");
    }

    #[test]
    fn sightings_age() {
        let r = IntelRules::default();
        assert!(aged_error(Fx::from_int(50), Fx::from_int(60), &r) > Fx::from_int(50));
        assert!(!lost(r.lost_after, &r));
        assert!(lost(r.lost_after + Fx::ONE, &r));
    }
}
