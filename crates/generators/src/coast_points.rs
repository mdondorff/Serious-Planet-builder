//! The sea floor from the coast points themselves (GEN-118, GEN-136; ADR 0118 point 2: switched off, [`crate::classes::SEA_FLOOR`]): every crossing of the coast carries its own shelf, and the floor at a
//! direction is the shallowest of their profiles, a weighted Voronoi diagram of the coast. No value is stored on a grid and nothing is interpolated.
//!
//! - **Points:** the coast lattice's cells near sea level are sampled [`SUBCELLS`] times finer; a sign change on a sample edge is a coast point.
//! - **Width:** the shelf and the slope scale with the land around the point within [`LAND_REACH_KM`], so that a small island gets a small shelf and a bay a wide one.
//! - **Variation:** a sea shallower in the continent field than the usual one at its distance from the coast counts as nearer to it, a deeper one as farther ([`TYPICAL_DEPTH`]).
//! - **Shoals:** the floor never lies under a cone of the field's own depth ([`CONE_DEPTH`]): it meets the land at 0, and an island too small for the samples stands on a slope instead of a wall.
//!
//! GPU-free, `libm`, integer indices: the same bytes for any thread count (CON-14).

use crate::shelf::ShelfProfile;
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::par::{self, Par};
use planet_core::{smoothstep, Face, Vec3};

/// Samples per edge of a coast lattice cell near the coast: about 2.4 km at 512 cells.
pub const SUBCELLS: usize = 8;
/// A cell is sampled finer when a corner lies within this field depth of sea level. Numerical: 0.08 and 0.12 find the same points on seeds 14 and 1, 0.04 loses 8 of 476,030.
const FIELD_REACH: f64 = 0.06;
/// The radius in km of the land mass a coast point sees (weight `(1 - (r / R)^2)^2`). Calibration: an island of 10 km radius gets a shelf of about 13 km.
pub const LAND_REACH_KM: f64 = 150.0;
/// The least shelf width in km, and the least slope width as a share of the profile's (4,370 m over 31 km, a mean of 8 degrees; Earth's volcanic islands: about 5 to 15). Calibration.
const MIN_SHELF_KM: f64 = 0.5;
const MIN_SLOPE_SHARE: f64 = 0.35;
/// The most a bay widens its shelf: at a point with land all around.
const BAY_WIDENING: f64 = 0.4;
/// The median field depth of the sea at 1 km from the coast, on Earth's radius; it grows with the distance to the power 3/4. Measured on seeds 14 and 1.
const TYPICAL_DEPTH: f64 = 0.0038;
/// The range of the variation's factor on the reach of a shelf. Calibration. The factor is the square root of the typical over the actual field depth.
const VARIATION: (f64, f64) = (0.5, 1.6);
/// The exponent of a ratio of distances that keeps a ratio of effective distances: 1 over the least logarithmic slope (1 - 1/2 * 3/4) of the effective distance.
const RATIO_EXPONENT: f64 = 1.6;
/// The field depth at which the cone reaches the abyss (about 18 km from a coast of median slope). Calibration.
const CONE_DEPTH: f64 = 0.04;
/// Coast points handled as one piece of parallel work.
const CHUNK: usize = 256;

/// A coast point with the shelf and slope widths in km that hang from it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CoastPoint {
    at: Vec3,
    shelf_km: f64,
    slope_km: f64,
}

/// The coast points of a field and, per cell of an index over the cube faces, the points that can give the floor there.
#[derive(Debug)]
pub struct CoastPoints {
    points: Vec<CoastPoint>,
    cells: usize,
    start: Vec<u32>,
    ids: Vec<u32>,
    profile: ShelfProfile,
    radius_km: f64,
}

/// Points in cubic cells at least `reach` wide: everything within `reach` (a chord) of a point lies in the 27 cells around it.
struct Buckets {
    width: f64,
    side: usize,
    start: Vec<u32>,
    ids: Vec<u32>,
}

