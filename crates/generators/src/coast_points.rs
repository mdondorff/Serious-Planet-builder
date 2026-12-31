//! The sea floor from the coast points themselves (GEN-118, GEN-136; the default source's, [`crate::classes::SEA_FLOOR`]): every crossing of the coast carries its own shelf, and the floor at a
//! direction is the shallowest of their profiles, a weighted Voronoi diagram of the coast. No value is stored on a grid and nothing is interpolated.
//!
//! - **Points:** the coast lattice's cells near sea level are sampled [`SUBCELLS`] times finer; a sign change on a sample edge is a coast point.
//! - **Width:** the shelf and the slope scale with the land around the point within [`crate::shelf::IslandShelf::land_reach_km`], so that a small island gets a small shelf and a bay a wide one.
//! - **Seams:** where two shelves meet, the shallower one wins. The line wanders (a noise displaces the direction) and is rounded over a few km (a mean over [`SEAM_POINTS`] displaced reads of the formula).
//! - **Basins:** the floor beyond the slopes is shallower where the continent value is shallow, as between islands.
//! - **Variation:** a sea shallower in the continent field than the usual one at its distance from the coast counts as nearer to it, a deeper one as farther ([`crate::shelf::IslandShelf::typical_depth`]).
//! - **Shoals:** the floor never lies under a cone of the field's own depth ([`crate::shelf::IslandShelf::cone_depth`]): it meets the land at 0, and an island too small for the samples stands on a slope instead of a wall.
//!
//! GPU-free, `libm`, integer indices: the same bytes for any thread count (CON-14).

use crate::height::layer_noise_turned;
use crate::shelf::ShelfProfile;
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::par::{self, Par};
use planet_core::{smoothstep, Face, Vec3};
use std::sync::OnceLock;

/// Samples per edge of a coast lattice cell near the coast: about 2.4 km at 512 cells.
pub const SUBCELLS: usize = 8;
/// A cell is sampled finer when a corner lies within this field depth of sea level, a half, a quarter of a cell within `2^(-3/4)` of the depth of the size before: the field's depth grows with the distance to
/// the power 3/4 ([`crate::shelf::IslandShelf::typical_depth`]). Numerical: without the steps down the same points are found, 0.04 loses 29 of 457,946.
const FIELD_REACH: f64 = 0.06;
/// Index cells per edge of the blocks the index is built in.
const BLOCK: usize = 4;
/// The exponent of a ratio of distances that keeps a ratio of effective distances: 1 over the least logarithmic slope (1 - 1/2 * 3/4) of the effective distance.
const RATIO_EXPONENT: f64 = 1.6;
/// Half the diagonal of an index cell is at most this share of a quarter circle over the cells of an edge: sqrt(2/3) at a cube corner, where the cells of the tangent warp are rhombi, and 0.71 at a face centre.
const HALF_DIAGONAL: f64 = 0.82;
/// The layers of the noise that displaces a direction, one a component, and its octaves (the finest is an eighth of the longest wavelength).
const LAYER_WANDER: [u64; 3] = [0x5348_0001, 0x5348_0002, 0x5348_0003];
const WANDER_OCTAVES: u32 = 4;
/// The reads a seam is rounded over: points of a spiral over the unit sphere, their parts along the surface. Along any line of the surface they lie nearly evenly, so that no two reads cross a
/// seam together, and the set does not depend on a tangent basis.
pub const SEAM_POINTS: usize = 12;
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
    index: Index,
    profile: ShelfProfile,
    radius_km: f64,
    seed: u64,
    /// The points of [`SEAM_POINTS`].
    around: [Vec3; SEAM_POINTS],
}

/// Per cell of the cube faces the coast points that can give the floor there, built in blocks of [`BLOCK`] x [`BLOCK`] cells on the first read of one. A block is a function of the points alone, so the
/// reads do not depend on their order or their threads.
#[derive(Debug)]
struct Index {
    buckets: Buckets,
    /// The reach in radians of a km of profile width, with the variation at its most.
    farthest: f64,
    /// How far in radians the floor is read from the asked direction.
    displacement: f64,
    blocks: Vec<OnceLock<Box<Block>>>,
}

#[derive(Debug, Default)]
struct Block {
    /// Per cell the end of its list in `ids`; it starts at the end of the one before.
    end: [u32; BLOCK * BLOCK],
    ids: Vec<u32>,
    /// Whether no point reaches the cell even from a displaced direction: the floor is the open sea's.
    open: [bool; BLOCK * BLOCK],
}

