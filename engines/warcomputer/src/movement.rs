//! Movement: how fast units cover the ground.

use cw_math::Fx;

use crate::MovementRules;

/// Share of its speed a unit keeps while climbing `climb` metres over `run`
/// metres of ground: 1 on the flat and downhill, less uphill.
pub fn climb_factor(climb: Fx, run: Fx, rules: &MovementRules) -> Fx {
    if climb <= Fx::ZERO || run <= Fx::ZERO {
        return Fx::ONE;
    }
    Fx::ONE - (climb / run * rules.climb_penalty).min(rules.max_climb_penalty)
}

/// How fast routing troops run: faster than they march, and at least as fast as
/// they charge.
pub fn rout_speed(speed: Fx, charge_speed: Option<Fx>, rules: &MovementRules) -> Fx {
    charge_speed.unwrap_or(speed).max(speed * rules.rout_speed)
}

/// Whether a unit with these tags gives up chasing a routing enemy `distance`
/// metres ahead of it.
pub fn gives_up_pursuit<'a>(tags: impl IntoIterator<Item = &'a str>, distance: Fx, rules: &MovementRules) -> bool {
    distance > rules.give_up_distance && tags.into_iter().any(|t| rules.give_up_pursuit.iter().any(|g| g == t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn climbing_slows() {
        let r = MovementRules::default();
        assert_eq!(climb_factor(Fx::ZERO, Fx::ONE, &r), Fx::ONE);
        assert_eq!(climb_factor(-Fx::ONE, Fx::ONE, &r), Fx::ONE);
        assert_eq!(climb_factor(Fx::ratio(1, 10), Fx::ONE, &r), Fx::ONE - Fx::ratio(1, 10) * r.climb_penalty);
        assert_eq!(climb_factor(Fx::ONE, Fx::ONE, &r), Fx::ONE - r.max_climb_penalty);
    }

    #[test]
    fn routing_men_run() {
        let r = MovementRules::default();
        assert_eq!(rout_speed(Fx::ONE, None, &r), r.rout_speed);
        assert_eq!(rout_speed(Fx::ONE, Some(Fx::from_int(3)), &r), Fx::from_int(3));
    }

    #[test]
    fn foot_gives_up_the_chase() {
        let r = MovementRules { give_up_pursuit: vec!["foot".into()], ..MovementRules::default() };
        let far = r.give_up_distance + Fx::ONE;
        assert!(gives_up_pursuit(["foot"], far, &r));
        assert!(!gives_up_pursuit(["foot"], r.give_up_distance, &r));
        assert!(!gives_up_pursuit(["mounted"], far, &r));
    }
}