impl Buckets {
    fn new(points: &[Vec3], reach: f64) -> Buckets {
        let width = (reach * 1.01).max(0.02);
        let side = (2.0 / width).ceil() as usize + 1;
        let mut b = Buckets { width, side, start: vec![0; side * side * side + 1], ids: vec![0; points.len()] };
        let cells: Vec<usize> = points.iter().map(|p| b.flat(b.cell(*p))).collect();
        for &c in &cells {
            b.start[c + 1] += 1;
        }
        for c in 0..side * side * side {
            b.start[c + 1] += b.start[c];
        }
        let mut fill = b.start.clone();
        for (k, &c) in cells.iter().enumerate() {
            b.ids[fill[c] as usize] = k as u32;
            fill[c] += 1;
        }
        b
    }

    fn cell(&self, p: Vec3) -> [usize; 3] {
        [p.x, p.y, p.z].map(|v| (((v + 1.0) / self.width) as usize).min(self.side - 1))
    }

    fn flat(&self, c: [usize; 3]) -> usize {
        (c[2] * self.side + c[1]) * self.side + c[0]
    }

    fn around(&self, p: Vec3, mut f: impl FnMut(u32)) {
        let c = self.cell(p);
        let span = |v: usize| v.saturating_sub(1)..=(v + 1).min(self.side - 1);
        for z in span(c[2]) {
            for y in span(c[1]) {
                for x in span(c[0]) {
                    let k = self.flat([x, y, z]);
                    self.ids[self.start[k] as usize..self.start[k + 1] as usize].iter().for_each(|&i| f(i));
                }
            }
        }
    }
}

fn chord2(a: Vec3, b: Vec3) -> f64 {
    let d = a - b;
    d.dot(d)
}

/// The arc of a squared chord on the unit sphere, by the first two terms of its series (within 1e-6 of itself under 0.1 rad).
fn arc(chord2: f64) -> f64 {
    libm::sqrt(chord2) * (1.0 + chord2 / 24.0)
}

/// The direction of the point `(x, y)` in cells of a face of `n` cells an edge.
fn face_dir(f: usize, x: f64, y: f64, n: usize) -> Vec3 {
    face_to_direction(&TangentWarp, Face(f as u8), 2.0 * x / n as f64 - 1.0, 2.0 * y / n as f64 - 1.0)
}

/// The coast crossings of `signed` and the land share of every lattice cell (face, row, column).
fn crossings(signed: &(dyn Fn(Vec3) -> f64 + Sync), n: usize, par: &dyn Par) -> (Vec<Vec3>, Vec<f64>) {
    let nodes = par::map(par, 6 * (n + 1), &|r| {
        let (f, j) = (r / (n + 1), r % (n + 1));
        (0..=n).map(|i| signed(face_dir(f, i as f64, j as f64, n))).collect::<Vec<f64>>()
    });
    let (k, side) = (SUBCELLS, SUBCELLS + 1);
    let rows = par::map(par, 6 * n, &|r| {
        let (f, j) = (r / n, r % n);
        let (mut found, mut land) = (Vec::new(), Vec::with_capacity(n));
        let mut samples = vec![(Vec3::new(0.0, 0.0, 0.0), 0.0); side * side];
        for i in 0..n {
            let (low, high) = (&nodes[f * (n + 1) + j], &nodes[f * (n + 1) + j + 1]);
            let corners = [low[i], low[i + 1], high[i], high[i + 1]];
            let one_side = corners.iter().all(|v| (*v < 0.0) == (corners[0] < 0.0));
            if one_side && corners.iter().all(|v| libm::fabs(*v) >= FIELD_REACH) {
                land.push(if corners[0] < 0.0 { 0.0 } else { 1.0 });
                continue;
            }
            let mut on_land = 0usize;
            for b in 0..side {
                for a in 0..side {
                    let d = face_dir(f, (i * k + a) as f64, (j * k + b) as f64, n * k);
                    let v = signed(d);
                    samples[b * side + a] = (d, v);
                    on_land += usize::from(v >= 0.0 && a < k && b < k);
                }
            }
            land.push(on_land as f64 / (k * k) as f64);
            // An edge shared by two cells belongs to the one after it, on the last row and column of a face to the cell itself.
            for b in 0..side {
                for a in 0..side {
                    let (d0, v0) = samples[b * side + a];
                    let mut edge = |(d1, v1): (Vec3, f64)| {
                        if (v0 < 0.0) != (v1 < 0.0) {
                            let w = v0 / (v0 - v1);
                            found.push((d0 * (1.0 - w) + d1 * w).normalized());
                        }
                    };
                    if a < k && (b < k || j == n - 1) {
                        edge(samples[b * side + a + 1]);
                    }
                    if b < k && (a < k || i == n - 1) {
                        edge(samples[(b + 1) * side + a]);
                    }
                }
            }
        }
        (found, land)
    });
    let (mut points, mut land) = (Vec::new(), Vec::with_capacity(6 * n * n));
    for (p, l) in rows {
        points.extend(p);
        land.extend(l);
    }
    (points, land)
}

