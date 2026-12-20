//! Command: how long orders take to arrive.

use cw_math::Fx;

use crate::CommandRules;

/// Whole seconds for a messenger to carry an order `distance` metres, counting
/// the time to write and hand it over. At least one second.
pub fn courier_secs(distance: Fx, rules: &CommandRules) -> u32 {
    let secs = rules.courier_delay + distance / rules.courier_speed;
    (secs.floor_int() + i64::from(!secs.fract().is_zero())).clamp(1, i64::from(u32::MAX / 2)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn couriers_ride() {
        let r = CommandRules::default();
        assert_eq!(courier_secs(Fx::ZERO, &r), 20);
        assert_eq!(courier_secs(Fx::from_int(600), &r), 120);
        assert_eq!(courier_secs(Fx::from_int(601), &r), 121);
        let instant = CommandRules { courier_delay: Fx::ZERO, ..r };
        assert_eq!(courier_secs(Fx::ZERO, &instant), 1);
    }
}
