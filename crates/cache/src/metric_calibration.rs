//! The calibration of geometric gate metrics (TEST-155, BUILD-069): straight synthetic valleys at five angles, with a smooth floor and three lattice defects, on three
//! backgrounds. A metric passes when every smooth case reads inside its band (it is angle-invariant) and every defect case reads outside it (it detects its defect).
//! Every function is pure: the same input gives the same bits. Spec values live in TEST-155's and BUILD-069's Detail.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use planet_generators::bake::Grid;

use crate::river_suite;

/// The cases' grid: `N` x `N` cells of R1h's L cell.
pub const N: usize = 256;
pub const CELL_M: f64 = 101.802;
/// The valleys' angles against the grid's x axis (degrees, counter-clockwise towards +y).
pub const ANGLES_DEG: [f64; 5] = [0.0, 22.5, 45.0, 67.5, 135.0];
/// The valley's axis passes this far (cells) across itself from the grid's centre, so that no floor lies on cell centres.
pub const OFFSET_CELLS: f64 = 0.37;
/// The zone: the cells within this many cells of the axis.
pub const ZONE_CELLS: f64 = 12.0;
/// The box: the grid less this many cells at each edge.
pub const BOX_MARGIN: usize = 16;
/// The valley wall's slope (m/m) and its depth (m) at the grid's centre; the depth grows downstream by `GRADE` (m/m), so the floor falls at `GRADE`.
pub const WALL: f64 = 0.12;
pub const DEPTH_M: f64 = 80.0;
pub const GRADE: f64 = 0.002;
/// The sawtooth: `SAW_M` times `(x mod SAW_PERIOD) / SAW_PERIOD` (the cell's x index) added on the cells within `SAW_HALF_WIDTH` cells of the axis.
pub const SAW_M: f64 = 5.0;
pub const SAW_PERIOD: usize = 8;
pub const SAW_HALF_WIDTH: f64 = 1.5;
/// The flat background's height (m).
pub const FLAT_M: f64 = 200.0;
/// The fBm background: integer-hashed value noise with a quintic fade, one octave per lattice spacing (cells; primes, so that no octave is locked to the 8-cell phase),
/// the first octave's amplitude `FBM_AMP_M`, each next one half, on `FLAT_M`.
pub const FBM_SPACINGS: [usize; 4] = [37, 19, 11, 7];
pub const FBM_AMP_M: f64 = 20.0;
pub const FBM_SEED: u64 = 155;
/// The 814 m facet defect (TEST-177): a pyramid `FACET_M` high on the lattice of `SAW_PERIOD` cells (creases on the lines whose index is 0 and 4 mod 8), added everywhere.
pub const FACET_M: f64 = 4.0;
/// The windows (radius, cells) the lattice pull compares (TEST-177): 3 x 3 and 17 x 17.
pub const PULL_SMALL: usize = 1;
pub const PULL_LARGE: usize = 8;
/// The chord of the reported absolute share spans this many steps of the channel path (TEST-177).
pub const CHORD_SHORT: usize = 8;
/// The straight-run measure counts runs longer than this (m).
pub const STRAIGHT_RUN_M: f64 = 2000.0;
/// M4 reads the cells within this many cells of the channel path.
pub const M4_CELLS: f64 = 4.0;

/// The valley's cross-section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// `WALL * d`, `d` the distance to the floor (m).
    V,
    /// `WALL * (sqrt(d^2 + L^2) - L)`, L one cell: a round floor.
    Round,
}

/// The valley's floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Floor {
    /// The distance to the true axis.
    Smooth,
    /// The distance to the axis's 4-connected raster cells: a staircase floor.
    Stair4,
    /// The distance to the axis's 8-connected raster cells.
    Stair8,
    /// The smooth floor plus a lattice-locked sawtooth.
    Sawtooth,
    /// The smooth floor plus a pyramid on the 814 m lattice (TEST-177's facet defect).
    Facet814,
    /// A smooth valley field registered to the 814 m lattice (TEST-181): parallel valleys `FIELD_SPACING_CELLS` apart, their floors at cell centres of the 8-cell lattice at 0 degrees.
    LatticeValleys,
    /// A one-cell D8 trench (TEST-182): the sharp V floor and a notch of `NOTCH_M` along the axis's 8-connected raster cells, whatever the profile; a defect at every angle.
    Trench1,
    /// A comb floor (TEST-182): the smooth floor plus a sinusoid of `COMB_PERIOD_CELLS` cells and `COMB_M` metres amplitude along the grid's x axis, added everywhere (ribs along y); a defect at every angle.
    Comb,
}

pub const PROFILES: [Profile; 2] = [Profile::V, Profile::Round];
pub const FLOORS: [Floor; 4] = [Floor::Smooth, Floor::Stair4, Floor::Stair8, Floor::Sawtooth];
/// The floors X8 is calibrated on (TEST-177): the smooth floor and the facet.
pub const FLOORS_X8: [Floor; 2] = [Floor::Smooth, Floor::Facet814];
/// The floors the concave X8 is calibrated on (TEST-181): the smooth floor, the facet and the smooth valley field registered to the lattice.
pub const FLOORS_X8_CONCAVE: [Floor; 3] = [Floor::Smooth, Floor::Facet814, Floor::LatticeValleys];
/// The floors the fine band's direction share is calibrated on (TEST-182): the smooth floor and the comb.
pub const FLOORS_COMB: [Floor; 2] = [Floor::Smooth, Floor::Comb];
/// The comb: its period (cells) and amplitude (m); the read crop's side (cells) and its distance from the valley's axis (cells).
pub const COMB_PERIOD_CELLS: f64 = 4.0;
pub const COMB_M: f64 = 6.0;
pub const COMB_CROP: usize = 64;
pub const COMB_OFFSET_CELLS: f64 = 70.0;
/// The floors the floor sharpness is calibrated on (TEST-182): the smooth floor and the one-cell trench.
pub const FLOORS_TRENCH: [Floor; 2] = [Floor::Smooth, Floor::Trench1];
/// The one-cell trench's notch below the sharp V floor (m), and the rise over one step that makes a cell a floor cell for the floor sharpness (m).
pub const NOTCH_M: f64 = 6.0;
pub const FLOOR_RISE_M: f64 = 3.0;
/// The valley field's spacing across the valleys (cells): three lattice cells, so that every floor line of the field has the same phase of the 8-cell lattice.
pub const FIELD_SPACING_CELLS: f64 = 24.0;
/// The lattice cell centre in cell indices (the centre of the 8 cells 0..7): where the field's floor lines lie at 0 degrees.
pub const CELL_CENTRE: f64 = 3.5;
/// The floors the lattice pull is calibrated on (TEST-177): the smooth floor and the two staircases.
pub const FLOORS_PULL: [Floor; 3] = [Floor::Smooth, Floor::Stair4, Floor::Stair8];

impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Profile::V => "v",
            Profile::Round => "round",
        }
    }
}