impl CoastPoints {
    /// The coast points of the field `signed` (land at 0 and above, sea below) on a planet of `radius_km` with the widths of `profile`, the margin activity read from `activity` at every point, on
    /// `threads` threads (the bytes do not depend on the count).
    pub fn build(
        signed: &(dyn Fn(Vec3) -> f64 + Sync),
        activity: &(dyn Fn(Vec3) -> f64 + Sync),
        profile: ShelfProfile,
        radius_km: f64,
        threads: usize,
    ) -> CoastPoints {
        assert!(radius_km > 0.0 && radius_km.is_finite(), "the radius is positive");
        let profile = ShelfProfile::new(profile);
        let n = profile.coast_lattice_cells;
        let par: &dyn Par = &threads;
        let (coast, land) = crossings(signed, n, par);
        let points = Self::with_widths(&coast, &land, activity, &profile, radius_km, par);
        let (start, ids) = Self::index(&points, n, radius_km, par);
        CoastPoints { points, cells: n, start, ids, profile, radius_km }
    }

    /// Every coast point with its widths: from the margin's activity and the land around it.
    fn with_widths(
        coast: &[Vec3],
        land: &[f64],
        activity: &(dyn Fn(Vec3) -> f64 + Sync),
        profile: &ShelfProfile,
        radius_km: f64,
        par: &dyn Par,
    ) -> Vec<CoastPoint> {
        let n = profile.coast_lattice_cells;
        let centre: Vec<Vec3> = (0..6 * n * n).map(|c| face_dir(c / (n * n), (c % n) as f64 + 0.5, (c / n % n) as f64 + 0.5, n)).collect();
        // The area of a cell of the tangent warp, up to a constant.
        let line: Vec<f64> = (0..n).map(|i| libm::tan((2.0 * (i as f64 + 0.5) / n as f64 - 1.0) * core::f64::consts::FRAC_PI_4)).collect();
        let area = |c: usize| {
            let (x, y) = (line[c % n], line[c / n % n]);
            let q = 1.0 + x * x + y * y;
            (1.0 + x * x) * (1.0 + y * y) / (q * libm::sqrt(q))
        };
        // On a lattice too coarse for the reach (a test's), at least the cells next to the point count.
        let reach = (LAND_REACH_KM / radius_km).max(2.0 * core::f64::consts::FRAC_PI_2 / n as f64);
        let cells = Buckets::new(&centre, reach);
        let widths = |at: Vec3| {
            let (mut on_land, mut all) = (0.0, 0.0);
            cells.around(at, |c| {
                let c = c as usize;
                let u = 1.0 - chord2(at, centre[c]) / (reach * reach);
                if u > 0.0 {
                    let w = u * u * area(c);
                    all += w;
                    on_land += w * land[c];
                }
            });
            // 1 at a long straight coast, towards 0 at a small island, 2 with land all around.
            let share = 2.0 * on_land / all;
            let size = libm::sqrt(share.min(1.0));
            let bay = 1.0 + BAY_WIDENING * (share - 1.0).max(0.0);
            CoastPoint {
                at,
                shelf_km: (profile.width_km(activity(at)) * size * bay).max(MIN_SHELF_KM),
                slope_km: profile.slope_width_km * (MIN_SLOPE_SHARE + (1.0 - MIN_SLOPE_SHARE) * size),
            }
        };
        let chunks =
            par::map(par, coast.len().div_ceil(CHUNK), &|c| coast[c * CHUNK..].iter().take(CHUNK).map(|&p| widths(p)).collect::<Vec<_>>());
        chunks.into_iter().flatten().collect()
    }

