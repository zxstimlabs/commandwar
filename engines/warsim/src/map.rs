//! The battlefield: ground cover on a grid, a heightmap built from hills and
//! ridges, and line of sight over both. Elevation is what makes reverse slopes,
//! dead ground and commanding heights; it drives fog of war and modifies combat.

use std::sync::OnceLock;

use cw_math::{Fx, Vec2};
use serde::{Deserialize, Serialize};

use crate::data::{LoadError, Problems, Rect, TerrainId};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Shape {
    Circle { center: Vec2, radius: Fx },
    Rect { min: Vec2, max: Vec2 },
    Polygon { points: Vec<Vec2> },
}

impl Shape {
    pub fn contains(&self, p: Vec2) -> bool {
        match self {
            Shape::Circle { center, radius } => p.distance_sq(*center) <= *radius * *radius,
            Shape::Rect { min, max } => Rect { min: *min, max: *max }.contains(p),
            Shape::Polygon { points } => {
                // Even-odd ray casting.
                let mut inside = false;
                let n = points.len();
                for i in 0..n {
                    let a = points[i];
                    let b = points[(i + n - 1) % n];
                    if (a.y > p.y) != (b.y > p.y) {
                        let x_cross = a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y);
                        if p.x < x_cross {
                            inside = !inside;
                        }
                    }
                }
                inside
            }
        }
    }
}

/// A patch of ground cover. Later entries overwrite earlier ones.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ground {
    /// A key of the `terrain` section.
    pub kind: String,
    pub shape: Shape,
}

/// An elevation feature. Heights of overlapping features add up; negative heights
/// carve valleys.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Relief {
    /// A rounded hill rising `height` metres at its centre.
    Hill { center: Vec2, radius: Fx, height: Fx },
    /// A ridge whose crest runs from `from` to `to`; `width` is the distance from
    /// the crest to the foot of the slope.
    Ridge { from: Vec2, to: Vec2, width: Fx, height: Fx },
}

/// Smooth bump: `height` at distance 0, falling to 0 with zero slope at `radius`.
fn bump(dist: Fx, radius: Fx, height: Fx) -> Fx {
    if dist >= radius || radius <= Fx::ZERO {
        return Fx::ZERO;
    }
    let r = dist / radius;
    let t = Fx::ONE - r * r;
    height * t * t
}