impl Floor {
    pub fn name(self) -> &'static str {
        match self {
            Floor::Smooth => "smooth",
            Floor::Stair4 => "stair4",
            Floor::Stair8 => "stair8",
            Floor::Sawtooth => "sawtooth",
            Floor::Facet814 => "facet814",
            Floor::LatticeValleys => "lattice-valleys",
            Floor::Trench1 => "trench1",
            Floor::Comb => "comb",
        }
    }

    /// Whether this floor is a defect at `angle_deg`: along a lattice direction (multiples of 45 degrees) a raster repeats with the lattice step along the axis, so its
    /// floor is straight (a different cross-section, not a lattice defect; numerics review H1: stair4 at 45 degrees is two adjacent diagonals).
    pub fn is_defect_at(self, angle_deg: f64) -> bool {
        let lattice = (angle_deg / 45.0).fract() == 0.0;
        match self {
            Floor::Smooth => false,
            Floor::Stair4 | Floor::Stair8 => !lattice,
            Floor::Sawtooth | Floor::Facet814 => true,
            // the field's floor lines are lattice lines only when the valleys run along an axis; at the other angles they cross every phase
            Floor::LatticeValleys => (angle_deg / 90.0).fract() == 0.0,
            Floor::Trench1 | Floor::Comb => true,
        }
    }
}

/// A background: the reference surface the valley is carved into (`N` x `N` heights, row-major, y down the rows).
#[derive(Clone, Debug)]
pub struct Background {
    pub name: String,
    pub z: Vec<f64>,
}

impl Background {
    /// `FLAT_M` everywhere.
    pub fn flat() -> Background {
        Background { name: "none".into(), z: vec![FLAT_M; N * N] }
    }

    /// The fBm background (`FBM_*`).
    pub fn fbm() -> Background {
        let z = (0..N * N)
            .map(|c| {
                let (x, y) = ((c % N) as f64, (c / N) as f64);
                let mut v = FLAT_M;
                let mut amp = FBM_AMP_M;
                for (k, &sp) in FBM_SPACINGS.iter().enumerate() {
                    v += amp * value_noise(x / sp as f64, y / sp as f64, k as u64);
                    amp *= 0.5;
                }
                v
            })
            .collect();
        Background { name: "fbm".into(), z }
    }

    /// A background from `N` x `N` little-endian f32 heights (the S0 fixture).
    pub fn from_f32_le(name: &str, bytes: &[u8]) -> Result<Background, String> {
        if bytes.len() != N * N * 4 {
            return Err(format!("background {name}: {} bytes, not {} ({N} x {N} f32)", bytes.len(), N * N * 4));
        }
        let z: Vec<f64> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b) as f64).collect();
        if let Some(c) = z.iter().position(|v| !v.is_finite()) {
            return Err(format!("background {name}: cell {c} is not finite"));
        }
        Ok(Background { name: name.into(), z })
    }
}

fn mix(mut h: u64) -> u64 {
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// The lattice value at `(ix, iy)` of octave `k`, in [-1, 1).
fn lattice(ix: i64, iy: i64, k: u64) -> f64 {
    let h = mix(FBM_SEED ^ (k << 56) ^ (ix as u32 as u64) ^ ((iy as u32 as u64) << 32));
    (h >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

fn value_noise(x: f64, y: f64, k: u64) -> f64 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i64, fy as i64);
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (fade(x - fx), fade(y - fy));
    let (a, b) = (lattice(ix, iy, k), lattice(ix + 1, iy, k));
    let (c, d) = (lattice(ix, iy + 1, k), lattice(ix + 1, iy + 1, k));
    let top = a + (b - a) * u;
    let bot = c + (d - c) * u;
    top + (bot - top) * v
}

/// One straight valley's geometry: the axis through `centre` along `(ux, uy)`, its normal `(nx, ny)`.
#[derive(Clone, Copy, Debug)]
struct Axis {
    cx: f64,
    cy: f64,
    ux: f64,
    uy: f64,
    nx: f64,
    ny: f64,
}

impl Axis {
    fn new(angle_deg: f64) -> Axis {
        let t = angle_deg * std::f64::consts::PI / 180.0;
        let (ux, uy) = (libm::cos(t), libm::sin(t));
        let (nx, ny) = (-uy, ux);
        let mid = (N as f64 - 1.0) / 2.0;
        Axis { cx: mid + OFFSET_CELLS * nx, cy: mid + OFFSET_CELLS * ny, ux, uy, nx, ny }
    }

    /// (along, across) of the point `(x, y)`, in cells.
    fn coords(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.cx, y - self.cy);
        (dx * self.ux + dy * self.uy, dx * self.nx + dy * self.ny)
    }

    /// The axis's raster cells: the cell under the axis at quarter-cell steps; for `four`, a diagonal step is split by the axis step whose cell lies nearer the axis
    /// (the first on a tie).
    fn raster(&self, four: bool) -> Vec<(i64, i64)> {
        let mut cells: Vec<(i64, i64)> = Vec::new();
        let span = 2 * N as i64 * 4;
        for q in -span..=span {
            let t = q as f64 * 0.25;
            let (x, y) = ((self.cx + t * self.ux + 0.5).floor() as i64, (self.cy + t * self.uy + 0.5).floor() as i64);
            let Some(&(lx, ly)) = cells.last() else {
                cells.push((x, y));
                continue;
            };
            if (x, y) == (lx, ly) {
                continue;
            }
            if four && x != lx && y != ly {
                let (a, b) = ((x, ly), (lx, y));
                let da = self.coords(a.0 as f64, a.1 as f64).1.abs();
                let db = self.coords(b.0 as f64, b.1 as f64).1.abs();
                cells.push(if da <= db { a } else { b });
            }
            cells.push((x, y));
        }
        let n = N as i64;
        cells.retain(|&(x, y)| x >= -1 && y >= -1 && x <= n && y <= n);
        cells
    }
}

/// One case: the reference (the background), the surface (the background with the valley carved in), the zone, the counted cells and the channel path.
#[derive(Clone, Debug)]
pub struct Case {
    pub angle_deg: f64,
    pub profile: Profile,
    pub floor: Floor,
    pub background: String,
    pub reference: Vec<f64>,
    pub surface: Vec<f64>,
    /// The cells within `ZONE_CELLS` of the axis.
    pub zone: Vec<bool>,
    /// The box's land cells (the reference above 0).
    pub inside: Vec<bool>,
    /// The channel path, upstream first, walked on the carve (surface minus reference): from the box's zone cell within 0.75 cells of the axis with the least
    /// along-axis coordinate, each step to the 8-neighbour in the box's zone with a larger along-axis coordinate and the steepest descent (drop over step length, possibly negative; ties by cell index), until it reaches the box's edge
    /// downstream of the centre or has no such neighbour.
    pub channel: Vec<usize>,
}

impl Case {
    /// Whether this case is a defect (its floor at its angle; see [`Floor::is_defect_at`]).
    pub fn is_defect(&self) -> bool {
        self.floor.is_defect_at(self.angle_deg)
    }
}

/// The grid all cases share.
pub fn grid() -> Grid {
    Grid::new(N, N, CELL_M)
}

/// The distance (cells) from each cell to the nearest raster cell; cells more than `ZONE_CELLS + 4` cells off the axis keep their distance to the true axis (their carve
/// is 0 either way: the grid's deepest valley, 117 m at its corner, reaches its wall top within 11 cells on the round profile).
fn raster_distance(axis: &Axis, raster: &[(i64, i64)]) -> Vec<f64> {
    let rs: Vec<(f64, f64, f64)> = raster.iter().map(|&(x, y)| (x as f64, y as f64, axis.coords(x as f64, y as f64).0)).collect();
    (0..N * N)
        .map(|c| {
            let (x, y) = ((c % N) as f64, (c / N) as f64);
            let (s, d) = axis.coords(x, y);
            if d.abs() > ZONE_CELLS + 4.0 {
                return d.abs();
            }
            let mut best = f64::INFINITY;
            for &(rx, ry, rsv) in &rs {
                if (rsv - s).abs() <= ZONE_CELLS + 6.0 {
                    let (ex, ey) = (rx - x, ry - y);
                    best = best.min(ex * ex + ey * ey);
                }
            }
            best.sqrt()
        })
        .collect()
}