/// Points in cubic cells at least `reach` wide: everything within `reach` (a chord) of a point lies in the 27 cells around it.
#[derive(Debug)]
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
    let corners = |f: usize, i: usize, j: usize| {
        let (low, high) = (&nodes[f * (n + 1) + j], &nodes[f * (n + 1) + j + 1]);
        [low[i], low[i + 1], high[i], high[i + 1]]
    };
    let rows = par::map(par, 6 * n, &|r| {
        let (f, j) = (r / n, r % n);
        let (mut found, mut land) = (Vec::new(), Vec::with_capacity(n));
        for i in 0..n {
            let c = corners(f, i, j);
            if !finer(&c, FIELD_REACH) {
                land.push(if c[0] < 0.0 { 0.0 } else { 1.0 });
                continue;
            }
            let mut cell = Samples { value: [f64::NAN; SIDE * SIDE], land: [false; SIDE * SIDE] };
            let at = |a: usize, b: usize| face_dir(f, (i * SUBCELLS + a) as f64, (j * SUBCELLS + b) as f64, n * SUBCELLS);
            cell.refine(&|a, b| signed(at(a, b)), 0, 0, SUBCELLS, FIELD_REACH);
            let mut on_land = 0usize;
            for b in 0..SIDE {
                for a in 0..SIDE {
                    let v0 = cell.value[b * SIDE + a];
                    on_land += usize::from(cell.land[b * SIDE + a] && a < SUBCELLS && b < SUBCELLS);
                    let mut edge = |right: usize, down: usize| {
                        let v1 = cell.value[(b + down) * SIDE + a + right];
                        if !v0.is_nan() && !v1.is_nan() && (v0 < 0.0) != (v1 < 0.0) {
                            let w = v0 / (v0 - v1);
                            // The edge's place on the face's fine lattice: the cells that share it give the same point.
                            let row = 6 * (j * SUBCELLS + b) + f;
                            let key = ((row * (n * SUBCELLS + 1) + i * SUBCELLS + a) * 2 + down) as u64;
                            found.push((key, (at(a, b) * (1.0 - w) + at(a + right, b + down) * w).normalized()));
                        }
                    };
                    if a < SUBCELLS {
                        edge(1, 0);
                    }
                    if b < SUBCELLS {
                        edge(0, 1);
                    }
                }
            }
            land.push(on_land as f64 / (SUBCELLS * SUBCELLS) as f64);
        }
        (found, land)
    });
    let (mut points, mut land) = (Vec::new(), Vec::with_capacity(6 * n * n));
    for (p, l) in rows {
        points.extend(p);
        land.extend(l);
    }
    points.sort_unstable_by_key(|p: &(u64, Vec3)| p.0);
    points.dedup_by_key(|p| p.0);
    (points.into_iter().map(|p| p.1).collect(), land)
}

/// Whether a square is sampled finer: land and sea among its corners, or a corner within `reach` of sea level.
fn finer(corners: &[f64; 4], reach: f64) -> bool {
    corners.iter().any(|v| (*v < 0.0) != (corners[0] < 0.0) || libm::fabs(*v) < reach)
}

/// The samples along an edge of a finely sampled cell.
const SIDE: usize = SUBCELLS + 1;

/// The samples of a finely sampled cell: NaN where none was taken, and there the side of the square around it.
struct Samples {
    value: [f64; SIDE * SIDE],
    land: [bool; SIDE * SIDE],
}

impl Samples {
    /// Samples the square of `size` at `(a, b)`, and its quarters where the coast may cross it.
    fn refine(&mut self, signed: &dyn Fn(usize, usize) -> f64, a: usize, b: usize, size: usize, reach: f64) {
        let corners = [(a, b), (a + size, b), (a, b + size), (a + size, b + size)].map(|(a, b)| {
            let at = b * SIDE + a;
            if self.value[at].is_nan() {
                self.value[at] = signed(a, b);
                self.land[at] = self.value[at] >= 0.0;
            }
            self.value[at]
        });
        if size == 1 {
            return;
        }
        if finer(&corners, reach) {
            let (half, reach) = (size / 2, reach * core::f64::consts::FRAC_1_SQRT_2 * QUARTER_ROOT);
            for (i, j) in [(0, 0), (half, 0), (0, half), (half, half)] {
                self.refine(signed, a + i, b + j, half, reach);
            }
            return;
        }
        for y in b..=b + size {
            for x in a..=a + size {
                if self.value[y * SIDE + x].is_nan() {
                    self.land[y * SIDE + x] = corners[0] >= 0.0;
                }
            }
        }
    }
}

/// `2^(-1/4)`.
const QUARTER_ROOT: f64 = 0.840_896_415_253_714_6;

