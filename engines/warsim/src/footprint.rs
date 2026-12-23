//! The ground a block stands on: a rectangle of its formation's frontage and
//! depth, centred on its position and turned to its facing. Spacing between
//! blocks, hand-to-hand contact and the side a blow lands on are all measured
//! between footprints, so a wide line meets its enemy front to front rather than
//! centre to centre.

use cw_math::{Fx, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    pub center: Vec2,
    /// The way its front faces, a unit vector.
    pub facing: Vec2,
    pub half_width: Fx,
    pub half_depth: Fx,
}

impl Footprint {
    pub fn new(center: Vec2, facing: Vec2, frontage: Fx, depth: Fx) -> Footprint {
        Footprint { center, facing, half_width: frontage / 2, half_depth: depth / 2 }
    }

    /// The same footprint standing at `center`.
    pub fn at(self, center: Vec2) -> Footprint {
        Footprint { center, ..self }
    }

    fn across(&self) -> Vec2 {
        self.facing.perp()
    }

    /// `p` in the footprint's own frame: across its front, then forward.
    fn local(&self, p: Vec2) -> (Fx, Fx) {
        let d = p - self.center;
        (d.dot(self.across()), d.dot(self.facing))
    }

    fn world(&self, across: Fx, forward: Fx) -> Vec2 {
        self.center + self.across() * across + self.facing * forward
    }

    pub fn corners(&self) -> [Vec2; 4] {
        let (w, d) = (self.half_width, self.half_depth);
        [self.world(-w, d), self.world(w, d), self.world(w, -d), self.world(-w, -d)]
    }

    pub fn contains(&self, p: Vec2) -> bool {
        let (x, y) = self.local(p);
        x.abs() <= self.half_width && y.abs() <= self.half_depth
    }

    /// The point of the footprint nearest `p`: `p` itself when it lies inside.
    pub fn nearest(&self, p: Vec2) -> Vec2 {
        if self.contains(p) {
            return p;
        }
        let (x, y) = self.local(p);
        self.world(x.clamp(-self.half_width, self.half_width), y.clamp(-self.half_depth, self.half_depth))
    }

    /// No point of the footprint is further than this from its centre (a bound,
    /// not the exact half-diagonal, to spare a square root).
    pub fn reach(&self) -> Fx {
        self.half_width + self.half_depth
    }

    /// Where the footprint lies along the unit vector `axis`.
    fn span(&self, axis: Vec2) -> (Fx, Fx) {
        let mid = self.center.dot(axis);
        let half = self.half_width * self.across().dot(axis).abs() + self.half_depth * self.facing.dot(axis).abs();
        (mid - half, mid + half)
    }

    /// Do the ranks share enough frontage to close straight ahead? At least a
    /// quarter of the narrower projected front must overlap, not just a corner.
    pub(crate) fn across_front(&self, other: &Footprint) -> bool {
        if (other.center - self.center).dot(self.facing) <= self.half_depth {
            return false;
        }
        let axis = self.across();
        let (l, r) = self.span(axis);
        let (a, b) = other.span(axis);
        r.min(b) - l.max(a) >= (r - l).min(b - a) / 4
    }

    /// The signed gap between two footprints: how far apart they are, or when
    /// they overlap, minus the least distance one must move to clear the other.
    pub fn gap(&self, other: &Footprint) -> Fx {
        // Two rectangles are apart if and only if one of their four edge
        // directions separates them.
        let mut apart = Fx::MIN;
        for axis in [self.facing, self.across(), other.facing, other.across()] {
            let (a_lo, a_hi) = self.span(axis);
            let (b_lo, b_hi) = other.span(axis);
            apart = apart.max(b_lo - a_hi).max(a_lo - b_hi);
        }
        if apart <= Fx::ZERO {
            return apart;
        }
        // Apart: the nearest pair of points has a corner of one of them.
        let mut best = Fx::MAX;
        for (a, b) in [(self, other), (other, self)] {
            for c in a.corners() {
                best = best.min(b.nearest(c).distance_sq(c));
            }
        }
        best.sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORTH: Vec2 = Vec2::new(Fx::ZERO, Fx::from_int(-1));
    const EAST: Vec2 = Vec2::new(Fx::ONE, Fx::ZERO);

    fn line(x: i64, y: i64, facing: Vec2) -> Footprint {
        Footprint::new(Vec2::from_int(x, y), facing, Fx::from_int(160), Fx::from_int(20))
    }

    fn close(a: Fx, b: f64) -> bool {
        (a.to_f64() - b).abs() < 0.01
    }

    #[test]
    fn lines_face_to_face_are_their_fronts_apart() {
        // Centres 50 m apart, each 10 m deep to its front: a 30 m gap.
        let a = line(0, 0, NORTH);
        let b = line(0, -50, -NORTH);
        assert!(close(a.gap(&b), 30.0), "{}", a.gap(&b));
        assert!(close(b.gap(&a), 30.0));
    }

    #[test]
    fn side_by_side_lines_are_their_flanks_apart() {
        let a = line(0, 0, NORTH);
        assert!(close(a.gap(&line(170, 0, NORTH)), 10.0));
        // Overlapping by 40 m across their fronts, and by their whole depth: the
        // least way out is through the 20 m of depth.
        assert!(close(a.gap(&line(120, 0, NORTH)), -20.0));
        assert!(close(a.gap(&line(150, 0, NORTH)), -10.0));
    }

    #[test]
    fn corners_apart_measure_corner_to_corner() {
        let a = line(0, 0, NORTH);
        let b = line(160 + 30, -(20 + 40), NORTH);
        assert!(close(a.gap(&b), 50.0), "{}", a.gap(&b));
    }

    #[test]
    fn a_column_across_a_line_meets_its_end() {
        // A column 40 wide and 80 deep, facing west, east of a line's end.
        let line = line(0, 0, NORTH);
        let column = Footprint::new(Vec2::from_int(80 + 40 + 5, 0), -EAST, Fx::from_int(40), Fx::from_int(80));
        assert!(close(line.gap(&column), 5.0), "{}", line.gap(&column));
    }

    #[test]
    fn the_nearest_point_is_on_the_rim_or_inside() {
        let a = line(0, 0, NORTH);
        assert_eq!(a.nearest(Vec2::from_int(30, -100)), Vec2::from_int(30, -10));
        assert_eq!(a.nearest(Vec2::from_int(200, 100)), Vec2::from_int(80, 10));
        assert_eq!(a.nearest(Vec2::from_int(5, 5)), Vec2::from_int(5, 5));
        assert!(!a.contains(Vec2::from_int(81, 0)));
    }
}
