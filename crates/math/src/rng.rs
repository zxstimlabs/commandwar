use serde::{Deserialize, Serialize};

use crate::Fx;

/// PCG-XSH-RR 32-bit generator (O'Neill 2014).
///
/// It is written out here on purpose rather than taken from a crate: its output must
/// never change across dependency upgrades, or old replays and multiplayer sessions
/// would desync.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rng {
    state: u64,
    inc: u64,
}

impl Rng {
    /// `stream` selects one of 2^63 independent sequences for the same seed.
    pub fn new(seed: u64, stream: u64) -> Self {
        let mut rng = Rng { state: 0, inc: (stream << 1) | 1 };
        rng.next_u32();
        rng.state = rng.state.wrapping_add(seed);
        rng.next_u32();
        rng
    }

    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> Fx {
        Fx::from_raw(self.next_u32() as i64)
    }

    /// Uniform in [lo, hi).
    pub fn range(&mut self, lo: Fx, hi: Fx) -> Fx {
        lo + (hi - lo) * self.unit()
    }

    /// True with probability `p`.
    pub fn chance(&mut self, p: Fx) -> bool {
        self.unit() < p
    }

    /// Rounds `v` up or down at random so the expected value equals `v`.
    /// 2.3 becomes 3 thirty percent of the time and 2 otherwise.
    pub fn round_stochastic(&mut self, v: Fx) -> u32 {
        if v <= Fx::ZERO {
            return 0;
        }
        let whole = v.floor_int();
        let extra = i64::from(self.chance(v.fract()));
        (whole + extra).clamp(0, u32::MAX as i64) as u32
    }

    /// Summary of the internal state, for checksums.
    pub fn fingerprint(&self) -> u64 {
        self.state ^ self.inc.rotate_left(32)
    }

    /// A new generator whose sequence does not overlap this one's.
    pub fn fork(&mut self, stream: u64) -> Rng {
        let seed = (u64::from(self.next_u32()) << 32) | u64::from(self.next_u32());
        Rng::new(seed, stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reference_pcg32() {
        // Reference output of pcg32_srandom_r(42, 54) from the PCG C library demo.
        let mut rng = Rng::new(42, 54);
        let got: Vec<u32> = (0..6).map(|_| rng.next_u32()).collect();
        assert_eq!(got, [0xa15c02b7, 0x7b47f409, 0xba1d3330, 0x83d2f293, 0xbfa4784b, 0xcbed606e]);
    }

    #[test]
    fn unit_interval_and_stochastic_rounding() {
        let mut rng = Rng::new(7, 0);
        let mut total = 0u64;
        for _ in 0..10_000 {
            let u = rng.unit();
            assert!(u >= Fx::ZERO && u < Fx::ONE);
            total += u64::from(rng.round_stochastic(Fx::ratio(23, 10)));
        }
        let mean = total as f64 / 10_000.0;
        assert!((mean - 2.3).abs() < 0.03, "mean {mean}");
    }
}