/// The floor distances of one angle: per floor, the distance (cells) each cell's carve is read at.
struct AngleFloors {
    axis: Axis,
    smooth: Vec<f64>,
    stair4: Vec<f64>,
    stair8: Vec<f64>,
    /// The distance to the nearest valley of the field (cells).
    field: Vec<f64>,
}

impl AngleFloors {
    fn new(angle_deg: f64) -> AngleFloors {
        let axis = Axis::new(angle_deg);
        let smooth = (0..N * N).map(|c| axis.coords((c % N) as f64, (c / N) as f64).1.abs()).collect();
        let stair4 = raster_distance(&axis, &axis.raster(true));
        let stair8 = raster_distance(&axis, &axis.raster(false));
        // the field's floor lines: across-coordinates `d0 + k FIELD_SPACING_CELLS`, `d0` putting a line at the lattice cell centre (phase `CELL_CENTRE` of 8) when the valleys run along x
        let d0 = axis.nx * (CELL_CENTRE - axis.cx) + axis.ny * (CELL_CENTRE - axis.cy);
        let field = (0..N * N)
            .map(|c| {
                let r = (axis.coords((c % N) as f64, (c / N) as f64).1 - d0).rem_euclid(FIELD_SPACING_CELLS);
                r.min(FIELD_SPACING_CELLS - r)
            })
            .collect();
        AngleFloors { axis, smooth, stair4, stair8, field }
    }
}

/// The floor distance (cells) of each cell for `floor` at `angle_deg` (the sawtooth reads the smooth floor's).
pub fn floor_distance(angle_deg: f64, floor: Floor) -> Vec<f64> {
    let af = AngleFloors::new(angle_deg);
    match floor {
        Floor::Smooth | Floor::Sawtooth | Floor::Facet814 | Floor::Trench1 | Floor::Comb => af.smooth,
        Floor::Stair4 => af.stair4,
        Floor::Stair8 => af.stair8,
        Floor::LatticeValleys => af.field,
    }
}

/// The carve (m, at most 0) at a cell of along-axis coordinate `s` and floor distance `d` (cells).
pub fn carve(profile: Profile, s: f64, d: f64) -> f64 {
    let depth = DEPTH_M + GRADE * CELL_M * s;
    let dm = d * CELL_M;
    let reach = match profile {
        Profile::V => dm,
        Profile::Round => (dm * dm + CELL_M * CELL_M).sqrt() - CELL_M,
    };
    (WALL * reach).min(depth) - depth
}

/// The facet's profile along one axis: 0 at index 0 mod `SAW_PERIOD`, 1 at half the period, linear between (creases at both).
fn facet_tent(i: usize) -> f64 {
    let u = (i % SAW_PERIOD) as f64 / SAW_PERIOD as f64;
    1.0 - (2.0 * u - 1.0).abs()
}

fn build_case(af: &AngleFloors, angle_deg: f64, profile: Profile, floor: Floor, bg: &Background) -> Case {
    let axis = &af.axis;
    let dist = match floor {
        Floor::Smooth | Floor::Sawtooth | Floor::Facet814 | Floor::Trench1 | Floor::Comb => &af.smooth,
        Floor::Stair4 => &af.stair4,
        Floor::Stair8 => &af.stair8,
        Floor::LatticeValleys => &af.field,
    };
    let mut surface = Vec::with_capacity(N * N);
    let mut zone = Vec::with_capacity(N * N);
    let mut inside = Vec::with_capacity(N * N);
    let mut along = Vec::with_capacity(N * N);
    for (c, (&zb, &fd)) in bg.z.iter().zip(dist.iter()).enumerate() {
        let (x, y) = (c % N, c / N);
        let (s, d) = axis.coords(x as f64, y as f64);
        // the one-cell trench is the sharp V floor with a notch on the axis's raster cells, whatever the case's profile
        let mut v = zb + carve(if floor == Floor::Trench1 { Profile::V } else { profile }, s, fd);
        if floor == Floor::Trench1 && af.stair8[c] < 0.5 {
            v -= NOTCH_M;
        }
        if floor == Floor::Sawtooth && d.abs() <= SAW_HALF_WIDTH {
            v += SAW_M * (x % SAW_PERIOD) as f64 / SAW_PERIOD as f64;
        }
        if floor == Floor::Facet814 {
            v += FACET_M * facet_tent(x) * facet_tent(y);
        }
        if floor == Floor::Comb {
            v += COMB_M * libm::sin(2.0 * std::f64::consts::PI * x as f64 / COMB_PERIOD_CELLS);
        }
        surface.push(v);
        // the field is the surface under read: no zone is left out
        zone.push(floor != Floor::LatticeValleys && d.abs() <= ZONE_CELLS);
        let in_box = x >= BOX_MARGIN && y >= BOX_MARGIN && x < N - BOX_MARGIN && y < N - BOX_MARGIN;
        inside.push(in_box && zb > 0.0);
        along.push(s);
    }
    // numerics review M2: the walk reads the carve alone (a router on a well-formed valley), so the background's own slopes do not pull it out of the valley
    let cut: Vec<f64> = surface.iter().zip(&bg.z).map(|(s, r)| s - r).collect();
    let channel = channel_path(&cut, &zone, &inside, &along, axis);
    Case { angle_deg, profile, floor, background: bg.name.clone(), reference: bg.z.clone(), surface, zone, inside, channel }
}

fn channel_path(z: &[f64], zone: &[bool], inside: &[bool], along: &[f64], axis: &Axis) -> Vec<usize> {
    let ok = |c: usize| zone[c] && inside[c];
    let near = |c: usize| axis.coords((c % N) as f64, (c / N) as f64).1.abs() <= 0.75;
    let Some(start) = (0..N * N).filter(|&c| ok(c) && near(c)).min_by(|&a, &b| along[a].total_cmp(&along[b]).then(a.cmp(&b))) else {
        return Vec::new();
    };
    let mut path = vec![start];
    let mut c = start;
    let edge = |c: usize| {
        let (x, y) = (c % N, c / N);
        x == BOX_MARGIN || y == BOX_MARGIN || x == N - BOX_MARGIN - 1 || y == N - BOX_MARGIN - 1
    };
    loop {
        if along[c] > 0.0 && edge(c) {
            return path;
        }
        let (x, y) = ((c % N) as i64, (c / N) as i64);
        let mut best: Option<(f64, usize)> = None;
        for &(dx, dy) in &[(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let (qx, qy) = (x + dx, y + dy);
            if qx < 0 || qy < 0 || qx >= N as i64 || qy >= N as i64 {
                continue;
            }
            let q = (qy * N as i64 + qx) as usize;
            if !ok(q) || along[q] <= along[c] {
                continue;
            }
            let len = if dx != 0 && dy != 0 { std::f64::consts::SQRT_2 } else { 1.0 };
            let slope = (z[c] - z[q]) / len;
            if best.is_none_or(|(bs, bq)| slope > bs || (slope == bs && q < bq)) {
                best = Some((slope, q));
            }
        }
        match best {
            Some((_, q)) => {
                path.push(q);
                c = q;
            }
            None => return path,
        }
    }
}

/// Every case of TEST-155's floors, in the order backgrounds, profiles, floors, angles; `visit` sees each once (the cases are built one at a time).
pub fn for_each_case(backgrounds: &[Background], visit: impl FnMut(&Case)) {
    for_each_case_on(&FLOORS, backgrounds, visit)
}

/// The same on the given floors (TEST-177 adds the facet).
pub fn for_each_case_on(on_floors: &[Floor], backgrounds: &[Background], mut visit: impl FnMut(&Case)) {
    let floors: Vec<AngleFloors> = ANGLES_DEG.iter().map(|&a| AngleFloors::new(a)).collect();
    for bg in backgrounds {
        for &profile in &PROFILES {
            for &floor in on_floors {
                for (ai, &a) in ANGLES_DEG.iter().enumerate() {
                    visit(&build_case(&floors[ai], a, profile, floor, bg));
                }
            }
        }
    }
}

/// A geometric metric under calibration.
pub trait GeometricMetric {
    /// The metric's name (its report's file name).
    fn name(&self) -> &str;
    /// The band a defect-free valley reads inside (inclusive), or `None` for a metric that is only reported.
    fn band(&self) -> Option<(f64, f64)>;
    /// The metric's reading on one case.
    fn measure(&self, grid: &Grid, case: &Case) -> f64;
    /// The floors the metric is calibrated on (TEST-155's four unless the metric's own requirement says otherwise: TEST-177).
    fn floors(&self) -> &'static [Floor] {
        &FLOORS
    }
    /// Whether every case on this background is a defect for the metric (TEST-177: S0 carries the 814 m facets X8 exists to find).
    fn defect_background(&self, _background: &str) -> bool {
        false
    }
}

