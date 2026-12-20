use core::fmt;
use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

const FRAC: u32 = 32;
const ONE_RAW: i64 = 1 << FRAC;
const SCALE_F64: f64 = ONE_RAW as f64;

#[inline]
fn saturate(v: i128) -> i64 {
    v.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

/// Signed Q32.32 fixed-point number: range ±2.1 billion, precision ~2.3e-10.
///
/// Every value that can change a battle's outcome is an `Fx`, so the browser (WASM)
/// and native builds produce bit-identical results. Arithmetic saturates instead of
/// wrapping, and division by zero saturates instead of panicking.
///
/// Serde reads and writes it as a decimal number so data files stay human-friendly.
/// The round trip is exact for magnitudes below 2^21 (about two million), which covers
/// every map coordinate and modifier in the game.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fx(i64);

impl Fx {
    pub const ZERO: Fx = Fx(0);
    pub const ONE: Fx = Fx(ONE_RAW);
    pub const HALF: Fx = Fx(ONE_RAW / 2);
    pub const MAX: Fx = Fx(i64::MAX);
    pub const MIN: Fx = Fx(i64::MIN);

    pub const fn from_raw(raw: i64) -> Self {
        Fx(raw)
    }

    pub const fn raw(self) -> i64 {
        self.0
    }

    pub const fn from_int(v: i64) -> Self {
        Fx(v << FRAC)
    }

    /// `num / den`, for constants written in code: `Fx::ratio(3, 2)` is 1.5.
    pub const fn ratio(num: i64, den: i64) -> Self {
        Fx((((num as i128) << FRAC) / den as i128) as i64)
    }

    /// Rounds to the nearest representable value. Only exact IEEE operations are
    /// involved, so this is deterministic on every platform. Use it at load time and
    /// for UI input; simulation code must stay in `Fx`.
    pub fn from_f64(v: f64) -> Self {
        Fx((v * SCALE_F64).round() as i64)
    }

    /// For rendering and logging only. Never feed the result back into the simulation.
    pub fn to_f64(self) -> f64 {
        self.0 as f64 / SCALE_F64
    }

    pub fn to_f32(self) -> f32 {
        self.to_f64() as f32
    }

    /// Largest integer not above `self`.
    pub const fn floor_int(self) -> i64 {
        self.0 >> FRAC
    }

    /// Fractional part, always in [0, 1).
    pub const fn fract(self) -> Fx {
        Fx(self.0 & (ONE_RAW - 1))
    }

    pub fn round_int(self) -> i64 {
        self.0.saturating_add(ONE_RAW / 2) >> FRAC
    }

    pub fn abs(self) -> Fx {
        Fx(self.0.saturating_abs())
    }

    pub fn is_negative(self) -> bool {
        self.0 < 0
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Square root; zero for zero or negative input.
    pub fn sqrt(self) -> Fx {
        if self.0 <= 0 {
            return Fx::ZERO;
        }
        // sqrt(raw / 2^32) * 2^32 == sqrt(raw * 2^32)
        let wide = (self.0 as u128) << FRAC;
        Fx(wide.isqrt() as i64)
    }

    /// Linear interpolation: `self` at t = 0, `to` at t = 1.
    pub fn lerp(self, to: Fx, t: Fx) -> Fx {
        self + (to - self) * t
    }

    /// Clamp to [0, 1].
    pub fn clamp01(self) -> Fx {
        self.clamp(Fx::ZERO, Fx::ONE)
    }
}

impl Add for Fx {
    type Output = Fx;
    #[inline]
    fn add(self, rhs: Fx) -> Fx {
        Fx(self.0.saturating_add(rhs.0))
    }
}

impl Sub for Fx {
    type Output = Fx;
    #[inline]
    fn sub(self, rhs: Fx) -> Fx {
        Fx(self.0.saturating_sub(rhs.0))
    }
}

impl Mul for Fx {
    type Output = Fx;
    #[inline]
    fn mul(self, rhs: Fx) -> Fx {
        Fx(saturate((self.0 as i128 * rhs.0 as i128) >> FRAC))
    }
}

impl Div for Fx {
    type Output = Fx;
    #[inline]
    fn div(self, rhs: Fx) -> Fx {
        if rhs.0 == 0 {
            return if self.0 >= 0 { Fx::MAX } else { Fx::MIN };
        }
        Fx(saturate(((self.0 as i128) << FRAC) / rhs.0 as i128))
    }
}

impl Mul<i64> for Fx {
    type Output = Fx;
    #[inline]
    fn mul(self, rhs: i64) -> Fx {
        Fx(saturate(self.0 as i128 * rhs as i128))
    }
}

impl Div<i64> for Fx {
    type Output = Fx;
    #[inline]
    fn div(self, rhs: i64) -> Fx {
        if rhs == 0 {
            return if self.0 >= 0 { Fx::MAX } else { Fx::MIN };
        }
        Fx(self.0 / rhs)
    }
}

impl Neg for Fx {
    type Output = Fx;
    #[inline]
    fn neg(self) -> Fx {
        Fx(self.0.saturating_neg())
    }
}

impl AddAssign for Fx {
    fn add_assign(&mut self, rhs: Fx) {
        *self = *self + rhs;
    }
}

impl SubAssign for Fx {
    fn sub_assign(&mut self, rhs: Fx) {
        *self = *self - rhs;
    }
}

impl MulAssign for Fx {
    fn mul_assign(&mut self, rhs: Fx) {
        *self = *self * rhs;
    }
}

impl DivAssign for Fx {
    fn div_assign(&mut self, rhs: Fx) {
        *self = *self / rhs;
    }
}

impl fmt::Debug for Fx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_f64())
    }
}

