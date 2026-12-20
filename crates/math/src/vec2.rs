use core::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

use crate::Fx;

/// A 2D point or direction in metres. Map coordinates: x grows east, y grows south.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Vec2 {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub x: Fx,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub y: Fx,
}

impl Vec2 {
    pub const ZERO: Vec2 = Vec2 { x: Fx::ZERO, y: Fx::ZERO };

    pub const fn new(x: Fx, y: Fx) -> Self {
        Vec2 { x, y }
    }

    pub fn from_f64(x: f64, y: f64) -> Self {
        Vec2::new(Fx::from_f64(x), Fx::from_f64(y))
    }

    pub fn from_int(x: i64, y: i64) -> Self {
        Vec2::new(Fx::from_int(x), Fx::from_int(y))
    }

    pub fn dot(self, o: Vec2) -> Fx {
        self.x * o.x + self.y * o.y
    }

    /// z component of the 3D cross product; positive when `o` is clockwise from `self`
    /// in screen coordinates (y down).
    pub fn cross(self, o: Vec2) -> Fx {
        self.x * o.y - self.y * o.x
    }

    pub fn length_sq(self) -> Fx {
        self.dot(self)
    }

    pub fn length(self) -> Fx {
        self.length_sq().sqrt()
    }

    pub fn distance(self, o: Vec2) -> Fx {
        (o - self).length()
    }

    pub fn distance_sq(self, o: Vec2) -> Fx {
        (o - self).length_sq()
    }

    /// Unit vector in the same direction, or zero for a zero vector.
    pub fn normalize_or_zero(self) -> Vec2 {
        let len = self.length();
        if len.is_zero() { Vec2::ZERO } else { Vec2::new(self.x / len, self.y / len) }
    }

    /// Rotated 90° clockwise on screen (y down): north becomes east.
    pub fn perp(self) -> Vec2 {
        Vec2::new(-self.y, self.x)
    }

    /// Moves towards `target` by at most `max_step`, never overshooting.
    pub fn move_towards(self, target: Vec2, max_step: Fx) -> Vec2 {
        let delta = target - self;
        let dist = delta.length();
        if dist <= max_step || dist.is_zero() {
            target
        } else {
            // Multiply before dividing: keeps exact results for exact inputs.
            self + Vec2::new(delta.x * max_step / dist, delta.y * max_step / dist)
        }
    }

    pub fn lerp(self, to: Vec2, t: Fx) -> Vec2 {
        Vec2::new(self.x.lerp(to.x, t), self.y.lerp(to.y, t))
    }

    pub fn clamp(self, min: Vec2, max: Vec2) -> Vec2 {
        Vec2::new(self.x.clamp(min.x, max.x), self.y.clamp(min.y, max.y))
    }
}

impl Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x - o.x, self.y - o.y)
    }
}

impl Mul<Fx> for Vec2 {
    type Output = Vec2;
    fn mul(self, s: Fx) -> Vec2 {
        Vec2::new(self.x * s, self.y * s)
    }
}

impl Neg for Vec2 {
    type Output = Vec2;
    fn neg(self) -> Vec2 {
        Vec2::new(-self.x, -self.y)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, o: Vec2) {
        *self = *self + o;
    }
}

impl SubAssign for Vec2 {
    fn sub_assign(&mut self, o: Vec2) {
        *self = *self - o;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry() {
        let a = Vec2::from_int(0, 0);
        let b = Vec2::from_int(300, 400);
        assert_eq!(a.distance(b), Fx::from_int(500));
        assert_eq!(b.normalize_or_zero(), Vec2::new(Fx::ratio(3, 5), Fx::ratio(4, 5)));
        assert_eq!(a.move_towards(b, Fx::from_int(50)), Vec2::from_int(30, 40));
        assert_eq!(a.move_towards(b, Fx::from_int(900)), b);
        // North (0,-1) rotated clockwise is east (1,0).
        assert_eq!(Vec2::from_int(0, -1).perp(), Vec2::from_int(1, 0));
    }
}