/// One case's reading.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub background: String,
    pub profile: Profile,
    pub floor: Floor,
    pub angle_deg: f64,
    pub value: f64,
    /// Whether the case is a defect for the metric: its floor at its angle ([`Floor::is_defect_at`]) or a background the metric declares a defect.
    pub defect: bool,
}

impl Reading {
    fn label(&self) -> String {
        format!("{} {} {} at {} deg: {}", self.background, self.profile.name(), self.floor.name(), self.angle_deg, self.value)
    }
}

/// A calibration's verdict.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Pass,
    /// No band: the readings are reported only.
    ReportOnly,
    /// A smooth case reads outside the band (the first such case).
    NotAngleInvariant(String),
    /// A defect case reads inside the band (the first such case).
    MissesItsDefect(String),
}

impl Verdict {
    pub fn passed(&self) -> bool {
        *self == Verdict::Pass
    }

    pub fn describe(&self) -> String {
        match self {
            Verdict::Pass => "PASS".into(),
            Verdict::ReportOnly => "REPORT ONLY (no band)".into(),
            Verdict::NotAngleInvariant(c) => format!("FAIL angle-invariant: a smooth valley reads outside the band ({c})"),
            Verdict::MissesItsDefect(c) => format!("FAIL detects its defect: a defect reads inside the band ({c})"),
        }
    }
}

/// One metric's calibration.
#[derive(Clone, Debug)]
pub struct Calibration {
    pub name: String,
    pub band: Option<(f64, f64)>,
    pub readings: Vec<Reading>,
    pub verdict: Verdict,
}

fn in_band(band: (f64, f64), v: f64) -> bool {
    band.0 <= v && v <= band.1
}

/// The verdict on a set of readings: smooth cases inside the band, then defect cases outside it. A NaN smooth reading is outside the band; a NaN defect reading is not a
/// detection.
pub fn judge(band: Option<(f64, f64)>, readings: &[Reading]) -> Verdict {
    let Some(b) = band else {
        return Verdict::ReportOnly;
    };
    if let Some(r) = readings.iter().find(|r| r.floor == Floor::Smooth && !r.defect && !in_band(b, r.value)) {
        return Verdict::NotAngleInvariant(r.label());
    }
    // numerics review L2: a NaN on a defect is not a detection
    if let Some(r) = readings.iter().find(|r| r.defect && (in_band(b, r.value) || r.value.is_nan())) {
        return Verdict::MissesItsDefect(r.label());
    }
    Verdict::Pass
}

/// Calibrates `metrics` over every case on `backgrounds`.
pub fn calibrate(metrics: &[&dyn GeometricMetric], backgrounds: &[Background]) -> Vec<Calibration> {
    let g = grid();
    let mut readings: Vec<Vec<Reading>> = vec![Vec::new(); metrics.len()];
    // every metric's floors, TEST-155's first: a case is built once and read by the metrics that declare its floor
    let mut union: Vec<Floor> = FLOORS.to_vec();
    for m in metrics {
        for f in m.floors() {
            if !union.contains(f) {
                union.push(*f);
            }
        }
    }
    for_each_case_on(&union, backgrounds, |case| {
        for (m, out) in metrics.iter().zip(readings.iter_mut()) {
            if !m.floors().contains(&case.floor) {
                continue;
            }
            out.push(Reading {
                background: case.background.clone(),
                profile: case.profile,
                floor: case.floor,
                angle_deg: case.angle_deg,
                value: m.measure(&g, case),
                defect: case.is_defect() || m.defect_background(&case.background),
            });
        }
    });
    metrics
        .iter()
        .zip(readings)
        .map(|(m, r)| Calibration { name: m.name().to_string(), band: m.band(), verdict: judge(m.band(), &r), readings: r })
        .collect()
}

impl Calibration {
    /// The table: one row per background, profile and floor, one column per angle; each value marked `in` or `out` of the band, a defect case's mark starred.
    pub fn table(&self) -> String {
        let mut s = String::new();
        let band = match self.band {
            Some((lo, hi)) => format!("{lo} to {hi}"),
            None => "none".into(),
        };
        let _ = writeln!(s, "metric {}  band {band}", self.name);
        let _ = writeln!(s, "verdict {}", self.verdict.describe());
        let _ = writeln!(s, "a starred mark is a defect case (it must read out); an unstarred one is smooth or a shifted smooth floor");
        let _ = write!(s, "{:<10} {:<6} {:<9}", "background", "prof", "floor");
        for a in ANGLES_DEG {
            let _ = write!(s, " {:>18}", format!("{a} deg"));
        }
        s.push('\n');
        let mut i = 0;
        while i < self.readings.len() {
            let r0 = &self.readings[i];
            let _ = write!(s, "{:<10} {:<6} {:<9}", r0.background, r0.profile.name(), r0.floor.name());
            for r in self.readings[i..].iter().take(ANGLES_DEG.len()) {
                let mark = match self.band {
                    Some(b) if in_band(b, r.value) => "in",
                    Some(_) => "out",
                    None => "",
                };
                let star = if r.defect { "*" } else { " " };
                let _ = write!(s, " {:>13.4} {mark:>3}{star}", r.value);
            }
            s.push('\n');
            i += ANGLES_DEG.len();
        }
        s
    }

    /// Writes the table to `dir/<name>.txt`.
    pub fn write(&self, dir: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let p = dir.join(format!("{}.txt", self.name));
        std::fs::write(&p, self.table())?;
        Ok(p)
    }
}

// --- The entries (BUILD-069's Detail holds each band). ---