impl CoastPoints {
    /// The coast points of the field `signed` (land at 0 and above, sea below) on a planet of `radius_km` with the widths of `profile`, the margin activity read from `activity` at every point, on
    /// `threads` threads (the bytes do not depend on the count). `seed` drives the noise of the seams.
    pub fn build(
        signed: &(dyn Fn(Vec3) -> f64 + Sync),
        activity: &(dyn Fn(Vec3) -> f64 + Sync),
        profile: ShelfProfile,
        radius_km: f64,
        seed: u64,
        threads: usize,
    ) -> CoastPoints {
        assert!(radius_km > 0.0 && radius_km.is_finite(), "the radius is positive");
        let profile = ShelfProfile::new(profile);
        let n = profile.coast_lattice_cells;
        let par: &dyn Par = &threads;
        let (coast, land) = crossings(signed, n, par);
        let points = Self::with_widths(&coast, &land, activity, &profile, radius_km, par);
        let index = Self::index(&points, n, profile.islands.variation.1 / radius_km, displacement(&profile) / radius_km);
        CoastPoints { points, cells: n, index, profile, radius_km, seed, around: spiral() }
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
        let reach = (profile.islands.land_reach_km / radius_km).max(2.0 * core::f64::consts::FRAC_PI_2 / n as f64);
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
            let bay = 1.0 + profile.islands.bay_widening * (share - 1.0).max(0.0);
            CoastPoint {
                at,
                shelf_km: (profile.width_km(activity(at)) * size * bay).max(profile.islands.min_shelf_km),
                slope_km: profile.slope_width_km * (profile.islands.min_slope_share + (1.0 - profile.islands.min_slope_share) * size),
            }
        };
        let chunks =
            par::map(par, coast.len().div_ceil(CHUNK), &|c| coast[c * CHUNK..].iter().take(CHUNK).map(|&p| widths(p)).collect::<Vec<_>>());
        chunks.into_iter().flatten().collect()
    }

    /// The index of `points` over cells of `n` an edge, empty: see [`Index`] for `farthest` and `displacement`.
    fn index(points: &[CoastPoint], n: usize, farthest: f64, displacement: f64) -> Index {
        let widest = points.iter().map(|p| (p.shelf_km + p.slope_km) * farthest).fold(0.0, f64::max);
        let half_diagonal = core::f64::consts::FRAC_PI_2 / n as f64 * HALF_DIAGONAL;
        let buckets = Buckets::new(&points.iter().map(|p| p.at).collect::<Vec<_>>(), widest + half_diagonal + displacement);
        let edge = n.div_ceil(BLOCK);
        Index { buckets, farthest, displacement, blocks: (0..6 * edge * edge).map(|_| OnceLock::new()).collect() }
    }

    /// Per cell of the block at `(column, row)` of face `f` the points that can give the floor somewhere in it.
    ///
    /// A point `q` rules out `p` in a cell when `|x - q| <= z |x - p|` at the cell's four corners, with `z <= 1` such that `q`'s wider or narrower profile is then nowhere the deeper one. On the unit
    /// sphere the directions that meet the inequality are a cap of at most a hemisphere, and a cell's edges are great circles: what holds at the corners holds in the cell. So the lists drop only points
    /// that never decide, and the floor does not depend on the index.
    fn block(&self, f: usize, column: usize, row: usize) -> Block {
        let (n, points, Index { buckets, farthest, displacement, .. }) = (self.cells, &self.points, &self.index);
        let reach = |p: &CoastPoint| (p.shelf_km + p.slope_km) * farthest;
        let half_diagonal = core::f64::consts::FRAC_PI_2 / n as f64 * HALF_DIAGONAL;
        let mut block = Block::default();
        let mut near: Vec<(f64, u32)> = Vec::new();
        for k in 0..BLOCK * BLOCK {
            let (i, j) = (column * BLOCK + k % BLOCK, row * BLOCK + k / BLOCK);
            if i < n && j < n {
                let centre = face_dir(f, i as f64 + 0.5, j as f64 + 0.5, n);
                let corners = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(a, b)| face_dir(f, (i + a) as f64, (j + b) as f64, n));
                let cell = corners.iter().map(|c| arc(chord2(centre, *c))).fold(0.0, f64::max) * (1.0 + 1e-9);
                debug_assert!(cell <= half_diagonal, "a cell of {cell} rad, over the bound {half_diagonal}");
                near.clear();
                let mut open = true;
                buckets.around(centre, |q| {
                    let p = &points[q as usize];
                    let d = arc(chord2(centre, p.at));
                    open &= d - cell - displacement >= reach(p);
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
                    // The margin keeps a point that a rounding could make the deciding one.
                    (0..4).all(|c| q.0[c] <= z2 * p.0[c] * (1.0 - 1e-12))
                };
                let mut kept: Vec<([f64; 4], u32)> = Vec::new();
                for &(_, q) in &near {
                    let p = (corners.map(|c| chord2(c, points[q as usize].at)), q);
                    if !kept.iter().any(|k| rules_out(k, &p)) {
                        kept.push(p);
                    }
                }
                // Backwards over the kept ones: a later point can rule out an earlier one (never both each other: the margin).
                let mut list: Vec<u32> =
                    (0..kept.len()).filter(|&e| !kept[e + 1..].iter().any(|k| rules_out(k, &kept[e]))).map(|e| kept[e].1).collect();
                list.sort_unstable();
                block.ids.extend(list);
                block.open[k] = open;
            }
            block.end[k] = u32::try_from(block.ids.len()).expect("the index fits u32");
        }
        block
    }

    /// The points of the index cell of `d`, and whether the cell is open sea.
    fn listed(&self, d: Vec3) -> (&[u32], bool) {
        let n = self.cells;
        let (face, s, t) = direction_to_face(&TangentWarp, d);
        let at = |s: f64| (((s + 1.0) * 0.5 * n as f64).max(0.0) as usize).min(n - 1);
        let (f, i, j) = (face.0 as usize, at(s), at(t));
        let (edge, column, row) = (n.div_ceil(BLOCK), i / BLOCK, j / BLOCK);
        let block = self.index.blocks[(f * edge + row) * edge + column].get_or_init(|| Box::new(self.block(f, column, row)));
        let k = (j % BLOCK) * BLOCK + i % BLOCK;
        let start = if k == 0 { 0 } else { block.end[k - 1] };
        (&block.ids[start as usize..block.end[k] as usize], block.open[k])
    }

    /// The number of coast points.
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Whether the field has no coast.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The heap bytes of the points and of the index as far as it is built.
    pub fn bytes(&self) -> usize {
        let index = &self.index;
        let built: usize = index.blocks.iter().filter_map(|b| b.get()).map(|b| std::mem::size_of::<Block>() + 4 * b.ids.capacity()).sum();
        std::mem::size_of_val(&self.points[..])
            + std::mem::size_of_val(&index.blocks[..])
            + 4 * (index.buckets.start.len() + index.buckets.ids.len())
            + built
    }

    /// The sea floor in metres (at most 0) at the unit direction `d` of field depth `sea` (positive in the sea): the shallowest profile of the coast points, not under the cone of `sea`, with the
    /// lines between two shelves wandering and rounded.
    pub fn floor_m(&self, d: Vec3, sea: f64) -> f64 {
        let sea = sea.max(0.0);
        if self.listed(d).1 {
            return self.shallowest([].into_iter(), d, sea);
        }
        self.displaced_floor_m(d, sea)
    }

    /// [`floor_m`](Self::floor_m) through the displaced reads, also where no point is in reach.
    fn displaced_floor_m(&self, d: Vec3, sea: f64) -> f64 {
        let offshore = sea / (sea + self.profile.islands.offshore_depth);
        let d = self.wander(d, offshore);
        let r = self.profile.islands.seam_km / self.radius_km * offshore;
        if r == 0.0 {
            return self.sharp_floor_m(d, sea);
        }
        let sum: f64 = self.around.iter().map(|&c| self.sharp_floor_m((d + (c - d * c.dot(d)) * r).normalized(), sea)).sum();
        sum / SEAM_POINTS as f64
    }

    /// `d` displaced along the surface by the noise of the seams, `share` of it.
    fn wander(&self, d: Vec3, share: f64) -> Vec3 {
        let p = &self.profile.islands;
        let amplitude = p.wander_share * share;
        if amplitude == 0.0 {
            return d;
        }
        let (mut o, mut km) = (Vec3::new(0.0, 0.0, 0.0), p.wander_km);
        for octave in 0..WANDER_OCTAVES {
            // A cell of the noise is half a wavelength.
            let at = d * (2.0 * self.radius_km / km);
            let n = |k: usize| layer_noise_turned(self.seed, LAYER_WANDER[k], octave, at);
            o = o + Vec3::new(n(0), n(1), n(2)) * (amplitude * km / self.radius_km);
            km *= 0.5;
        }
        (d + o - d * o.dot(d)).normalized()
    }

    /// The shallowest profile at `d` itself, through the index.
    fn sharp_floor_m(&self, d: Vec3, sea: f64) -> f64 {
        self.shallowest(self.listed(d).0.iter().map(|&k| &self.points[k as usize]), d, sea)
    }

    fn shallowest<'a>(&self, points: impl Iterator<Item = &'a CoastPoint>, d: Vec3, sea: f64) -> f64 {
        let to_earth = crate::classes::EARTH_RADIUS_M / 1000.0 / self.radius_km;
        let islands = &self.profile.islands;
        let (b0, b1) = islands.basin_range;
        let deep = islands.basin_depth_m + (self.profile.abyssal_depth_m - islands.basin_depth_m) * smoothstep(b0, b1, sea);
        let shallow = libm::sqrt(islands.typical_depth / sea.max(1e-9));
        let mut floor = -deep * smoothstep(0.0, islands.cone_depth, sea);
        for p in points {
            let km = arc(chord2(d, p.at)) * self.radius_km;
            let own = ShelfProfile { slope_width_km: p.slope_km, abyssal_depth_m: deep, ..self.profile };
            // With the variation at its limit the point is at its shallowest: most points cannot win, and the rest of their work is saved.
            let nearest = km / islands.variation.1;
            if nearest >= p.shelf_km + p.slope_km || own.floor_m(nearest, p.shelf_km) <= floor {
                continue;
            }
            // The typical depth's root, `u^(3/8)`, by square roots; `u` levels off at half a km, less than a sample.
            let e = km * to_earth;
            let q = libm::sqrt(libm::sqrt(libm::sqrt(e * e + 0.25)));
            let x = km / level_off(shallow * q * libm::sqrt(q), islands.variation);
            if x < p.shelf_km + p.slope_km {
                floor = floor.max(own.floor_m(x, p.shelf_km));
            }
        }
        floor
    }
}