    /// Per index cell the points that can give the floor somewhere in it.
    ///
    /// A point `q` rules out `p` in a cell when `|x - q| <= z |x - p|` at the cell's four corners, with `z <= 1` such that `q`'s wider or narrower profile is then nowhere the deeper one. On the unit
    /// sphere the directions that meet the inequality are a cap of at most a hemisphere, and a cell's edges are great circles: what holds at the corners holds in the cell. So the lists drop only points
    /// that never decide, and the floor does not depend on the index.
    fn index(points: &[CoastPoint], n: usize, radius_km: f64, par: &dyn Par) -> (Vec<u32>, Vec<u32>) {
        let reach = |p: &CoastPoint| (p.shelf_km + p.slope_km) * VARIATION.1 / radius_km;
        let widest = points.iter().map(&reach).fold(0.0, f64::max);
        // Half the diagonal of the largest cell, with a margin.
        let cell = core::f64::consts::FRAC_PI_2 / n as f64 * 0.75;
        let buckets = Buckets::new(&points.iter().map(|p| p.at).collect::<Vec<_>>(), widest + cell);
        let rows = par::map(par, 6 * n, &|r| {
            let (f, j) = (r / n, r % n);
            let mut row = Vec::with_capacity(n);
            let mut near: Vec<(f64, u32)> = Vec::new();
            for i in 0..n {
                let centre = face_dir(f, i as f64 + 0.5, j as f64 + 0.5, n);
                let corners = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(a, b)| face_dir(f, (i + a) as f64, (j + b) as f64, n));
                near.clear();
                buckets.around(centre, |q| {
                    let p = &points[q as usize];
                    let d = arc(chord2(centre, p.at));
                    if d - cell < reach(p) {
                        near.push(((d + cell) / p.shelf_km, q));
                    }
                });
                near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let rules_out = |q: &([f64; 4], u32), p: &([f64; 4], u32)| {
                    let (a, b) = (&points[q.1 as usize], &points[p.1 as usize]);
                    let ratio = (a.shelf_km / b.shelf_km).min(a.slope_km / b.slope_km).min(1.0);
                    // Most pairs fail on the distance alone; the power is taken only for the rest.
                    if (0..4).any(|c| q.0[c] > p.0[c]) {
                        return false;
                    }
                    let z2 = if ratio < 1.0 { libm::pow(ratio, 2.0 * RATIO_EXPONENT) } else { 1.0 };
                    (0..4).all(|c| q.0[c] <= z2 * p.0[c])
                };
                let mut kept: Vec<([f64; 4], u32)> = Vec::new();
                for &(_, q) in &near {
                    let p = (corners.map(|c| chord2(c, points[q as usize].at)), q);
                    if !kept.iter().any(|k| rules_out(k, &p)) {
                        kept.push(p);
                    }
                }
                // Backwards over the kept ones: a later point can rule out an earlier one (equal pairs were settled above).
                let mut list: Vec<u32> =
                    (0..kept.len()).filter(|&e| !kept[e + 1..].iter().any(|k| rules_out(k, &kept[e]))).map(|e| kept[e].1).collect();
                list.sort_unstable();
                row.push(list);
            }
            row
        });
        let (mut start, mut ids) = (vec![0u32], Vec::new());
        for list in rows.into_iter().flatten() {
            ids.extend(list);
            start.push(u32::try_from(ids.len()).expect("the index fits u32"));
        }
        (start, ids)
    }

    /// The number of coast points.
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Whether the field has no coast.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The heap bytes of the points and the index.
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(&self.points[..]) + 4 * (self.start.len() + self.ids.len())
    }

    /// The sea floor in metres (at most 0) at the unit direction `d` of field depth `sea` (positive in the sea): the shallowest profile of the coast points, not under the cone of `sea`.
    pub fn floor_m(&self, d: Vec3, sea: f64) -> f64 {
        let (face, s, t) = direction_to_face(&TangentWarp, d);
        let at = |s: f64| (((s + 1.0) * 0.5 * self.cells as f64).max(0.0) as usize).min(self.cells - 1);
        let cell = (face.0 as usize * self.cells + at(t)) * self.cells + at(s);
        let ids = &self.ids[self.start[cell] as usize..self.start[cell + 1] as usize];
        self.shallowest(ids.iter().map(|&k| &self.points[k as usize]), d, sea)
    }

    fn shallowest<'a>(&self, points: impl Iterator<Item = &'a CoastPoint>, d: Vec3, sea: f64) -> f64 {
        let to_earth = crate::classes::EARTH_RADIUS_M / 1000.0 / self.radius_km;
        let shallow = libm::sqrt(TYPICAL_DEPTH / sea.max(1e-9));
        let mut floor = -self.profile.abyssal_depth_m * smoothstep(0.0, CONE_DEPTH, sea);
        for p in points {
            let km = arc(chord2(d, p.at)) * self.radius_km;
            // (km^(3/4))^(1/2) = km^(3/8), by square roots.
            let q = libm::sqrt(libm::sqrt((km * to_earth).max(0.5)));
            let factor = (shallow * q * libm::sqrt(q)).clamp(VARIATION.0, VARIATION.1);
            let x = km / factor;
            if x < p.shelf_km + p.slope_km {
                let steep = ShelfProfile { slope_width_km: p.slope_km, ..self.profile };
                floor = floor.max(steep.floor_m(x, p.shelf_km));
            }
        }
        floor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: GEN-136
    #[test]
    fn the_index_drops_only_points_that_never_decide() {
        // Three islands of unlike size close together, so that wide and narrow shelves overlap; the variation is active (the field's depth is not the typical one).
        let islands = [
            (Vec3::new(1.0, 0.05, 0.02).normalized(), 0.030),
            (Vec3::new(1.0, 0.10, 0.03).normalized(), 0.006),
            (Vec3::new(1.0, 0.02, -0.03).normalized(), 0.010),
        ];
        let field = |d: Vec3| {
            let near = islands.iter().map(|(c, r)| r - libm::sqrt(chord2(d, *c))).fold(f64::NEG_INFINITY, f64::max);
            near * (4.0 + 3.0 * libm::sin(90.0 * d.y) * libm::cos(70.0 * d.z))
        };
        let profile = ShelfProfile { coast_lattice_cells: 128, ..ShelfProfile::earth() };
        let c = CoastPoints::build(&field, &|d| (20.0 * d.y).clamp(0.0, 1.0), profile, 6371.0, 2);
        assert!(c.len() > 100, "{} coast points", c.len());
        let (mut shelf, mut slope, mut listed) = (0usize, 0usize, 0usize);
        for k in 0..40_000 {
            let (a, b) = (f64::from(k % 200) / 200.0, f64::from(k / 200) / 200.0);
            let d = Vec3::new(1.0, 0.16 * a - 0.02, 0.12 * b - 0.07).normalized();
            let sea = -field(d);
            if sea <= 0.0 {
                continue;
            }
            let (indexed, all) = (c.floor_m(d, sea), c.shallowest(c.points.iter(), d, sea));
            assert_eq!(indexed.to_bits(), all.to_bits(), "{d:?}: {indexed} m from the index, {all} m from every point");
            shelf += usize::from(all > -130.0);
            slope += usize::from(all < -130.0 && all > -4000.0);
        }
        listed += c.ids.len();
        assert!(shelf > 1000 && slope > 1000, "the walk covers shelves and slopes: {shelf}, {slope}");
        assert!(listed < c.len() * c.cells * c.cells / 100, "the lists are short: {listed} entries");
    }
}