/// The gate's corner links added: the counted 2 x 2 blocks that are corner links (`river_suite::corner_link`) in the surface and not in the reference (numerics review
/// M1: a difference of counts lets added and removed links cancel).
pub struct CornerLinksAdded;
/// The gate's hump cuts (`river_suite::hump_cuts`), reported only.
pub struct HumpCuts;
/// The relief spectrum's slope change (`river_suite::spectrum`: the surface's beta minus the reference's), reported only.
pub struct SpectrumSlopeChange;
/// SPIKE-143's in-zone Xdiag: the diagonal kink energy's phase excess over the zone's counted cells.
pub struct XdiagInZone;
/// The same with each diagonal's share weighted by its kink energy (spikes #184f; numerics review M3: the registered form lets a near-empty diagonal decide).
pub struct XdiagInZoneWeighted;
/// M4 along the channel, added to the reference's (m).
pub struct M4Added;
/// The channel path's sinuosity: its length over its chord.
pub struct D8Sinuosity;
/// The share of the channel path's length in runs of one repeated step longer than `STRAIGHT_RUN_M`.
pub struct StraightRunShare;

impl GeometricMetric for CornerLinksAdded {
    fn name(&self) -> &str {
        "corner-links-added"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((0.0, 0.0))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let mut added = 0usize;
        for y in 0..N - 1 {
            for x in 0..N - 1 {
                let q = [y * N + x, y * N + x + 1, (y + 1) * N + x, (y + 1) * N + x + 1];
                if q.iter().all(|&k| c.inside[k]) {
                    let link = |z: &[f64]| river_suite::corner_link(z[q[0]], z[q[1]], z[q[2]], z[q[3]]);
                    added += usize::from(link(&c.surface) && !link(&c.reference));
                }
            }
        }
        added as f64
    }
}

impl GeometricMetric for HumpCuts {
    fn name(&self) -> &str {
        "hump-cuts"
    }
    fn band(&self) -> Option<(f64, f64)> {
        None
    }
    fn measure(&self, g: &Grid, c: &Case) -> f64 {
        river_suite::hump_cuts(g, &c.reference, &c.surface, &c.inside) as f64
    }
}

impl GeometricMetric for SpectrumSlopeChange {
    fn name(&self) -> &str {
        "spectrum-slope-change"
    }
    fn band(&self) -> Option<(f64, f64)> {
        None
    }
    fn measure(&self, g: &Grid, c: &Case) -> f64 {
        river_suite::spectrum(g, &c.surface, &c.inside).beta - river_suite::spectrum(g, &c.reference, &c.inside).beta
    }
}

/// SPIKE-143's M1 X_diag over `mask` (the grid's border cells left out): d1 = (z(x+1, y+1) - 2 z + z(x-1, y-1)) / 2 against (x - y) mod 8, d2 = (z(x-1, y+1) - 2 z +
/// z(x+1, y-1)) / 2 against (x + y) mod 8; per diagonal the largest share of its squared energy held by two adjacent phases (cyclic); X_diag = the mean of the two over
/// 2 / 8, minus 1. The phases are local: a background's origin is a multiple of 8.
pub fn xdiag(z: &[f64], mask: &[bool]) -> f64 {
    let (l1, _, l2, _) = xdiag_parts(z, mask);
    (l1 + l2) / 2.0 / 0.25 - 1.0
}

/// The energy-weighted X_diag: `(e1 l1 + e2 l2) / (e1 + e2) / 0.25 - 1`, `e` each diagonal's squared energy, `l` its two-phase share.
pub fn xdiag_weighted(z: &[f64], mask: &[bool]) -> f64 {
    let (l1, e1, l2, e2) = xdiag_parts(z, mask);
    (e1 * l1 + e2 * l2) / (e1 + e2).max(1e-30) / 0.25 - 1.0
}

/// Per diagonal: its largest two-adjacent-phase share and its energy.
fn xdiag_parts(z: &[f64], mask: &[bool]) -> (f64, f64, f64, f64) {
    let (mut h1, mut h2) = ([0.0f64; 8], [0.0f64; 8]);
    for y in 1..N - 1 {
        for x in 1..N - 1 {
            let c = y * N + x;
            if !mask[c] {
                continue;
            }
            let d1 = (z[c + N + 1] - 2.0 * z[c] + z[c - N - 1]) / 2.0;
            let d2 = (z[c + N - 1] - 2.0 * z[c] + z[c - N + 1]) / 2.0;
            h1[(x + 8 * N - y) % 8] += d1 * d1;
            h2[(x + y) % 8] += d2 * d2;
        }
    }
    let ls = |h: &[f64; 8]| {
        let t = h.iter().sum::<f64>().max(1e-30);
        (0..8).map(|i| (h[i] + h[(i + 1) % 8]) / t).fold(0.0, f64::max)
    };
    (ls(&h1), h1.iter().sum(), ls(&h2), h2.iter().sum())
}

impl GeometricMetric for XdiagInZoneWeighted {
    fn name(&self) -> &str {
        "xdiag-in-zone-weighted"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((-1.0, 0.010))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let mask: Vec<bool> = (0..N * N).map(|k| c.zone[k] && c.inside[k]).collect();
        xdiag_weighted(&c.surface, &mask)
    }
}

impl GeometricMetric for XdiagInZone {
    fn name(&self) -> &str {
        "xdiag-in-zone"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((-1.0, 0.010))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let mask: Vec<bool> = (0..N * N).map(|k| c.zone[k] && c.inside[k]).collect();
        xdiag(&c.surface, &mask)
    }
}

fn bilinear(z: &[f64], x: f64, y: f64) -> f64 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = ((fx as usize).min(N - 2), (fy as usize).min(N - 2));
    let (u, v) = (x - ix as f64, y - iy as f64);
    let c = iy * N + ix;
    let top = z[c] + (z[c + 1] - z[c]) * u;
    let bot = z[c + N] + (z[c + N + 1] - z[c + N]) * u;
    top + (bot - top) * v
}

/// M4 along the channel: the counted cells within `M4_CELLS` of the channel path's segments (between consecutive cell centres), each taking the unit direction `t` of
/// its nearest segment (the first on a tie); k = z(p + t) - 2 z(p) + z(p - t), bilinear; the RMS of k. Returns (surface, reference) on the same cells and directions.
pub fn m4_along(c: &Case) -> (f64, f64) {
    let pts: Vec<(f64, f64)> = c.channel.iter().map(|&k| ((k % N) as f64, (k / N) as f64)).collect();
    if pts.len() < 2 {
        return (f64::NAN, f64::NAN);
    }
    let (mut ss, mut sr, mut n) = (0.0, 0.0, 0usize);
    for k in 0..N * N {
        if !c.inside[k] || !c.zone[k] {
            continue;
        }
        let (px, py) = ((k % N) as f64, (k / N) as f64);
        let mut best: Option<(f64, f64, f64)> = None;
        for w in pts.windows(2) {
            let ((ax, ay), (bx, by)) = (w[0], w[1]);
            let (vx, vy) = (bx - ax, by - ay);
            let l2 = vx * vx + vy * vy;
            let t = (((px - ax) * vx + (py - ay) * vy) / l2).clamp(0.0, 1.0);
            let (qx, qy) = (ax + t * vx - px, ay + t * vy - py);
            let d2 = qx * qx + qy * qy;
            if best.is_none_or(|(bd, _, _)| d2 < bd) {
                let l = l2.sqrt();
                best = Some((d2, vx / l, vy / l));
            }
        }
        let Some((d2, tx, ty)) = best else { continue };
        if d2 > M4_CELLS * M4_CELLS {
            continue;
        }
        let ks = bilinear(&c.surface, px + tx, py + ty) - 2.0 * c.surface[k] + bilinear(&c.surface, px - tx, py - ty);
        let kr = bilinear(&c.reference, px + tx, py + ty) - 2.0 * c.reference[k] + bilinear(&c.reference, px - tx, py - ty);
        ss += ks * ks;
        sr += kr * kr;
        n += 1;
    }
    if n == 0 {
        return (f64::NAN, f64::NAN);
    }
    ((ss / n as f64).sqrt(), (sr / n as f64).sqrt())
}