/// The farthest a read of the floor lies from the asked direction, in km: the noise at its most in all three components and octaves, and the rounding.
fn displacement(profile: &ShelfProfile) -> f64 {
    let p = &profile.islands;
    // The octaves halve: their sum is under twice the first.
    2.0 * libm::sqrt(3.0) * p.wander_share * p.wander_km + p.seam_km
}

/// The points a seam is rounded over: a golden-angle spiral, evenly over the unit sphere.
fn spiral() -> [Vec3; SEAM_POINTS] {
    core::array::from_fn(|k| {
        let z = 1.0 - (2 * k + 1) as f64 / SEAM_POINTS as f64;
        let (r, a) = (libm::sqrt(1.0 - z * z), k as f64 * core::f64::consts::PI * (3.0 - libm::sqrt(5.0)));
        Vec3::new(r * libm::cos(a), r * libm::sin(a), z)
    })
}

/// `f` near 1, levelling off towards the limits `low` and `high` without reaching them: `1 + t / sqrt(1 + (t / (h - 1))^2)`, `t` the excess of `f` over 1 and `h` the upper limit, and the same on
/// `1 / f` below 1. Its logarithmic slope lies in `[0, 1]`, as a clamp's does ([`RATIO_EXPONENT`]), and it has no corner.
fn level_off(f: f64, (low, high): (f64, f64)) -> f64 {
    let up = |f: f64, h: f64| {
        let (t, w) = (f - 1.0, (f - 1.0) / (h - 1.0));
        1.0 + t / libm::sqrt(1.0 + w * w)
    };
    if f >= 1.0 {
        up(f, high)
    } else {
        1.0 / up(1.0 / f, 1.0 / low)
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
        let c = CoastPoints::build(&field, &|d| (20.0 * d.y).clamp(0.0, 1.0), profile, 6371.0, 7, 2);
        assert!(c.len() > 100, "{} coast points", c.len());
        let (mut shelf, mut slope, mut listed) = (0usize, 0usize, 0usize);
        for k in 0..40_000 {
            let (a, b) = (f64::from(k % 200) / 200.0, f64::from(k / 200) / 200.0);
            let d = Vec3::new(1.0, 0.16 * a - 0.02, 0.12 * b - 0.07).normalized();
            let sea = -field(d);
            if sea <= 0.0 {
                continue;
            }
            let (indexed, all) = (c.sharp_floor_m(d, sea), c.shallowest(c.points.iter(), d, sea));
            assert_eq!(indexed.to_bits(), all.to_bits(), "{d:?}: {indexed} m from the index, {all} m from every point");
            shelf += usize::from(all > -130.0);
            slope += usize::from(all < -130.0 && all > -4000.0);
        }
        listed += c.index.blocks.iter().filter_map(|b| b.get()).map(|b| b.ids.len()).sum::<usize>();
        assert!(shelf > 1000 && slope > 1000, "the walk covers shelves and slopes: {shelf}, {slope}");
        assert!(listed < c.len() * c.cells * c.cells / 100, "the lists are short: {listed} entries");
    }

    // spec: GEN-136
    #[test]
    fn the_index_is_complete_at_the_tips_of_the_cells_at_every_cube_corner() {
        // The cells at a cube corner are the longest. One coast point stands beyond a tip of such a cell, so far that its profile only just reaches the tip: nothing else gives the floor there.
        let (n, radius_km) = (16, 6371.0);
        // A typical depth far over the sea's brings the variation to its limit; one deep floor keeps the cone below the profile.
        let islands = crate::shelf::IslandShelf { typical_depth: 10.0, basin_depth_m: 4500.0, ..crate::shelf::IslandShelf::earth() };
        let profile = ShelfProfile { coast_lattice_cells: n, islands, ..ShelfProfile::earth() };
        let (shelf_km, slope_km, sea) = (12.7, 40.8, 0.036);
        let farthest = profile.islands.variation.1 / radius_km;
        let mut worst = 0.0f64;
        for f in 0..6 {
            for (i, j) in [(0, 0), (n - 1, 0), (0, n - 1), (n - 1, n - 1)] {
                let centre = face_dir(f, i as f64 + 0.5, j as f64 + 0.5, n);
                for (a, b) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    // A hair inside the cell, on the way from its middle to the tip.
                    let inside = |v: f64| 0.5 + (v - 0.5) * (1.0 - 1e-6);
                    let tip = face_dir(f, i as f64 + inside(a), j as f64 + inside(b), n);
                    for share in [0.60, 0.75, 0.85] {
                        let beyond = (shelf_km + slope_km) * farthest * share;
                        let out = (tip - centre * tip.dot(centre)).normalized();
                        let to_tip = libm::acos(tip.dot(centre).clamp(-1.0, 1.0));
                        let at = centre * libm::cos(to_tip + beyond) + out * libm::sin(to_tip + beyond);
                        let points = vec![CoastPoint { at, shelf_km, slope_km }];
                        let index = CoastPoints::index(&points, n, farthest, 0.0);
                        let c = CoastPoints { points, cells: n, index, profile, radius_km, seed: 7, around: spiral() };
                        let (indexed, all) = (c.sharp_floor_m(tip, sea), c.shallowest(c.points.iter(), tip, sea));
                        assert_eq!(
                            indexed.to_bits(),
                            all.to_bits(),
                            "face {f}, cell {i}, {j}: {indexed} m from the index, {all} m from every point"
                        );
                        worst = worst.max(all - c.shallowest([].into_iter(), tip, sea));
                    }
                }
            }
        }
        assert!(worst > 500.0, "the point gives the floor at the tips: it lifts it by {worst} m at most");
    }

    // spec: GEN-118
    #[test]
    fn the_variation_levels_off_between_its_limits_and_its_logarithmic_slope_is_a_share() {
        // The proof of the index rests on the slope (RATIO_EXPONENT).
        let (low, high) = (0.5, 1.6);
        let at = |k: i32| level_off(libm::exp(f64::from(k) * 0.01), (low, high));
        for k in -1500..1500 {
            let (a, b) = (at(k), at(k + 1));
            let slope = libm::log(b / a) / 0.01;
            assert!((-1e-9..=1.0 + 1e-9).contains(&slope), "slope {slope} at exp({k} / 100)");
            assert!(a >= low && a <= high, "{a} at exp({k} / 100) is outside the limits");
        }
        assert!((at(1) - 1.01).abs() < 1e-3 && (at(-1) - 0.99).abs() < 1e-3, "near 1 it is the value itself");
    }

    // spec: GEN-136
    #[test]
    fn a_cell_is_open_sea_only_where_no_displaced_read_finds_a_coast() {
        let c = Vec3::new(1.0, 0.985, 1.012).normalized();
        let field = |d: Vec3| 0.004 - libm::sqrt(chord2(d, c));
        let profile = ShelfProfile { coast_lattice_cells: 128, ..ShelfProfile::earth() };
        let points = CoastPoints::build(&field, &|_| 0.0, profile, 6371.0, 7, 2);
        let (mut open, mut near) = (0usize, 0usize);
        for k in 0..40_000 {
            let (a, b) = (f64::from(k % 200) / 100.0 - 1.0, f64::from(k / 200) / 100.0 - 1.0);
            let d = (c + Vec3::new(1.0, -1.0, 0.0) * (a * 0.03) + Vec3::new(1.0, 1.0, -2.0) * (b * 0.02)).normalized();
            let (fast, full) = (points.floor_m(d, 0.03), points.displaced_floor_m(d, 0.03));
            assert!((fast - full).abs() < 1e-9, "{d:?}: {fast} m with the open cells, {full} m without");
            open += usize::from(points.listed(d).1);
            near += usize::from(!points.listed(d).1);
        }
        assert!(open > 5000 && near > 5000, "the walk covers the open sea and the island: {open}, {near}");
    }

    /// A generator of the tests: numbers in `[0, 1)`.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> f64 {
            self.0 = planet_core::hash::mix64(self.0.wrapping_add(0x9e37_79b9_7f4a_7c15));
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn direction(&mut self) -> Vec3 {
            loop {
                let v = Vec3::new(self.next() * 2.0 - 1.0, self.next() * 2.0 - 1.0, self.next() * 2.0 - 1.0);
                if v.dot(v) > 0.01 && v.dot(v) < 1.0 {
                    return v.normalized();
                }
            }
        }
    }

    fn of_points(points: Vec<CoastPoint>, profile: ShelfProfile, radius_km: f64, seed: u64) -> CoastPoints {
        let n = profile.coast_lattice_cells;
        let index = CoastPoints::index(&points, n, profile.islands.variation.1 / radius_km, displacement(&profile) / radius_km);
        CoastPoints { points, cells: n, index, profile, radius_km, seed, around: spiral() }
    }

    // spec: GEN-136
    #[test]
    fn points_of_any_widths_are_indexed_exactly() {
        // The floor over every point, written out without the early skip.
        let all = |c: &CoastPoints, d: Vec3, sea: f64| {
            let islands = &c.profile.islands;
            let mut floor = c.shallowest([].into_iter(), d, sea);
            let deep = islands.basin_depth_m
                + (c.profile.abyssal_depth_m - islands.basin_depth_m) * smoothstep(islands.basin_range.0, islands.basin_range.1, sea);
            for p in &c.points {
                let km = arc(chord2(d, p.at)) * c.radius_km;
                let e = km * (crate::classes::EARTH_RADIUS_M / 1000.0 / c.radius_km);
                let q = libm::sqrt(libm::sqrt(libm::sqrt(e * e + 0.25)));
                let x = km / level_off(libm::sqrt(islands.typical_depth / sea.max(1e-9)) * q * libm::sqrt(q), islands.variation);
                let own = ShelfProfile { slope_width_km: p.slope_km, abyssal_depth_m: deep, ..c.profile };
                floor = floor.max(own.floor_m(x, p.shelf_km));
            }
            floor
        };
        let mut r = Random(12345);
        let (mut differ, mut worst, mut lifted) = (0u32, 0.0f64, 0u32);
        for world in 0..12usize {
            let centre = [Vec3::new(1.0, 1.0, 1.0).normalized(), Vec3::new(1.0, 1.0, 0.1).normalized(), r.direction()][world % 3];
            let points = (0..200)
                .map(|_| {
                    let at = (centre + r.direction() * (r.next() * 0.15)).normalized();
                    CoastPoint { at, shelf_km: 0.5 + 112.0 * r.next() * r.next(), slope_km: 31.5 + 58.5 * r.next() }
                })
                .collect();
            let islands = crate::shelf::IslandShelf {
                variation: [(0.5, 1.6), (0.2, 3.0), (0.9, 1.1)][world % 3],
                ..crate::shelf::IslandShelf::earth()
            };
            let profile = ShelfProfile { coast_lattice_cells: [16, 32, 64, 128][world % 4], islands, ..ShelfProfile::earth() };
            let c = of_points(points, profile, [6371.0, 3000.0, 1000.0, 12000.0][world / 3], 7);
            for _ in 0..10_000 {
                let d = (centre + r.direction() * (r.next() * 0.3)).normalized();
                let sea = libm::exp(r.next() * 12.0 - 12.0);
                let (indexed, full) = (c.sharp_floor_m(d, sea), all(&c, d, sea));
                differ += u32::from(indexed.to_bits() != full.to_bits());
                worst = worst.max((indexed - full).abs());
                lifted += u32::from(full > c.shallowest([].into_iter(), d, sea));
            }
        }
        assert!(differ == 0, "{differ} of 120,000 reads differ from the read over every point, by up to {worst} m");
        assert!(lifted > 20_000, "the points give the floor in {lifted} reads");
    }

    // spec: GEN-136
    #[test]
    fn a_cell_just_out_of_reach_is_not_open_sea() {
        // One coast point a little beyond its reach from a cell's tip, with the variation at its most: only a displaced read finds it.
        let n = 128;
        let islands = crate::shelf::IslandShelf { typical_depth: 10.0, basin_depth_m: 4500.0, ..crate::shelf::IslandShelf::earth() };
        let profile = ShelfProfile { coast_lattice_cells: n, islands, ..ShelfProfile::earth() };
        let mut r = Random(9);
        let (mut worst, mut found) = (0.0f64, 0.0f64);
        for t in 0..240usize {
            let (i, j) = ((r.next() * n as f64).floor(), (r.next() * n as f64).floor());
            let centre = face_dir(t % 6, i + 0.5, j + 0.5, n);
            let tip = face_dir(t % 6, i + 1e-6, j + 1e-6, n);
            let (shelf_km, slope_km) = (12.7, 40.8);
            let beyond = (shelf_km + slope_km) * islands.variation.1 / 6371.0 * (1.0 + 0.1 * r.next());
            let out = (tip - centre * tip.dot(centre)).normalized();
            let a = libm::acos(tip.dot(centre).clamp(-1.0, 1.0)) + beyond;
            let point = CoastPoint { at: centre * libm::cos(a) + out * libm::sin(a), shelf_km, slope_km };
            let c = of_points(vec![point], profile, 6371.0, t as u64);
            for k in 0..20 {
                let d = (tip + (centre - tip) * (f64::from(k) * 0.015)).normalized();
                let sea = [0.02, 0.036, 0.06, 0.1][k as usize % 4];
                let (fast, full) = (c.floor_m(d, sea), c.displaced_floor_m(d, sea));
                worst = worst.max((fast - full).abs());
                found = found.max(full - c.shallowest([].into_iter(), d, sea));
            }
        }
        assert!(worst < 1e-9, "a cell marked as open sea loses {worst} m of a coast point's slope");
        assert!(found > 10.0, "the displaced reads find the point: {found} m at most");
    }

    // spec: GEN-118
    #[test]
    fn an_octave_displaces_by_at_most_its_share_and_all_by_less_than_the_bound() {
        let profile = ShelfProfile { coast_lattice_cells: 4, ..ShelfProfile::earth() };
        let c = of_points(Vec::new(), profile, 6371.0, 7);
        let bound = displacement(&profile) - profile.islands.seam_km;
        let mut r = Random(5);
        let most = (0..100_000).map(|_| r.direction()).map(|d| libm::sqrt(chord2(c.wander(d, 1.0), d)) * 6371.0).fold(0.0, f64::max);
        // Two components along the surface, the octaves' sum under twice the first.
        let share = 2.0 * libm::sqrt(3.0) * 0.12 * 48.0;
        assert!((bound - share).abs() < 1e-9 && most < bound && most > 0.4 * bound, "displaced by up to {most} km, bound {bound} km");
    }

    // spec: GEN-136
    #[test]
    fn half_the_diagonal_of_every_cell_is_under_the_bound() {
        for n in [4, 16, 64, 256] {
            let bound = core::f64::consts::FRAC_PI_2 / n as f64 * HALF_DIAGONAL;
            for (i, j) in (0..n * n).map(|c| (c % n, c / n)) {
                let centre = face_dir(0, i as f64 + 0.5, j as f64 + 0.5, n);
                let far =
                    [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(a, b)| arc(chord2(centre, face_dir(0, (i + a) as f64, (j + b) as f64, n))));
                assert!(far.iter().all(|d| *d < bound), "cell {i}, {j} of {n}: {far:?} rad, over {bound}");
            }
        }
    }

    // spec: GEN-136
    #[test]
    fn no_crossing_is_lost_beside_a_cell_that_is_not_sampled() {
        // A slit of sea level across the border of a sampled and a skipped cell: every sign change on the border's samples is a point.
        let n = 16;
        let border = face_dir(0, 9.0, 8.5, n);
        let field = |d: Vec3| {
            let (_, s, _) = direction_to_face(&TangentWarp, d);
            let x = (s + 1.0) * 0.5 * n as f64;
            // Shallow in column 8 (its left corners within the reach), deep from its right side on, and an islet on the border.
            let base = if d.x > 0.9 && x < 8.5 { -0.01 } else { -0.5 };
            if libm::sqrt(chord2(d, border)) < 0.03 {
                0.2
            } else {
                base
            }
        };
        let (points, _) = crossings(&field, n, &1usize);
        let on_border = points
            .iter()
            .filter(|p| {
                let (_, s, _) = direction_to_face(&TangentWarp, **p);
                libm::fabs((s + 1.0) * 0.5 * n as f64 - 9.0) < 1e-6
            })
            .count();
        assert_eq!(on_border, 2, "the islet's coast crosses the border column twice");
    }
}