fn distance_to_segment(p: Vec2, a: Vec2, b: Vec2) -> Fx {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq.is_zero() {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp01();
    p.distance(a + ab * t)
}

impl Relief {
    fn height_at(&self, p: Vec2) -> Fx {
        match self {
            Relief::Hill { center, radius, height } => bump(p.distance(*center), *radius, *height),
            Relief::Ridge { from, to, width, height } => bump(distance_to_segment(p, *from, *to), *width, *height),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapDef {
    pub width: Fx,
    pub height: Fx,
    /// Grid resolution in metres for ground cover and elevation.
    pub cell: Fx,
    /// The ground wherever `ground` doesn't say otherwise: a key of the `terrain`
    /// section, `"open"` when left out.
    #[serde(default = "open")]
    pub base_ground: String,
    #[serde(default)]
    pub base_elevation: Fx,
    #[serde(default)]
    pub relief: Vec<Relief>,
    #[serde(default)]
    pub ground: Vec<Ground>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Map {
    pub width: Fx,
    pub height: Fx,
    pub cell: Fx,
    pub cols: u32,
    pub rows: u32,
    /// Ground cover per cell, row-major (`cols * rows`).
    pub terrain: Vec<TerrainId>,
    /// The ground wherever nothing else was laid.
    pub base_ground: TerrainId,
    /// Elevation in metres at grid corners, row-major (`(cols + 1) * (rows + 1)`).
    pub heights: Vec<Fx>,
    /// Sight-blocking height per terrain kind, by `TerrainId`; set from the era.
    pub obstruction: Vec<Fx>,
}

impl Map {
    /// Builds the grids. `terrain` finds the id of a `terrain` key. Problems are
    /// reported against the `scenarios` section, as the map is part of one.
    pub fn build(def: &MapDef, terrain: impl Fn(&str) -> Option<TerrainId>) -> Result<Map, LoadError> {
        let wrong = |message: &str| LoadError::one("scenarios", None, format!("map: {message}"));
        if def.width <= Fx::ZERO || def.height <= Fx::ZERO || def.cell < Fx::from_int(5) {
            return Err(wrong("width and height must be positive and cell at least 5 m"));
        }
        let ceil_div = |len: Fx| -> i64 {
            let q = len / def.cell;
            q.floor_int() + i64::from(!q.fract().is_zero())
        };
        let (cols, rows) = (ceil_div(def.width), ceil_div(def.height));
        if cols * rows > 1_000_000 {
            return Err(wrong("too many cells; use a larger cell size"));
        }
        let (cols, rows) = (cols as u32, rows as u32);
        // Every unknown terrain kind, once each.
        let mut problems = Problems::default();
        let mut unknown: Vec<String> = Vec::new();
        let mut kind = |key: &str| {
            let id = terrain(key);
            if id.is_none() && !unknown.iter().any(|k| k == key) {
                unknown.push(key.to_string());
                problems.section("scenarios", format!("map: unknown terrain {key}"));
            }
            id.unwrap_or(TerrainId(0))
        };
        let base_ground = kind(&def.base_ground);
        let ground: Vec<(TerrainId, &Shape)> = def.ground.iter().map(|g| (kind(&g.kind), &g.shape)).collect();
        problems.finish(())?;

        let mut heights = Vec::with_capacity(((cols + 1) * (rows + 1)) as usize);
        for j in 0..=rows {
            for i in 0..=cols {
                let p = Vec2::new(def.cell * i64::from(i), def.cell * i64::from(j));
                let h = def.relief.iter().fold(def.base_elevation, |h, r| h + r.height_at(p));
                heights.push(h);
            }
        }

        let mut terrain = Vec::with_capacity((cols * rows) as usize);
        for j in 0..rows {
            for i in 0..cols {
                let p = Vec2::new(def.cell * i64::from(i) + def.cell / 2, def.cell * i64::from(j) + def.cell / 2);
                let kind = ground.iter().rev().find(|g| g.1.contains(p)).map_or(base_ground, |g| g.0);
                terrain.push(kind);
            }
        }

        Ok(Map {
            width: def.width,
            height: def.height,
            cell: def.cell,
            cols,
            rows,
            terrain,
            base_ground,
            heights,
            obstruction: Vec::new(),
        })
    }

    pub fn bounds(&self) -> Rect {
        Rect { min: Vec2::ZERO, max: Vec2::new(self.width, self.height) }
    }

    pub fn in_bounds(&self, p: Vec2) -> bool {
        self.bounds().contains(p)
    }

    /// Grid cell containing `p`, clamped to the map.
    pub fn cell_of(&self, p: Vec2) -> (u32, u32) {
        let c = |v: Fx, n: u32| (v / self.cell).floor_int().clamp(0, i64::from(n) - 1) as u32;
        (c(p.x, self.cols), c(p.y, self.rows))
    }

    pub fn terrain_at(&self, p: Vec2) -> TerrainId {
        let (i, j) = self.cell_of(p);
        self.terrain[(j * self.cols + i) as usize]
    }

    pub fn obstruction_at(&self, p: Vec2) -> Fx {
        self.obstruction.get(self.terrain_at(p).index()).copied().unwrap_or_default()
    }

    /// Ground elevation at `p`, interpolated between grid corners.
    pub fn height_at(&self, p: Vec2) -> Fx {
        let gx = (p.x / self.cell).clamp(Fx::ZERO, Fx::from_int(i64::from(self.cols)));
        let gy = (p.y / self.cell).clamp(Fx::ZERO, Fx::from_int(i64::from(self.rows)));
        let i = gx.floor_int().min(i64::from(self.cols) - 1);
        let j = gy.floor_int().min(i64::from(self.rows) - 1);
        let tx = gx - Fx::from_int(i);
        let ty = gy - Fx::from_int(j);
        let stride = (self.cols + 1) as usize;
        let at = |i: i64, j: i64| self.heights[j as usize * stride + i as usize];
        let top = at(i, j).lerp(at(i + 1, j), tx);
        let bottom = at(i, j + 1).lerp(at(i + 1, j + 1), tx);
        top.lerp(bottom, ty)
    }

    /// Whether an eye `eye` metres above the ground at `from` can see a point
    /// `target_height` metres above the ground at `to`. Hills block, and so do woods
    /// and towns in between; cover right next to either end does not (a unit at a
    /// wood's edge can see out and be seen).
    pub fn line_of_sight(&self, from: Vec2, eye: Fx, to: Vec2, target_height: Fx) -> bool {
        let h0 = self.height_at(from) + eye;
        let h1 = self.height_at(to) + target_height;
        let dist = from.distance(to);
        let step = self.cell / 2;
        let n = (dist / step).floor_int();
        if n < 2 {
            return true;
        }
        let clear = self.cell * 3 / 4;
        for i in 1..n {
            let t = Fx::from_int(i) / n;
            let p = from.lerp(to, t);
            let mut ground = self.height_at(p);
            let along = dist * t;
            if along > clear && dist - along > clear {
                ground += self.obstruction_at(p);
            }
            if ground > h0.lerp(h1, t) {
                return false;
            }
        }
        true
    }

    /// Cells visible to any of `observers` `(position, eye height, sight range)`:
    /// one byte per cell, 1 if a man standing there could be seen.
    ///
    /// For drawing fog of war only. It sweeps rays outward and uses `f64` trig to
    /// lay them out, so it must never feed back into the simulation; spotting uses
    /// `line_of_sight`.
    pub fn viewshed(&self, observers: &[(Vec2, Fx, Fx)], target_height: Fx) -> Vec<u8> {
        let mut vis = vec![0u8; (self.cols * self.rows) as usize];
        let step = self.cell / 2;
        let clear = self.cell * 3 / 4;
        for &(pos, eye, range) in observers {
            let (ci, cj) = self.cell_of(pos);
            vis[(cj * self.cols + ci) as usize] = 1;
            let h0 = self.height_at(pos) + eye;
            for &dir in ray_directions() {
                let mut horizon = Fx::MIN;
                let mut d = step;
                while d <= range {
                    let p = pos + dir * d;
                    if !self.in_bounds(p) {
                        break;
                    }
                    let ground = self.height_at(p);
                    if (ground + target_height - h0) / d >= horizon {
                        let (i, j) = self.cell_of(p);
                        vis[(j * self.cols + i) as usize] = 1;
                    }
                    let block = if d > clear { ground + self.obstruction_at(p) } else { ground };
                    horizon = horizon.max((block - h0) / d);
                    d += step;
                }
            }
        }
        vis
    }
}

fn open() -> String {
    "open".into()
}

fn ray_directions() -> &'static [Vec2] {
    static DIRS: OnceLock<Vec<Vec2>> = OnceLock::new();
    DIRS.get_or_init(|| {
        const RAYS: usize = 720;
        (0..RAYS)
            .map(|k| {
                let a = k as f64 / RAYS as f64 * std::f64::consts::TAU;
                Vec2::from_f64(a.cos(), a.sin())
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ridge_map() -> Map {
        // A 30 m ridge running east-west across the middle of a 2 km square.
        let def = MapDef {
            width: Fx::from_int(2000),
            height: Fx::from_int(2000),
            cell: Fx::from_int(50),
            base_ground: "open".into(),
            base_elevation: Fx::ZERO,
            relief: vec![Relief::Ridge {
                from: Vec2::from_int(0, 1000),
                to: Vec2::from_int(2000, 1000),
                width: Fx::from_int(300),
                height: Fx::from_int(30),
            }],
            ground: vec![Ground {
                kind: "woods".into(),
                shape: Shape::Circle { center: Vec2::from_int(1000, 400), radius: Fx::from_int(150) },
            }],
        };
        let mut map =
            Map::build(&def, |k| ["open", "woods"].iter().position(|&o| o == k).map(|i| TerrainId(i as u8))).unwrap();
        map.obstruction = vec![Fx::ZERO, Fx::from_int(15)];
        map
    }

    #[test]
    fn heights_and_terrain() {
        let m = ridge_map();
        assert_eq!((m.cols, m.rows), (40, 40));
        assert_eq!(m.height_at(Vec2::from_int(500, 1000)), Fx::from_int(30));
        assert_eq!(m.height_at(Vec2::from_int(500, 1300)), Fx::ZERO);
        assert!(m.height_at(Vec2::from_int(500, 1100)) > Fx::from_int(20));
        assert_eq!(m.terrain_at(Vec2::from_int(1000, 400)), TerrainId(1));
        assert_eq!(m.terrain_at(Vec2::from_int(100, 100)), TerrainId(0));
    }

    #[test]
    fn reverse_slope_hides_troops() {
        let m = ridge_map();
        let eye = Fx::from_int(2);
        let observer = Vec2::from_int(1000, 1800); // south, on the flat
        let behind_crest = Vec2::from_int(1000, 850); // just north of the crest
        let on_crest = Vec2::from_int(1000, 1000);
        assert!(m.line_of_sight(observer, eye, on_crest, eye));
        assert!(!m.line_of_sight(observer, eye, behind_crest, eye));
        // The crest commands the distant plain...
        assert!(m.line_of_sight(on_crest, eye, observer, eye));
        // ...but a rounded hilltop hides its own upper slopes (dead ground): you have
        // to come over the crest to see troops sheltering behind it.
        assert!(!m.line_of_sight(on_crest, eye, behind_crest, eye));
        let over_the_crest = Vec2::from_int(1000, 920);
        assert!(m.line_of_sight(over_the_crest, eye, behind_crest, eye));
    }

    #[test]
    fn woods_block_sight_but_not_at_the_edge() {
        let m = ridge_map();
        let eye = Fx::from_int(2);
        let west = Vec2::from_int(700, 400);
        let east = Vec2::from_int(1300, 400);
        assert!(!m.line_of_sight(west, eye, east, eye));
        // Standing at the wood's edge you can see out.
        let edge = Vec2::from_int(860, 400);
        assert!(m.line_of_sight(west, eye, edge, eye));
    }

    #[test]
    fn viewshed_has_dead_ground_behind_the_ridge() {
        let m = ridge_map();
        let vis = m.viewshed(&[(Vec2::from_int(1000, 1800), Fx::from_int(2), Fx::from_int(2000))], Fx::from_int(2));
        let at = |x: i64, y: i64| {
            let (i, j) = m.cell_of(Vec2::from_int(x, y));
            vis[(j * m.cols + i) as usize]
        };
        assert_eq!(at(1000, 1500), 1);
        assert_eq!(at(1000, 1000), 1);
        assert_eq!(at(1000, 850), 0);
    }

    #[test]
    fn polygon_contains() {
        let tri = Shape::Polygon { points: vec![Vec2::from_int(0, 0), Vec2::from_int(100, 0), Vec2::from_int(0, 100)] };
        assert!(tri.contains(Vec2::from_int(10, 10)));
        assert!(!tri.contains(Vec2::from_int(90, 90)));
    }
}