impl GeometricMetric for M4Added {
    fn name(&self) -> &str {
        "m4-along-added"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((-0.5, 0.5))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let (s, r) = m4_along(c);
        s - r
    }
}

/// The channel path's steps (dx, dy) in cells.
fn steps(c: &Case) -> Vec<(i64, i64)> {
    c.channel.windows(2).map(|w| ((w[1] % N) as i64 - (w[0] % N) as i64, (w[1] / N) as i64 - (w[0] / N) as i64)).collect()
}

fn step_len(s: (i64, i64)) -> f64 {
    if s.0 != 0 && s.1 != 0 {
        std::f64::consts::SQRT_2
    } else {
        1.0
    }
}

impl GeometricMetric for D8Sinuosity {
    fn name(&self) -> &str {
        "d8-sinuosity"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((1.0, 1.02))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let (Some(&a), Some(&b)) = (c.channel.first(), c.channel.last()) else {
            return f64::NAN;
        };
        let len: f64 = steps(c).into_iter().map(step_len).sum();
        let (dx, dy) = ((b % N) as f64 - (a % N) as f64, (b / N) as f64 - (a / N) as f64);
        (len / (dx * dx + dy * dy).sqrt()).max(1.0)
    }
}

impl GeometricMetric for StraightRunShare {
    fn name(&self) -> &str {
        "straight-run-share"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((0.0, 0.5))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let st = steps(c);
        let total: f64 = st.iter().copied().map(step_len).sum();
        if total == 0.0 {
            return f64::NAN;
        }
        let mut straight = 0.0;
        let mut i = 0;
        while i < st.len() {
            let mut j = i;
            while j < st.len() && st[j] == st[i] {
                j += 1;
            }
            let run = (j - i) as f64 * step_len(st[i]);
            if run * CELL_M > STRAIGHT_RUN_M {
                straight += run;
            }
            i = j;
        }
        straight / total
    }
}

/// SPIKE-143's lattice excess X_P of period `p` cells over `mask` on a `w` x `h` grid (a cell counts when it and both its neighbours along the axis are in the mask): the share of
/// the squared second differences `d_xx` held by the two adjacent phases `x mod p` that hold most (cyclic), and the same for `d_yy` against `y mod p`; X_P = the mean of the two
/// over `2 / p`, minus 1. The phase of the lattice does not enter (the two adjacent phases that hold most are searched at every offset): any `p`-periodic line structure scores
/// alike, where it sits on the grid does not matter. A lattice-free surface reads about 0; a surface whose kinks sit on lattice lines reads high. A flat surface (cells counted,
/// no energy) reads 0; no cell counted, or a non-finite height under the mask, reads NaN (outside every band: a gate window that measured nothing does not pass).
pub fn lattice_excess_at(z: &[f64], w: usize, h: usize, mask: &[bool], p: usize) -> f64 {
    lattice_excess_impl(z, w, h, mask, p, Sign::Both)
}

/// TEST-179's convex part of X_P: the same measure over the convex second differences only (`d < 0`: ridges, terrace edges, lips), apart from the banks of a one-cell valley floor.
/// A cell is such a bank when its neighbour along the axis is a strict local minimum along the axis (lower than both its own neighbours): a trench one cell wide has a
/// positive second difference at its floor and a negative one at each bank, which is the trench, not a ridge. A cell whose test would need a height outside the grid or the mask is not
/// excluded. A non-finite height poisons the reading (NaN) and zero energy reads 0, as in [`lattice_excess_at`].
pub fn lattice_excess_convex_at(z: &[f64], w: usize, h: usize, mask: &[bool], p: usize) -> f64 {
    lattice_excess_impl(z, w, h, mask, p, Sign::Convex)
}

/// TEST-181's concave part of X_P: the same measure over the concave second differences only (`d > 0`: valley floors, hollows), over the cells [`lattice_excess_at`] counts. It sees the
/// valley floors a stage cuts along its own grid; a one-cell trench's floor counts (it is the concave part). A non-finite height poisons the reading (NaN) and zero energy reads 0.
pub fn lattice_excess_concave_at(z: &[f64], w: usize, h: usize, mask: &[bool], p: usize) -> f64 {
    lattice_excess_impl(z, w, h, mask, p, Sign::Concave)
}

/// Which second differences a lattice excess counts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sign {
    Both,
    Convex,
    Concave,
}

fn lattice_excess_impl(z: &[f64], w: usize, h: usize, mask: &[bool], p: usize, sign: Sign) -> f64 {
    assert!(z.len() == w * h && mask.len() == w * h && p >= 2, "a grid of w x h cells and a period of at least 2");
    let (mut hx, mut hy) = (vec![0.0f64; p], vec![0.0f64; p]);
    let (mut counted_x, mut counted_y) = (0usize, 0usize);
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let c = y * w + x;
            if mask[c - 1] && mask[c] && mask[c + 1] {
                let d = z[c + 1] - 2.0 * z[c] + z[c - 1];
                counted_x += 1;
                if counts(sign, d, || trench_bank(z, mask, c, 1, x, w)) {
                    hx[x % p] += d * d;
                }
            }
            if mask[c - w] && mask[c] && mask[c + w] {
                let d = z[c + w] - 2.0 * z[c] + z[c - w];
                counted_y += 1;
                if counts(sign, d, || trench_bank(z, mask, c, w, y, h)) {
                    hy[y % p] += d * d;
                }
            }
        }
    }
    if counted_x == 0 && counted_y == 0 {
        return f64::NAN;
    }
    let share = |h: &[f64]| -> Option<f64> {
        let t: f64 = h.iter().sum();
        if t.is_nan() || t.is_infinite() {
            return Some(f64::NAN);
        }
        if t <= 0.0 {
            return None;
        }
        Some((0..p).map(|i| (h[i] + h[(i + 1) % p]) / t).fold(0.0, f64::max))
    };
    let per_p = 2.0 / p as f64;
    match (share(&hx), share(&hy)) {
        (Some(a), Some(b)) => (a + b) / 2.0 / per_p - 1.0,
        (Some(a), None) | (None, Some(a)) => a / per_p - 1.0,
        (None, None) => 0.0,
    }
}

/// Whether a second difference `d` counts for `sign`; a non-finite one always does (it poisons the reading). The bank test is asked only for a convex difference.
fn counts(sign: Sign, d: f64, bank: impl FnOnce() -> bool) -> bool {
    match sign {
        Sign::Both => true,
        Sign::Convex => !d.is_finite() || (d < 0.0 && !bank()),
        Sign::Concave => !d.is_finite() || d > 0.0,
    }
}

/// Whether the cell `c` (at index `i` of `len` along the axis whose step in `z` is `step`) is a bank of a one-cell valley floor: a neighbour along the axis is a strict local
/// minimum along the axis. A neighbour whose own neighbour lies outside the grid or outside the mask is not tested (a cell outside the measured set does not decide a bank).
fn trench_bank(z: &[f64], mask: &[bool], c: usize, step: usize, i: usize, len: usize) -> bool {
    let below = i >= 2 && mask[c - 2 * step] && z[c - step] < z[c] && z[c - step] < z[c - 2 * step];
    let above = i + 2 < len && mask[c + 2 * step] && z[c + step] < z[c] && z[c + step] < z[c + 2 * step];
    below || above
}