impl fmt::Display for Fx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_f64())
    }
}

impl Serialize for Fx {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(self.to_f64())
    }
}

impl<'de> Deserialize<'de> for Fx {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = f64::deserialize(d)?;
        if !v.is_finite() {
            return Err(serde::de::Error::custom("number must be finite"));
        }
        Ok(Fx::from_f64(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        let a = Fx::ratio(3, 2);
        let b = Fx::from_int(4);
        assert_eq!(a + b, Fx::ratio(11, 2));
        assert_eq!(b - a, Fx::ratio(5, 2));
        assert_eq!(a * b, Fx::from_int(6));
        assert_eq!(b / a, Fx::ratio(8, 3));
        assert_eq!(-a, Fx::ratio(-3, 2));
        assert_eq!(a * 2, Fx::from_int(3));
    }

    #[test]
    fn saturates() {
        assert_eq!(Fx::MAX + Fx::ONE, Fx::MAX);
        assert_eq!(Fx::from_int(1 << 30) * Fx::from_int(1 << 30), Fx::MAX);
        assert_eq!(Fx::ONE / Fx::ZERO, Fx::MAX);
        assert_eq!(-Fx::ONE / Fx::ZERO, Fx::MIN);
    }

    #[test]
    fn sqrt_is_exact_on_squares() {
        assert_eq!(Fx::from_int(16).sqrt(), Fx::from_int(4));
        assert_eq!(Fx::from_int(250_000).sqrt(), Fx::from_int(500));
        assert_eq!(Fx::ratio(1, 4).sqrt(), Fx::HALF);
        assert_eq!(Fx::from_int(-4).sqrt(), Fx::ZERO);
        let two = Fx::from_int(2).sqrt().to_f64();
        assert!((two - std::f64::consts::SQRT_2).abs() < 1e-9);
    }

    #[test]
    fn rounding() {
        assert_eq!(Fx::ratio(7, 2).floor_int(), 3);
        assert_eq!(Fx::ratio(-7, 2).floor_int(), -4);
        assert_eq!(Fx::ratio(7, 2).fract(), Fx::HALF);
        assert_eq!(Fx::ratio(7, 2).round_int(), 4);
        assert_eq!(Fx::ratio(13, 4).round_int(), 3);
    }

    #[test]
    fn f64_round_trip() {
        for v in [0.0, 1.5, -2.25, 1234.5678, 4000.0, 0.025] {
            let fx = Fx::from_f64(v);
            assert!((fx.to_f64() - v).abs() < 1e-9, "{v}");
            assert_eq!(Fx::from_f64(fx.to_f64()), fx);
        }
    }
}
