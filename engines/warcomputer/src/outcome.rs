//! Outcome: when a unit or an army is finished, and who wins.

use cw_math::Fx;

use crate::OutcomeRules;

/// Whether a unit with `men` left of `start_men` is too weak to fight as one.
pub fn shattered(men: u32, start_men: u32, rules: &OutcomeRules) -> bool {
    Fx::from_int(i64::from(men)) < rules.shattered_below * i64::from(start_men)
}

/// Whether an army keeping `share` of its starting men in fighting units still
/// holds the field.
pub fn army_holds(share: Fx, rules: &OutcomeRules) -> bool {
    share >= rules.army_breaks_below
}

/// When time runs out: the index of the side with the largest share of its men
/// still fighting, or none when the next is within `points_margin` of it. Ties go
/// to the lower index.
pub fn points_winner(shares: &[Fx], rules: &OutcomeRules) -> Option<usize> {
    let mut order: Vec<usize> = (0..shares.len()).collect();
    order.sort_by(|&a, &b| shares[b].cmp(&shares[a]).then(a.cmp(&b)));
    match order[..] {
        [] => None,
        [first, second, ..] if shares[first] - shares[second] < rules.points_margin => None,
        [first, ..] => Some(first),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shattering_matches_one_in_five() {
        let r = OutcomeRules::default();
        for start in [100u32, 480, 501, 999] {
            for men in 0..start {
                assert_eq!(shattered(men, start, &r), men * 5 < start, "{men} of {start}");
            }
        }
    }

    #[test]
    fn points() {
        let r = OutcomeRules::default();
        let f = |v: i64| Fx::ratio(v, 100);
        assert_eq!(points_winner(&[f(60), f(40)], &r), Some(0));
        assert_eq!(points_winner(&[f(40), f(60)], &r), Some(1));
        assert_eq!(points_winner(&[f(60), f(57)], &r), None);
        assert_eq!(points_winner(&[f(50)], &r), Some(0));
        assert!(army_holds(r.army_breaks_below, &r));
        assert!(!army_holds(r.army_breaks_below - f(1), &r));
    }
}