/// [`lattice_excess_concave_at`] on the harness's `N` x `N` grid.
pub fn lattice_excess_concave(z: &[f64], mask: &[bool], p: usize) -> f64 {
    lattice_excess_concave_at(z, N, N, mask, p)
}

/// [`lattice_excess_convex_at`] on the harness's `N` x `N` grid.
pub fn lattice_excess_convex(z: &[f64], mask: &[bool], p: usize) -> f64 {
    lattice_excess_convex_at(z, N, N, mask, p)
}

/// [`lattice_excess_at`] on the harness's `N` x `N` grid.
pub fn lattice_excess(z: &[f64], mask: &[bool], p: usize) -> f64 {
    lattice_excess_at(z, N, N, mask, p)
}

/// TEST-177's X8: SPIKE-143's lattice excess at the 814 m lattice (8 cells), over the box's land cells outside the valley's zone (a straight valley along an axis puts all
/// its kink energy on one phase of the other axis and would read as a lattice line: the zone is left out, the surface the valley sits in is judged).
pub struct X8;

impl GeometricMetric for X8 {
    fn name(&self) -> &str {
        "x8"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((-1.0, 0.10))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let mask: Vec<bool> = (0..N * N).map(|k| c.inside[k] && !c.zone[k]).collect();
        lattice_excess(&c.surface, &mask, SAW_PERIOD)
    }
    fn floors(&self) -> &'static [Floor] {
        &FLOORS_X8
    }
    fn defect_background(&self, background: &str) -> bool {
        background == "s0"
    }
}

/// TEST-179's X8 convex: the lattice excess at the 814 m lattice of the convex second differences only ([`lattice_excess_convex_at`]), over the same cells as X8. It sees the
/// ridges and terrace edges of the pyramid look and not the valleys (the incision's lattice is the channel graph's, not the surface's).
pub struct X8Convex;

impl GeometricMetric for X8Convex {
    fn name(&self) -> &str {
        "x8-convex"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((-1.0, 0.30))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let mask: Vec<bool> = (0..N * N).map(|k| c.inside[k] && !c.zone[k]).collect();
        lattice_excess_convex(&c.surface, &mask, SAW_PERIOD)
    }
    fn floors(&self) -> &'static [Floor] {
        &FLOORS_X8
    }
    fn defect_background(&self, background: &str) -> bool {
        background == "s0"
    }
}

/// TEST-181's X8 concave: the lattice excess at the 814 m lattice of the concave second differences only ([`lattice_excess_concave_at`]), over the same cells as X8. It sees the
/// valley floors a stage cuts along its own grid (a smooth valley field registered to the lattice reads high) and the facet, and not the ridges. X8 reads that field above its bar, so the
/// valley-floor part is read apart from the terrace part (X8 convex).
pub struct X8Concave;

impl GeometricMetric for X8Concave {
    fn name(&self) -> &str {
        "x8-concave"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((-1.0, 0.19))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let mask: Vec<bool> = (0..N * N).map(|k| c.inside[k] && !c.zone[k]).collect();
        lattice_excess_concave(&c.surface, &mask, SAW_PERIOD)
    }
    fn floors(&self) -> &'static [Floor] {
        &FLOORS_X8_CONCAVE
    }
    fn defect_background(&self, background: &str) -> bool {
        background == "s0"
    }
}

/// TEST-182's floor sharpness: the median over the floor cells of `mask` of `S = 2 g1 - g2`, where for the grid direction of the largest `g1` (the four directions; the step is one cell, or
/// the diagonal's two-component step) `g1` is the mean of the heights one step either side minus the cell's, and `g2` the same two steps either side. A floor cell is one whose `g1` exceeds
/// [`FLOOR_RISE_M`] (a floor line, not a slope). `S` is, for a V with linear walls of `a` metres a cell, the notch minus `a` times the kink's offset from the cell centre (0 for a kink on the cell and no
/// notch: whatever the slope); a rounded floor reads negative (about twice as much across a diagonal step as along an axis) and a groove narrower than the walls' kink positive (a one-cell trench). NaN when no floor cell is counted or a height is not finite; a cell whose two-step neighbours leave the grid is not read.
pub fn floor_sharpness_at(z: &[f64], w: usize, h: usize, mask: &[bool]) -> f64 {
    assert!(z.len() == w * h && mask.len() == w * h, "a grid of w x h cells");
    if z.iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    let dirs: [(i64, i64); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];
    let mut s: Vec<f64> = Vec::new();
    for y in 2..h.saturating_sub(2) {
        for x in 2..w.saturating_sub(2) {
            let c = y * w + x;
            if !mask[c] {
                continue;
            }
            let at = |dx: i64, dy: i64| z[((y as i64 + dy) as usize) * w + (x as i64 + dx) as usize];
            let mut best: Option<(f64, f64)> = None;
            for &(dx, dy) in &dirs {
                let g1 = (at(dx, dy) + at(-dx, -dy)) / 2.0 - z[c];
                let g2 = (at(2 * dx, 2 * dy) + at(-2 * dx, -2 * dy)) / 2.0 - z[c];
                if best.is_none_or(|(b, _)| g1 > b) {
                    best = Some((g1, 2.0 * g1 - g2));
                }
            }
            if let Some((g1, sharp)) = best {
                if g1 > FLOOR_RISE_M {
                    s.push(sharp);
                }
            }
        }
    }
    if s.is_empty() {
        return f64::NAN;
    }
    s.sort_by(f64::total_cmp);
    let m = s.len();
    if m % 2 == 1 {
        s[m / 2]
    } else {
        (s[m / 2 - 1] + s[m / 2]) / 2.0
    }
}

/// [`floor_sharpness_at`] on the harness's `N` x `N` grid.
pub fn floor_sharpness(z: &[f64], mask: &[bool]) -> f64 {
    floor_sharpness_at(z, N, N, mask)
}

/// TEST-182's floor sharpness over the valley's zone and the box's land: 0 across a V, negative across a rounded floor, positive across a one-cell trench.
pub struct FloorSharpness;

impl GeometricMetric for FloorSharpness {
    fn name(&self) -> &str {
        "floor-sharpness"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((-1000.0, 0.0))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let mask: Vec<bool> = (0..N * N).map(|k| c.inside[k] && c.zone[k]).collect();
        floor_sharpness(&c.surface, &mask)
    }
    fn floors(&self) -> &'static [Floor] {
        &FLOORS_TRENCH
    }
}

/// TEST-182's direction share of the fine band: the lattice directions' share ([`lattice_share`](crate::window_reads::lattice_share): the axes and the diagonals) of the 250 to 660 m band (2.5 to 6.5 cells) of a `COMB_CROP` square of the surface, cut where
/// the valley's zone is not: `COMB_OFFSET_CELLS` cells from the axis, across it (the axis's normal from the grid's centre), clipped to the grid. 0.222 for an isotropic field, 1 for a comb along an axis;
/// a field without band energy reads 0.
pub struct LatticeShare;

impl GeometricMetric for LatticeShare {
    fn name(&self) -> &str {
        "fine-band-lattice-share"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((0.0, 0.30))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let t = c.angle_deg * std::f64::consts::PI / 180.0;
        let (nx, ny) = (-libm::sin(t), libm::cos(t));
        let mid = (N as f64 - 1.0) / 2.0;
        let (cx, cy) = (mid + COMB_OFFSET_CELLS * nx, mid + COMB_OFFSET_CELLS * ny);
        let half = (COMB_CROP / 2) as f64;
        let x0 = ((cx - half).round().max(0.0) as usize).min(N - COMB_CROP);
        let y0 = ((cy - half).round().max(0.0) as usize).min(N - COMB_CROP);
        let crop: Vec<f64> = (0..COMB_CROP * COMB_CROP).map(|k| c.surface[(y0 + k / COMB_CROP) * N + x0 + k % COMB_CROP]).collect();
        crate::window_reads::lattice_share(&crop, COMB_CROP, 2.5, 6.5)
    }
    fn floors(&self) -> &'static [Floor] {
        &FLOORS_COMB
    }
}

/// The orientation (radians, in `(-pi, pi]`) of the channel path's chord from step `i` to step `i + k`, or `None` past the path's end.
fn chord_angle(c: &Case, i: usize, k: usize) -> Option<f64> {
    let (a, b) = (*c.channel.get(i)?, *c.channel.get(i + k)?);
    let (dx, dy) = ((b % N) as f64 - (a % N) as f64, (b / N) as f64 - (a / N) as f64);
    Some(libm::atan2(dy, dx))
}

/// The orientation measure of the lattice pull: `cos(8 phi)` of the principal axis `phi` of the curvature in the square window of `radius` cells round `(cx, cy)`: the tensor
/// `H H` of the second-difference matrix `H` (xx, xy, yy; unit cells), summed over the window (positive: the floor's and the wall tops' curvatures add instead of cancelling).
/// A valley's curvature acts across it, so `phi` is its normal and `cos(8 phi)` is the same for its axis: 1 along a multiple of 45 degrees, -1 halfway between. 0 for a flat window.
fn lattice_cos(z: &[f64], cx: usize, cy: usize, radius: usize) -> f64 {
    let (mut pxx, mut pyy, mut pxy) = (0.0, 0.0, 0.0);
    for y in cy - radius..=cy + radius {
        for x in cx - radius..=cx + radius {
            let c = y * N + x;
            let a = z[c + 1] - 2.0 * z[c] + z[c - 1];
            let d = z[c + N] - 2.0 * z[c] + z[c - N];
            let b = (z[c + N + 1] - z[c + N - 1] - z[c - N + 1] + z[c - N - 1]) / 4.0;
            pxx += a * a + b * b;
            pyy += d * d + b * b;
            pxy += b * (a + d);
        }
    }
    if pxx + pyy <= 0.0 {
        return 0.0;
    }
    // a round window (a bowl, a pit, isotropic noise) has no axis: atan2(0, 0) = 0 would read it as lattice-aligned, so it reads 0
    let (diff, trace) = (pxx - pyy, pxx + pyy);
    if diff * diff + 4.0 * pxy * pxy <= 1e-18 * trace * trace {
        return 0.0;
    }
    let phi = 0.5 * libm::atan2(2.0 * pxy, diff);
    libm::cos(8.0 * phi)
}

/// TEST-177's lattice pull: over the cells of the channel path with the large window inside the grid, the mean of `lattice_cos` at `PULL_SMALL` cells minus `lattice_cos` at
/// `PULL_LARGE` cells, both on the surface. It is 0 where the valley's direction at 3 cells is as lattice-bound as at 17 (a smooth valley at any angle) and positive where the
/// small window leans towards the lattice directions more than the large one (a floor locked to the D8 directions, SPIKE-108: a staircase floor at 22.5 degrees runs along 0 and
/// 45 degrees in the small window and along 22.5 in the large one). NaN without a cell. The path alone cannot tell a smooth valley from a staircase one (the steepest-descent
/// path of a smooth valley is the staircase's cells), so the reading is the surface's.
pub struct LatticePull;

impl GeometricMetric for LatticePull {
    fn name(&self) -> &str {
        "lattice-pull"
    }
    fn band(&self) -> Option<(f64, f64)> {
        Some((-0.15, 0.15))
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let (mut sum, mut n) = (0.0, 0usize);
        for &k in &c.channel {
            let (x, y) = (k % N, k / N);
            if x < PULL_LARGE + 1 || y < PULL_LARGE + 1 || x + PULL_LARGE + 1 >= N || y + PULL_LARGE + 1 >= N {
                continue;
            }
            sum += lattice_cos(&c.surface, x, y, PULL_SMALL) - lattice_cos(&c.surface, x, y, PULL_LARGE);
            n += 1;
        }
        if n == 0 {
            f64::NAN
        } else {
            sum / n as f64
        }
    }
    fn floors(&self) -> &'static [Floor] {
        &FLOORS_PULL
    }
}

/// SPIKE-108's absolute share, reported only (TEST-177): the share of the channel path's chords of `CHORD_SHORT` steps within 2.5 degrees of 0, 45, 90 or 135 degrees (uniform
/// 0.0889, GLO-30 0.139). A valley along a lattice direction reads 1 and one between two reads 0, so it has no angle-invariant band.
pub struct ChordLatticeShare;

impl GeometricMetric for ChordLatticeShare {
    fn name(&self) -> &str {
        "chord-lattice-share"
    }
    fn band(&self) -> Option<(f64, f64)> {
        None
    }
    fn measure(&self, _g: &Grid, c: &Case) -> f64 {
        let (mut near, mut n) = (0usize, 0usize);
        for i in 0..c.channel.len() {
            let Some(t) = chord_angle(c, i, CHORD_SHORT) else { continue };
            let deg = t * 180.0 / std::f64::consts::PI;
            let off = (deg.rem_euclid(45.0)).min(45.0 - deg.rem_euclid(45.0));
            near += usize::from(off <= 2.5);
            n += 1;
        }
        if n == 0 {
            f64::NAN
        } else {
            near as f64 / n as f64
        }
    }
    fn floors(&self) -> &'static [Floor] {
        &FLOORS_PULL
    }
}

/// The entries registered under BUILD-069: each must pass its calibration (X8, TEST-177; X8 convex, TEST-179; X8 concave, TEST-181).
pub fn registered() -> Vec<Box<dyn GeometricMetric>> {
    vec![Box::new(X8), Box::new(X8Convex), Box::new(X8Concave)]
}

/// The TEST-177 entries that failed their calibration or have no band: calibrated and reported, never a gate or a look column (BUILD-069). The lattice pull reads 0 on smooth
/// valleys and 0.27 to 0.67 on staircase ones over a flat or fBm background, but S0's own relief puts its smooth readings at -0.13 to 0.13 and three round-profile staircase cases (stair8 at 22.5 degrees, stair4 and stair8 at 67.5) inside
/// them, so no band passes TEST-155 on S0; the absolute share cannot be angle-invariant.
pub fn unregistered() -> Vec<Box<dyn GeometricMetric>> {
    vec![Box::new(LatticePull), Box::new(ChordLatticeShare), Box::new(FloorSharpness), Box::new(LatticeShare)]
}

/// The entries that predate BUILD-069: calibrated and reported, their verdicts printed, not asserted (CON-31: a failing one goes to the owner).
pub fn reported() -> Vec<Box<dyn GeometricMetric>> {
    vec![
        Box::new(CornerLinksAdded),
        Box::new(HumpCuts),
        Box::new(SpectrumSlopeChange),
        Box::new(XdiagInZone),
        Box::new(XdiagInZoneWeighted),
        Box::new(M4Added),
        Box::new(D8Sinuosity),
        Box::new(StraightRunShare),
    ]
}
