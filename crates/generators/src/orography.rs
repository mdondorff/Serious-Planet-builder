//! The orographic climate: a wind field and a linear orographic precipitation model run for two seasons (GEN-117; ADR 0104 points 1 and 2; SPIKE-102 F2 and F3).
//!
//! CPU-canonical: `libm` for every transcendental, integer hashing for every random number, a **fixed number of order-independent iterations** (f64 forcing, f32 lattices), the same bits for any thread count (CON-14).
//! The field is built in memory from a [`BaseElevation`] (the class source's base elevation `e0`, before the hill band and before the class relief driver `k`, so the class weights, which read the
//! aridity, never feed back into the rain), read bilinearly by direction, never stored, and keyed by [`OROGRAPHY_VERSION`], which a consumer folds into its keys. All numbers are start values.
//!
//! The model keeps Smith and Barstad's (2004) physics (upslope forced condensation, a condensation lag and a fall-out lag of about 1,000 s, so rain falls on the windward slope shifted a little downwind and
//! leaves a shadow behind a range) but integrates it as a Jacobi advection of two stores, the water vapour column `q` and the cloud water `c` (mm), on a lattice over the cube faces: every iteration reads
//! the previous iteration's lattice only, so no cell order exists to disagree where winds converge, rotate or reverse (the ITCZ, a monsoon). A reversing wind is two seasons, each with its own steady wind.
//! Every cell has its departure point (the cell's direction moved back along its wind, read by direction, so a step crosses face edges), its forcing and its sources computed once per season.

use crate::global::{fbm, rain_bands_mm, temperature_c};
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::par::{self, Par};
use planet_core::{Face, Vec3};

/// Bump whenever the field's output changes for a seed (the formulas, the constants or the base elevation it reads); a consumer folds it into its keys.
pub const OROGRAPHY_VERSION: u32 = 1;
/// Cells per face edge of the production lattice (about 20 km a cell; a belt is 125 to 560 km wide, a narrow coastal range under 3 cells).
pub const OROGRAPHY_CELLS: usize = 512;
/// Cells per face edge of the land-fraction lattice that drives the monsoon term.
pub const LAND_CELLS: usize = 64;
/// The scales of the land's heat, from the finest: `k` averages the land within [`HEAT_RADIUS_M`]` * 2^k` ([`MonsoonLand::Heat`]).
pub const HEAT_SCALES: usize = 6;
/// The radius of the finest scale in metres: five cells of [`OROGRAPHY_CELLS`], as every scale has five cells of its own land samples.
pub const HEAT_RADIUS_M: f64 = 1.0e5;
/// How far the monsoon reaches inland in metres: the length over which friction ends the wind towards the heated land.
pub const HEAT_REACH_M: f64 = 6.0e5;
/// The height in metres that heats the air as much again as low land does, and the most heat a height gives, in units of low land's.
pub const HEAT_HEIGHT_M: f64 = 6000.0;
pub const HEAT_MAX: f64 = 2.5;

/// What the monsoon term blows towards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonsoonLand {
    /// Differences of the land share on the nodes of [`LAND_CELLS`], read bilinearly. The gradient has a kink at every line of the lattice, and the convergence of the wind, a derivative of it, a jump: rain in
    /// blocks with straight edges.
    Lattice,
    /// The heat of the land, high land's more, averaged at [`HEAT_SCALES`] scales, with the gradient of the averages' own weight. One scale alone lets the wind end at one distance from the coast, and the rain
    /// falls there in a ribbon; the scales together are the wind towards a heated area with friction, whose rain falls off from the coast.
    Heat,
}

/// The land field of a product, and with it the foot of the mountain belts ([`crate::classes::BELT_FOOT`]). [`MonsoonLand::Heat`] lands switched off (ADR 0118 point 2); a change of this constant raises
/// [`OROGRAPHY_VERSION`], `CLASS_SOURCE_VERSION` and `GLOBAL_VERSION` (the elevation and the rain of a class-source world's samples).
pub const MONSOON_LAND: MonsoonLand = MonsoonLand::Lattice;

/// The cells a face edge of the lattice a product or a bake builds: the production [`OROGRAPHY_CELLS`], or in a build with debug assertions (tests) the value of `PLANET_OROGRAPHY_CELLS` (`.cargo/config.toml`: a
/// coarse lattice, so that a test that builds a class-source world stays fast); a release build ignores the variable, so a product bake and a preview are always the production lattice.
pub fn default_cells() -> usize {
    if cfg!(debug_assertions) {
        if let Some(n) = std::env::var("PLANET_OROGRAPHY_CELLS").ok().and_then(|v| v.parse::<usize>().ok()).filter(|n| *n >= 4) {
            return n;
        }
    }
    OROGRAPHY_CELLS
}

/// A planet's base elevation as the climate reads it. The class source implements it with `e0`; a test field implements it with a synthetic ridge.
pub trait BaseElevation: Sync {
    /// The base elevation in metres at the unit direction `d` (0 at the coast, negative at sea): never a function of the class weights.
    fn e0(&self, d: Vec3) -> f64;
    /// The land depth at `d`: positive over land, not positive over the sea (the sign alone is used, and it is cheap to evaluate).
    fn land_depth(&self, d: Vec3) -> f64;
}

/// One season of the model: which way the thermal equator has shifted (`sign` 1: northern summer, -1: northern winter, 0: the annual mean wind), the part of the year it stands for, and how much of the land-sea
/// heating term it carries (the annual-mean comparison has none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Season {
    pub sign: f64,
    pub weight: f64,
    pub monsoon: f64,
}

/// The two seasons of the product: northern summer and winter, half a year each.
pub const SEASONS: [Season; 2] = [Season { sign: 1.0, weight: 0.5, monsoon: 1.0 }, Season { sign: -1.0, weight: 0.5, monsoon: 1.0 }];
/// The preview's comparison: the annual mean wind alone, no shift, no monsoon.
pub const ANNUAL_WIND: [Season; 1] = [Season { sign: 0.0, weight: 1.0, monsoon: 0.0 }];

/// Latitude shift of the wind and rain bands with the season in degrees (the summer hemisphere's bands lie poleward).
pub const SEASON_SHIFT_DEG: f64 = 12.0;
/// Latitude shift of the zonal rain bands with the season in degrees: smaller than the wind's, so that the subtropical dry belts stay dry through the year (the equatorial belt and the storm tracks move
/// with the sun more than the highs do).
pub const RAIN_SHIFT_DEG: f64 = 5.0;
/// The turn of the wind direction by the noise in degrees at most.
pub const WIND_TURN_DEG: f64 = 25.0;
/// The strength of the land-sea heating term in m/s: the most of [`MonsoonLand::Lattice`], reached at the land-fraction gradient `MONSOON_GRADIENT` per radian, and of [`MonsoonLand::Heat`] the one at a
/// straight low coast (high land has more, up to `WIND_MAX_MS`).
pub const MONSOON_MS: f64 = 6.0;
const MONSOON_GRADIENT: f64 = 3.0;
/// The slope at a straight coast of the land share under the weight `(1 - (c / R)^2)^3`, times `R`: `(4 / pi) (32 / 35)`.
const COAST_SLOPE: f64 = 4.0 / core::f64::consts::PI * 32.0 / 35.0;
/// The latitude beyond which the wind fades to nothing at the pole, in degrees.
const POLAR_FADE_DEG: f64 = 80.0;
/// The fastest wind in m/s.
pub const WIND_MAX_MS: f64 = 15.0;
/// One iteration in seconds, the number of iterations (the travel of about 1,300 km at 10 m/s), and the last ones whose rain is averaged.
pub const STEP_S: f64 = 1300.0;
pub const ITERATIONS: usize = 96;
const AVERAGED: usize = 8;
/// The condensation lag and the fall-out lag of Smith and Barstad in seconds.
pub const TAU_CONDENSATION_S: f64 = 1000.0;
pub const TAU_FALLOUT_S: f64 = 1000.0;
/// The relaxation of the vapour towards saturation over the sea and towards its recycled share over land, in seconds.
const TAU_SEA_S: f64 = 4.0e4;
const TAU_LAND_S: f64 = 6.0e4;
/// The saturation column in mm at 15 degrees C and its growth per degree (Clausius-Clapeyron, about 7 % a degree), and the land's recycled share of it.
pub const COLUMN_REF_MM: f64 = 25.0;
const COLUMN_GROWTH: f64 = 0.07;
const LAND_RECYCLE: f64 = 0.55;
/// The upslope wind (m/s) below which the terrain's roughness lifts no air: the gentle gradients of a plain make no rain.
pub const UPSLOPE_THRESHOLD_MS: f64 = 0.02;
/// The depth of the layer the upslope wind lifts (m) and the share of the lifted vapour that condenses (the model's precipitation efficiency).
const LIFT_DEPTH_M: f64 = 2000.0;
pub const EFFICIENCY: f64 = 0.18;
const YEAR_S: f64 = 3.1557e7;
const EARTH_RADIUS_M: f64 = 6_371_000.0;
const LAYER_WIND: u64 = 0x4f52_0001;

/// The saturation water column in mm at temperature `t_c`.
pub fn column_saturation_mm(t_c: f64) -> f64 {
    COLUMN_REF_MM * libm::exp(COLUMN_GROWTH * (t_c.clamp(-40.0, 40.0) - 15.0))
}

fn gauss(x: f64, mean: f64, width: f64) -> f64 {
    let z = (x - mean) / width;
    libm::exp(-z * z)
}

/// The east and north unit vectors of the tangent plane at `d` (an arbitrary pair at the poles).
fn frame(d: Vec3) -> (Vec3, Vec3) {
    let e = Vec3::new(-d.y, d.x, 0.0);
    let east = if e.length() > 1e-9 { e.normalized() } else { Vec3::new(0.0, 1.0, 0.0) };
    (east, d.cross(east))
}

/// `d` moved by the angle `angle` along the unit tangent `t`.
fn step(d: Vec3, t: Vec3, angle: f64) -> Vec3 {
    (d * libm::cos(angle) + t * libm::sin(angle)).normalized()
}

/// A scalar lattice over the cube faces, `cells` cells a face edge, `(cells + 1)^2` nodes a face (the class lattice's geometry), read bilinearly by direction.
struct Grid {
    n: usize,
}

impl Grid {
    fn dir(&self, idx: usize) -> Vec3 {
        let per = (self.n + 1) * (self.n + 1);
        let (f, r) = (idx / per, idx % per);
        let (i, j) = (r % (self.n + 1), r / (self.n + 1));
        let (s, t) = (2.0 * i as f64 / self.n as f64 - 1.0, 2.0 * j as f64 / self.n as f64 - 1.0);
        face_to_direction(&TangentWarp, Face(f as u8), s, t)
    }

    /// The first node of the cell holding `d` and the fractions along its two axes.
    fn locate(&self, d: Vec3) -> (usize, f32, f32) {
        let (face, s, t) = direction_to_face(&TangentWarp, d);
        let n = self.n as f64;
        let (x, y) = (((s + 1.0) * 0.5 * n).clamp(0.0, n), ((t + 1.0) * 0.5 * n).clamp(0.0, n));
        let (i, j) = ((x as usize).min(self.n - 1), (y as usize).min(self.n - 1));
        let per = (self.n + 1) * (self.n + 1);
        (face.0 as usize * per + j * (self.n + 1) + i, (x - i as f64) as f32, (y - j as f64) as f32)
    }

    fn read(&self, data: &[f32], at: (usize, f32, f32)) -> f32 {
        let (k, fx, fy) = at;
        let w = self.n + 1;
        let (a, b) = (data[k] + (data[k + 1] - data[k]) * fx, data[k + w] + (data[k + w + 1] - data[k + w]) * fx);
        a + (b - a) * fy
    }

    fn at(&self, data: &[f32], d: Vec3) -> f64 {
        f64::from(self.read(data, self.locate(d)))
    }
}

/// The land around a direction, the source of the monsoon term.
enum LandField {
    /// The land fraction around each node of a coarse lattice (the share of land within about 1,000 km, from rings of 8 points at 500 and 1,000 km).
    Lattice { grid: Grid, land: Vec<f32> },
    /// The gradient of the land's heat at each node, in units of its length at a straight low coast, one lattice for each axis of the planet's frame.
    Heat { grid: Grid, gradient: [Vec<f32>; 3] },
}

/// A cell of the land samples: its direction, its solid angle and the heat of its land (0 at sea, 1 for low land).
#[derive(Clone, Copy)]
struct HeatCell {
    d: Vec3,
    area: f64,
    heat: f64,
}

/// Cells per edge of the blocks of samples and of nodes that [`scale_gradient`] pairs.
const BLOCK_CELLS: usize = 8;

/// The heat at the cell centres of `n` cells a face edge, row by row. A centre lies on one face only, so no land counts twice at a face's edge.
fn heat_cells(src: &dyn BaseElevation, n: usize, par: &dyn Par) -> Vec<HeatCell> {
    // `x` and `y` count quarter cells from the face's corner.
    let at = |face: usize, x: usize, y: usize| {
        let c = |k: usize| k as f64 / (2 * n) as f64 - 1.0;
        face_to_direction(&TangentWarp, Face(face as u8), c(x), c(y))
    };
    let rows = par::map(par, 6 * n, &|r| {
        let (face, y) = (r / n, 4 * (r % n) + 2);
        (0..n)
            .map(|i| {
                let x = 4 * i + 2;
                let d = at(face, x, y);
                let area = (at(face, x + 2, y) - at(face, x - 2, y)).cross(at(face, x, y + 2) - at(face, x, y - 2)).length();
                // The share of land from the middles of the cell's quarters: one yes or no a cell would draw the coast in steps of the lattice.
                let quarters = [(x - 1, y - 1), (x + 1, y - 1), (x - 1, y + 1), (x + 1, y + 1)];
                let land = quarters.iter().filter(|q| src.land_depth(at(face, q.0, q.1)) > 0.0).count();
                let heat = if land > 0 { land as f64 / 4.0 * (1.0 + src.e0(d).max(0.0) / HEAT_HEIGHT_M).min(HEAT_MAX) } else { 0.0 };
                HeatCell { d, area, heat }
            })
            .collect::<Vec<_>>()
    });
    rows.into_iter().flatten().collect()
}

/// The cells of `n` a face edge joined two by two along each axis: the mean heat, at the middle of the area.
fn halved(cells: &[HeatCell], n: usize) -> Vec<HeatCell> {
    let h = n / 2;
    (0..6 * h * h)
        .map(|c| {
            let (face, x, y) = (c / (h * h), c % h, c / h % h);
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| cells[(face * n + 2 * y + j) * n + 2 * x + i]);
            let area = four.iter().map(|q| q.area).sum::<f64>();
            let d = four.iter().fold(Vec3::ZERO, |s, q| s + q.d * q.area).normalized();
            HeatCell { d, area, heat: four.iter().map(|q| q.heat * q.area).sum::<f64>() / area }
        })
        .collect()
}

/// The middle of some directions and the farthest of them from it (a chord).
fn bound(d: impl Iterator<Item = Vec3> + Clone) -> (Vec3, f64) {
    let middle = d.clone().fold(Vec3::ZERO, |s, p| s + p).normalized();
    (middle, d.map(|p| (p - middle).length()).fold(0.0, f64::max))
}

/// The gradient per radian at the nodes of `grid` of the mean heat of `cells` (`n` a face edge) with the weight `(1 - (c / R)^2)^3` of a cell's chord `c`, differentiated by hand.
fn scale_gradient(cells: &[HeatCell], n: usize, radius_m: f64, grid: &Grid, par: &dyn Par) -> Vec<Vec3> {
    let r2 = (radius_m / EARTH_RADIUS_M) * (radius_m / EARTH_RADIUS_M);
    // The samples and the nodes in blocks, so that a node visits the near samples only.
    let split = |n: usize| {
        let per_edge = n.div_ceil(BLOCK_CELLS);
        let members = move |b: usize| {
            let (face, x0, y0) = (b / (per_edge * per_edge), b % per_edge * BLOCK_CELLS, b / per_edge % per_edge * BLOCK_CELLS);
            (y0..(y0 + BLOCK_CELLS).min(n)).flat_map(move |y| (x0..(x0 + BLOCK_CELLS).min(n)).map(move |x| (face * n + y) * n + x))
        };
        (6 * per_edge * per_edge, members)
    };
    let (sample_blocks, samples_of) = split(n);
    let samples: Vec<(Vec3, f64, Vec<HeatCell>)> = (0..sample_blocks)
        .map(|b| {
            let (middle, reach) = bound(samples_of(b).map(|k| cells[k].d));
            (middle, reach, samples_of(b).map(|k| cells[k]).collect())
        })
        .collect();
    let (node_blocks, nodes_of) = split(grid.n + 1);
    let gradients = par::map(par, node_blocks, &|b| {
        let (middle, reach) = bound(nodes_of(b).map(|k| grid.dir(k)));
        let near = |at: Vec3, slack: f64, s: &(Vec3, f64, Vec<HeatCell>)| (s.0 - at).length() <= radius_m / EARTH_RADIUS_M + s.1 + slack;
        let close: Vec<_> = samples.iter().filter(|s| near(middle, reach, s)).collect();
        nodes_of(b)
            .map(|k| {
                let d = grid.dir(k);
                let (mut weight, mut heat) = (0.0, 0.0);
                let (mut weight_slope, mut heat_slope) = (Vec3::ZERO, Vec3::ZERO);
                for cell in close.iter().filter(|s| near(d, 0.0, s)).flat_map(|s| &s.2) {
                    let to = cell.d - d;
                    let u = 1.0 - to.dot(to) / r2;
                    if u > 0.0 {
                        let slope = to * (6.0 * cell.area * u * u / r2);
                        weight += cell.area * u * u * u;
                        heat += cell.area * u * u * u * cell.heat;
                        weight_slope = weight_slope + slope;
                        heat_slope = heat_slope + slope * cell.heat;
                    }
                }
                let g = (heat_slope - weight_slope * (heat / weight)) * (1.0 / weight);
                g - d * g.dot(d)
            })
            .collect::<Vec<Vec3>>()
    });
    let mut out = vec![Vec3::ZERO; 6 * (grid.n + 1) * (grid.n + 1)];
    for (b, block) in gradients.into_iter().enumerate() {
        for (k, g) in nodes_of(b).zip(block) {
            out[k] = g;
        }
    }
    out
}

impl LandField {
    fn build(src: &dyn BaseElevation, kind: MonsoonLand, cells: usize, par: &dyn Par) -> LandField {
        match kind {
            MonsoonLand::Lattice => LandField::lattice(src, par),
            MonsoonLand::Heat => LandField::heat(src, cells, par),
        }
    }

    /// The heat field for a climate of `cells` a face edge. A scale whose land samples are finer than the climate's lattice is left out (a coarse lattice of the tests); the coarsest always counts.
    fn heat(src: &dyn BaseElevation, cells: usize, par: &dyn Par) -> LandField {
        let samples = |k: usize| OROGRAPHY_CELLS >> k;
        let first = (0..HEAT_SCALES).find(|&k| samples(k) <= cells).unwrap_or(HEAT_SCALES - 1);
        let grid = Grid { n: samples(first) };
        // The wind towards a heated area with friction is the gradient of the heat seen through the kernel K0(r / reach). That kernel is a sum of normal ones of every spread `s`, which weigh `s^2 exp(-s^2 /
        // (2 reach^2))` an octave; the weight `(1 - (c / R)^2)^3` has the spread `R / sqrt(10)`.
        let (mut total, mut coast) = (vec![Vec3::ZERO; 6 * (grid.n + 1) * (grid.n + 1)], 0.0);
        let mut land = heat_cells(src, grid.n, par);
        for k in first..HEAT_SCALES {
            if k > first {
                land = halved(&land, samples(k - 1));
            }
            let radius_m = HEAT_RADIUS_M * (1 << k) as f64;
            let spread2 = radius_m * radius_m / 10.0;
            let share = spread2 * libm::exp(-spread2 / (2.0 * HEAT_REACH_M * HEAT_REACH_M));
            // Twenty nodes a radius, no more than the finest scale has.
            let nodes = Grid { n: (4 * samples(k)).min(grid.n) };
            let g = scale_gradient(&land, samples(k), radius_m, &nodes, par);
            let axes = [|g: &Vec3| g.x, |g: &Vec3| g.y, |g: &Vec3| g.z]
                .map(|axis: fn(&Vec3) -> f64| g.iter().map(|g| axis(g) as f32).collect::<Vec<f32>>());
            for (node, sum) in total.iter_mut().enumerate() {
                let at = nodes.locate(grid.dir(node));
                let [x, y, z] = axes.each_ref().map(|a| f64::from(nodes.read(a, at)));
                *sum = *sum + Vec3::new(x, y, z) * share;
            }
            coast += share * COAST_SLOPE * EARTH_RADIUS_M / radius_m;
        }
        let axis = |f: fn(&Vec3) -> f64| total.iter().map(|g| (f(g) / coast) as f32).collect();
        LandField::Heat { gradient: [axis(|g| g.x), axis(|g| g.y), axis(|g| g.z)], grid }
    }

    fn lattice(src: &dyn BaseElevation, par: &dyn Par) -> LandField {
        let grid = Grid { n: LAND_CELLS };
        let rows = par::map(par, 6 * (grid.n + 1), &|r| {
            (0..=grid.n)
                .map(|i| {
                    let d = grid.dir(r * (grid.n + 1) + i);
                    let (east, north) = frame(d);
                    let mut sum = if src.land_depth(d) > 0.0 { 1.0 } else { 0.0 };
                    for ring in [500.0e3 / EARTH_RADIUS_M, 1000.0e3 / EARTH_RADIUS_M] {
                        for k in 0..8 {
                            let a = core::f64::consts::TAU * f64::from(k) / 8.0;
                            let t = east * libm::cos(a) + north * libm::sin(a);
                            sum += if src.land_depth(step(d, t, ring)) > 0.0 { 1.0 } else { 0.0 };
                        }
                    }
                    (sum / 17.0) as f32
                })
                .collect::<Vec<f32>>()
        });
        LandField::Lattice { grid, land: rows.into_iter().flatten().collect() }
    }

    /// The gradient of the land fraction at `d` per radian, or of the land's heat in units of a straight low coast's, as a tangent vector.
    fn gradient(&self, d: Vec3) -> Vec3 {
        match self {
            LandField::Lattice { grid, land } => {
                let (east, north) = frame(d);
                let h = 0.08;
                let comp = |t: Vec3| (grid.at(land, step(d, t, h)) - grid.at(land, step(d, t, -h))) / (2.0 * h);
                east * comp(east) + north * comp(north)
            }
            LandField::Heat { grid, gradient } => {
                let at = grid.locate(d);
                let [x, y, z] = gradient.each_ref().map(|g| f64::from(grid.read(g, at)));
                Vec3::new(x, y, z)
            }
        }
    }

    /// The strength of the monsoon term at a gradient `len`, 1 at a straight low coast: capped at 1 for the lattice, linear for the heat, as the cap would let the wind end at one distance from the coast.
    fn strength(&self, len: f64) -> f64 {
        match self {
            LandField::Lattice { .. } => (len / MONSOON_GRADIENT).min(1.0),
            LandField::Heat { .. } => len,
        }
    }

    /// The distance from the thermal equator in degrees for the zonal bands: with the heat field without the kink at 0, which draws a line of rain along the latitude (`hem`: [`wind_at`]'s smooth sign).
    fn band_latitude(&self, lat_eff: f64, hem: f64) -> f64 {
        match self {
            LandField::Lattice { .. } => libm::fabs(lat_eff),
            LandField::Heat { .. } => lat_eff * hem,
        }
    }
}

/// The wind at `d` in a season in m/s as a tangent vector: the zonal bands (trades, westerlies, polar easterlies, shifted with the season), a meridional part, a noise turn and the monsoon term.
fn wind_at(seed: u64, land: &LandField, season: &Season, d: Vec3) -> Vec3 {
    let lat = libm::asin(d.z.clamp(-1.0, 1.0)).to_degrees();
    let lat_eff = lat - SEASON_SHIFT_DEG * season.sign;
    // The meridional part changes sign at the thermal equator over a few degrees (a step would be an infinite convergence and a line of rain).
    let hem = libm::tanh(lat_eff / 4.0);
    let a = land.band_latitude(lat_eff, hem);
    let (g1, g2, g3) = (gauss(a, 15.0, 14.0), gauss(a, 45.0, 15.0), gauss(a, 78.0, 12.0));
    let zonal = -8.0 * g1 + 12.0 * g2 - 5.0 * g3;
    let meridional = hem * (-2.0 * g1 + 2.5 * g2 - 1.5 * g3);
    let turn = WIND_TURN_DEG.to_radians() * fbm(seed, LAYER_WIND, d, 2.0, 2);
    let (c, s) = (libm::cos(turn), libm::sin(turn));
    let (east, north) = frame(d);
    let mut w = east * (zonal * c - meridional * s) + north * (zonal * s + meridional * c);
    if season.monsoon > 0.0 {
        let g = land.gradient(d);
        let len = g.length();
        if len > 1e-9 {
            // The summer hemisphere changes at the equator over a few degrees (a step would be a line of convergence).
            let own_summer = season.sign * libm::tanh(lat / 4.0);
            let strength = MONSOON_MS * season.monsoon * land.strength(len) * libm::cos(lat.to_radians());
            w = w + g * (own_summer * strength / len);
        }
    }
    // Towards the poles the wind fades (the field has no direction at the pole itself).
    w = w * (libm::cos(lat.to_radians()) / libm::cos(POLAR_FADE_DEG.to_radians())).min(1.0);
    let speed = w.length();
    if speed > WIND_MAX_MS {
        w = w * (WIND_MAX_MS / speed);
    }
    w
}

/// The orographic climate of a planet: per lattice node the base elevation, the annual temperature and the rain of the two seasons.
pub struct Orography {
    seed: u64,
    grid: Grid,
    land: LandField,
    elevation: Vec<f32>,
    temperature: Vec<f32>,
    /// Rain in mm a year per season (the seasons' shares of the year included: their sum is the annual total).
    rain: Vec<Vec<f32>>,
    seasons: Vec<Season>,
}

impl Orography {
    /// The production climate of `src`: [`default_cells`] cells a face edge, the two [`SEASONS`], on `threads` threads (the bits do not depend on the count).
    pub fn new(seed: u64, src: &dyn BaseElevation, threads: usize) -> Orography {
        Self::build(seed, src, default_cells(), &SEASONS, threads)
    }

    /// A climate on a lattice of `cells` cells a face edge and the given `seasons` (the preview's annual-wind comparison and its finer lattice, the tests' coarse one).
    pub fn build(seed: u64, src: &dyn BaseElevation, cells: usize, seasons: &[Season], threads: usize) -> Orography {
        Self::build_iterations(seed, src, cells, seasons, ITERATIONS, threads)
    }

    /// [`Orography::build`] with the given land field of the monsoon term.
    pub fn build_land(
        seed: u64,
        src: &dyn BaseElevation,
        cells: usize,
        seasons: &[Season],
        land: MonsoonLand,
        threads: usize,
    ) -> Orography {
        Self::build_with(seed, src, cells, seasons, ITERATIONS, land, threads)
    }

    /// [`Orography::build`] with `iterations` Jacobi steps (the convergence test runs twice as many as the product).
    pub fn build_iterations(
        seed: u64,
        src: &dyn BaseElevation,
        cells: usize,
        seasons: &[Season],
        iterations: usize,
        threads: usize,
    ) -> Orography {
        Self::build_with(seed, src, cells, seasons, iterations, MONSOON_LAND, threads)
    }

    fn build_with(
        seed: u64,
        src: &dyn BaseElevation,
        cells: usize,
        seasons: &[Season],
        iterations: usize,
        land: MonsoonLand,
        threads: usize,
    ) -> Orography {
        assert!(iterations > AVERAGED, "more iterations than the averaged ones");
        assert!(
            cells >= 4 && seasons.iter().all(|s| s.weight > 0.0),
            "a lattice of at least 4 cells and seasons that hold part of the year"
        );
        let par: &dyn Par = &threads;
        let grid = Grid { n: cells };
        let land = LandField::build(src, land, cells, par);
        let w = cells + 1;
        let rows = par::map(par, 6 * w, &|r| {
            (0..w)
                .map(|i| {
                    let d = grid.dir(r * w + i);
                    let h = src.e0(d);
                    (h as f32, temperature_c(seed, d, h.max(0.0)) as f32, src.land_depth(d) > 0.0, temperature_c(seed, d, 0.0) as f32)
                })
                .collect::<Vec<_>>()
        });
        let flat: Vec<(f32, f32, bool, f32)> = rows.into_iter().flatten().collect();
        let elevation: Vec<f32> = flat.iter().map(|x| x.0).collect();
        let temperature: Vec<f32> = flat.iter().map(|x| x.1).collect();
        let is_land: Vec<bool> = flat.iter().map(|x| x.2).collect();
        // The air that carries the vapour is the air at sea level: the column it can hold is that of the sea-level temperature, not of the cold summit under it.
        let sea_level_temperature: Vec<f32> = flat.iter().map(|x| x.3).collect();
        let rain = seasons
            .iter()
            .map(|s| run_season(seed, &grid, &land, &elevation, &sea_level_temperature, &is_land, s, iterations, par))
            .collect();
        Orography { seed, grid, land, elevation, temperature, rain, seasons: seasons.to_vec() }
    }

    /// The seasons this climate was built for.
    pub fn seasons(&self) -> &[Season] {
        &self.seasons
    }

    /// The seed of the planet the climate was made for.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// The cells a face edge of the lattice.
    pub fn cells(&self) -> usize {
        self.grid.n
    }

    /// The annual precipitation at `d` in mm: the seasons' rain summed (bilinear on the lattice, so a pass-1 cell reads it per point).
    pub fn precipitation_mm(&self, d: Vec3) -> f64 {
        let at = self.grid.locate(d);
        self.rain.iter().map(|r| f64::from(self.grid.read(r, at))).sum()
    }

    /// The rain of season `k` at `d` in mm a year of that season's wind (its share of the year included).
    pub fn season_precipitation_mm(&self, k: usize, d: Vec3) -> f64 {
        self.grid.at(&self.rain[k], d)
    }

    /// The annual mean temperature at the base elevation in degrees C.
    pub fn temperature_c(&self, d: Vec3) -> f64 {
        self.grid.at(&self.temperature, d)
    }

    /// The base elevation the climate was made from in metres.
    pub fn base_elevation_m(&self, d: Vec3) -> f64 {
        self.grid.at(&self.elevation, d)
    }

    /// The aridity `P / PET` at `d` with `PET = 300 + 45 T` (SPIKE-81), PET at least 150 mm.
    pub fn aridity(&self, d: Vec3) -> f64 {
        aridity_index(self.precipitation_mm(d), self.temperature_c(d))
    }

    /// The seasonality at `d` in `[0, 1]`: the difference of the two seasons' rain over their sum (0 where there is no rain or one season).
    pub fn seasonality(&self, d: Vec3) -> f64 {
        if self.rain.len() < 2 {
            return 0.0;
        }
        let at = self.grid.locate(d);
        let (a, b) = (f64::from(self.grid.read(&self.rain[0], at)), f64::from(self.grid.read(&self.rain[1], at)));
        if a + b > 1e-9 {
            libm::fabs(a - b) / (a + b)
        } else {
            0.0
        }
    }

    /// The wind at `d` in season `k` in m/s as a tangent vector.
    pub fn wind(&self, k: usize, d: Vec3) -> Vec3 {
        wind_at(self.seed, &self.land, &self.seasons[k], d)
    }

    /// The steadiness of the wind at `d` in `[0, 1]`: the length of the mean of the seasons' winds over the mean of their lengths.
    pub fn steadiness(&self, d: Vec3) -> f64 {
        let winds: Vec<Vec3> = (0..self.seasons.len()).map(|k| self.wind(k, d)).collect();
        let mean = winds.iter().fold(Vec3::ZERO, |a, w| a + *w) * (1.0 / winds.len() as f64);
        let speeds = winds.iter().map(|w| w.length()).sum::<f64>() / winds.len() as f64;
        if speeds > 1e-9 {
            (mean.length() / speeds).min(1.0)
        } else {
            0.0
        }
    }
}

/// The aridity `P / PET` for precipitation `p_mm` a year and temperature `t_c` (`PET = 300 + 45 T`, at least 150 mm).
pub fn aridity_index(p_mm: f64, t_c: f64) -> f64 {
    p_mm / (300.0 + 45.0 * t_c).max(150.0)
}

/// The static part of a node in one season.
struct Static {
    /// The departure point's cell.
    dep: (usize, f32, f32),
    /// The fraction of the vapour that condenses in one step by the forcing, the saturation column, the frontal rain of one step in mm, and whether the node is sea.
    force: f32,
    sat: f32,
    frontal: f32,
    sea: bool,
}

// The lattices of one build, passed as they are: a struct of references would only rename them.
#[allow(clippy::too_many_arguments)]
fn run_season(
    seed: u64,
    grid: &Grid,
    land: &LandField,
    elevation: &[f32],
    temperature: &[f32],
    is_land: &[bool],
    season: &Season,
    iterations: usize,
    par: &dyn Par,
) -> Vec<f32> {
    let w = grid.n + 1;
    let cell = core::f64::consts::FRAC_PI_2 / grid.n as f64;
    let delta = 1.5 * cell;
    let h_of = |d: Vec3| grid.at(elevation, d).max(0.0);
    let rows = par::map(par, 6 * w, &|r| {
        (0..w)
            .map(|i| {
                let idx = r * w + i;
                let d = grid.dir(idx);
                let u = wind_at(seed, land, season, d);
                let speed = u.length();
                let dep = if speed > 1e-9 {
                    let t = u * (1.0 / speed);
                    step(d, t, -speed * STEP_S / EARTH_RADIUS_M)
                } else {
                    d
                };
                // The upslope wind: the derivative of the base elevation along the wind (sea level 0) times the speed.
                let w_oro = if speed > 1e-9 {
                    let t = u * (1.0 / speed);
                    let slope = (h_of(step(d, t, delta)) - h_of(step(d, t, -delta))) / (2.0 * delta * EARTH_RADIUS_M);
                    (speed * slope - UPSLOPE_THRESHOLD_MS).max(0.0)
                } else {
                    0.0
                };
                // The convergence of the wind (1/s): the surface divergence from the components along the tangent frame at `d`.
                let (east, north) = frame(d);
                let comp = |t: Vec3| {
                    let (p, m) = (step(d, t, delta), step(d, t, -delta));
                    (wind_at(seed, land, season, p).dot(t) - wind_at(seed, land, season, m).dot(t)) / (2.0 * delta * EARTH_RADIUS_M)
                };
                let converge = (-(comp(east) + comp(north))).max(0.0);
                let rate = EFFICIENCY * (w_oro / LIFT_DEPTH_M + converge);
                let force = (1.0 - libm::exp(-rate * STEP_S)).min(1.0 - libm::exp(-STEP_S / TAU_CONDENSATION_S));
                let lat = libm::asin(d.z.clamp(-1.0, 1.0)).to_degrees();
                let band = rain_bands_mm(lat - RAIN_SHIFT_DEG * season.sign);
                Static {
                    dep: grid.locate(dep),
                    force: force as f32,
                    sat: column_saturation_mm(f64::from(temperature[idx])) as f32,
                    frontal: (band * STEP_S / YEAR_S) as f32,
                    sea: !is_land[idx],
                }
            })
            .collect::<Vec<_>>()
    });
    let nodes: Vec<Static> = rows.into_iter().flatten().collect();
    let (ke, kl) = (1.0 - libm::exp(-STEP_S / TAU_SEA_S), 1.0 - libm::exp(-STEP_S / TAU_LAND_S));
    let ff = (1.0 - libm::exp(-STEP_S / TAU_FALLOUT_S)) as f32;
    let (ke, kl) = (ke as f32, kl as f32);
    let mut q: Vec<f32> = nodes.iter().map(|n| if n.sea { n.sat } else { LAND_RECYCLE as f32 * n.sat }).collect();
    let mut c = vec![0f32; nodes.len()];
    let mut rain = vec![0f64; nodes.len()];
    for it in 0..iterations {
        let rows = par::map(par, 6 * w, &|r| {
            (0..w)
                .map(|i| {
                    let n = &nodes[r * w + i];
                    let (mut qa, mut ca) = (grid.read(&q, n.dep), grid.read(&c, n.dep));
                    // The vapour relaxes towards saturation over the sea and towards its recycled share over land.
                    let (target, k) = if n.sea { (n.sat, ke) } else { (LAND_RECYCLE as f32 * n.sat, kl) };
                    qa += (target - qa) * k;
                    // Frontal rain of the bands, in proportion to the vapour present.
                    let rb = (n.frontal * (qa / n.sat.max(1e-3)).min(1.5)).min(0.9 * qa);
                    qa -= rb;
                    // Forced condensation moves vapour to cloud; the cloud falls out with its lag.
                    let dq = qa * n.force;
                    qa -= dq;
                    ca += dq;
                    let rc = ca * ff;
                    ca -= rc;
                    (qa, ca, f64::from(rb + rc))
                })
                .collect::<Vec<_>>()
        });
        let mut k = 0;
        for row in rows {
            for (qa, ca, rn) in row {
                q[k] = qa;
                c[k] = ca;
                if it >= iterations - AVERAGED {
                    rain[k] += rn;
                }
                k += 1;
            }
        }
    }
    // The steady rain of one step in mm over the last iterations, as mm a year of the season's wind times the season's share of the year.
    let scale = season.weight * YEAR_S / (STEP_S * AVERAGED as f64);
    rain.into_iter().map(|r| (r * scale) as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round continent of 2,500 km radius around `middle`.
    struct Round {
        middle: Vec3,
    }

    impl BaseElevation for Round {
        fn e0(&self, d: Vec3) -> f64 {
            if self.land_depth(d) > 0.0 {
                0.0
            } else {
                -3000.0
            }
        }

        fn land_depth(&self, d: Vec3) -> f64 {
            d.dot(self.middle) - libm::cos(2.5e6 / EARTH_RADIUS_M)
        }
    }

    /// The divergence of the monsoon term on circles `km` around `middle`, taken as `run_season` takes the wind's: per circle the mean and the largest departure from it.
    fn rings(field: &LandField, middle: Vec3, km: &[f64]) -> Vec<(f64, f64)> {
        let delta = 1.5 * core::f64::consts::FRAC_PI_2 / OROGRAPHY_CELLS as f64;
        let term = |d: Vec3| {
            let g = field.gradient(d);
            g * (field.strength(g.length()) / g.length().max(1e-12))
        };
        let divergence = |d: Vec3| {
            let (east, north) = frame(d);
            let along = |t: Vec3| (term(step(d, t, delta)).dot(t) - term(step(d, t, -delta)).dot(t)) / (2.0 * delta);
            along(east) + along(north)
        };
        let (east, north) = frame(middle);
        km.iter()
            .map(|km| {
                let ring: Vec<f64> = (0..180)
                    .map(|k| {
                        let a = core::f64::consts::TAU * f64::from(k) / 180.0;
                        divergence(step(middle, east * libm::cos(a) + north * libm::sin(a), km * 1000.0 / EARTH_RADIUS_M))
                    })
                    .collect();
                let mean = ring.iter().sum::<f64>() / ring.len() as f64;
                (mean, ring.iter().fold(0.0, |m, v| f64::max(m, libm::fabs(v - mean))))
            })
            .collect()
    }

    // spec: GEN-117
    #[test]
    fn a_round_continent_has_a_round_monsoon_and_no_trace_of_the_land_lattice() {
        // The middle of a face, a place off its axes, and a corner of the cube.
        // One on the production lattice; the others without its finest scale, as they cost most of the time.
        for (middle, cells) in
            [(Vec3::new(1.0, 0.0, 0.0), 256), (Vec3::new(0.8, 0.5, 0.33), OROGRAPHY_CELLS), (Vec3::new(1.0, 1.0, 1.0), 256)]
        {
            let middle = middle.normalized();
            let field = |kind| LandField::build(&Round { middle }, kind, cells, &2usize);
            // The departure as a share of the largest mean: 0 for a field that knows nothing of its lattice.
            let unround = |f: &LandField| {
                let r = rings(f, middle, &[1800.0, 2100.0, 2500.0, 2900.0, 3200.0]);
                r.iter().map(|x| x.1).fold(0.0, f64::max) / r.iter().map(|x| libm::fabs(x.0)).fold(0.0, f64::max)
            };
            let heat = field(MonsoonLand::Heat);
            let (smooth, lattice) = (unround(&heat), unround(&field(MonsoonLand::Lattice)));
            println!("round {middle:?}: heat {smooth:.3}, lattice {lattice:.3}");
            assert!(smooth < 0.2, "around {middle:?} the convergence is {:.0} % off its mean on a circle", 100.0 * smooth);
            assert!(lattice > 1.0, "the measure sees the lattice's blocks: {:.0} %", 100.0 * lattice);

            // The strength at the coast does not depend on whether the lattice holds the finest scale: its share is in the field and in the coast's normalisation, or in neither.
            let at_coast = |f: &LandField| f.strength(f.gradient(step(middle, frame(middle).0, 2.5e6 / EARTH_RADIUS_M)).length());
            let coarser = LandField::build(&Round { middle }, MonsoonLand::Heat, cells / 2, &2usize);
            let (here, there) = (at_coast(&heat), at_coast(&coarser));
            assert!(libm::fabs(here - there) < 0.015, "the strength at the coast: {here} on {cells} cells, {there} on half as many");

            // The coast lies at 2,500 km. From 150 km inland the convergence only falls: a rise farther inland is a ribbon of rain along the coast.
            let inland: Vec<f64> =
                rings(&heat, middle, &[2350.0, 2200.0, 2050.0, 1900.0, 1750.0, 1600.0, 1450.0, 1300.0]).iter().map(|x| -x.0).collect();
            assert!(inland.windows(2).all(|w| w[1] < w[0]) && inland[7] > 0.0, "the convergence every 150 km inland: {inland:.2?}");
        }
    }

    // spec: GEN-117
    #[test]
    fn the_monsoon_has_its_full_strength_at_a_straight_low_coast() {
        /// Land north of the equator's plane: a coast without a bend.
        struct Half;
        impl BaseElevation for Half {
            fn e0(&self, _: Vec3) -> f64 {
                0.0
            }
            fn land_depth(&self, d: Vec3) -> f64 {
                d.z
            }
        }
        // Two lattices that leave out one and two of the finest scales; the round continent runs the production one.
        for cells in [256, 128] {
            let field = LandField::build(&Half, MonsoonLand::Heat, cells, &2usize);
            for lon in [0.3f64, 1.1, 2.9, 4.4] {
                let g = field.gradient(Vec3::new(libm::cos(lon), libm::sin(lon), 0.0));
                assert!((g.z - 1.0).abs() < 0.05 && libm::fabs(g.x) + libm::fabs(g.y) < 0.02, "at {lon} rad on {cells} cells: {g:?}");
            }
        }
    }

    // spec: GEN-117
    #[test]
    fn the_gradient_is_the_derivative_of_the_weighted_mean_for_any_thread_count() {
        /// Land with a ragged coast and heights.
        struct Rough;
        impl BaseElevation for Rough {
            fn e0(&self, d: Vec3) -> f64 {
                6000.0 * libm::fabs(libm::sin(5.0 * d.x) * libm::cos(4.0 * d.y))
            }
            fn land_depth(&self, d: Vec3) -> f64 {
                libm::sin(3.0 * d.x + 1.0) + libm::sin(4.0 * d.y) * libm::cos(3.0 * d.z)
            }
        }
        let n = 16;
        let cells = heat_cells(&Rough, n, &1usize);
        let (radius_m, grid) = (HEAT_RADIUS_M * 32.0, Grid { n: 6 });
        let r2 = (radius_m / EARTH_RADIUS_M) * (radius_m / EARTH_RADIUS_M);
        // The mean over all cells, without the blocks.
        let mean = |d: Vec3| {
            let sum = cells.iter().fold((0.0, 0.0), |(w, h), c| {
                let u = (1.0 - (c.d - d).dot(c.d - d) / r2).max(0.0);
                (w + c.area * u * u * u, h + c.area * u * u * u * c.heat)
            });
            sum.1 / sum.0
        };
        let gradient = scale_gradient(&cells, n, radius_m, &grid, &1usize);
        for (k, g) in gradient.iter().enumerate() {
            let d = grid.dir(k);
            let (east, north) = frame(d);
            for t in [east, north] {
                let slope = (mean(step(d, t, 1e-5)) - mean(step(d, t, -1e-5))) / 2e-5;
                assert!(libm::fabs(slope - g.dot(t)) < 1e-5, "at {d:?}: {slope} by differences, {} by hand", g.dot(t));
            }
        }
        // Land of one heat everywhere draws no wind.
        let even: Vec<HeatCell> = cells.iter().map(|c| HeatCell { heat: 1.0, ..*c }).collect();
        assert!(scale_gradient(&even, n, radius_m, &grid, &1usize).iter().all(|g| g.length() < 1e-12), "even land has no gradient");
        // Every node of a field with several scales, not some points of the coarsest.
        let field = |threads: usize| match LandField::build(&Rough, MonsoonLand::Heat, 64, &threads) {
            LandField::Heat { gradient, .. } => gradient.map(|a| a.iter().map(|v| v.to_bits()).collect::<Vec<u32>>()),
            LandField::Lattice { .. } => unreachable!("the heat field was asked for"),
        };
        assert!(field(1) == field(7), "the bits do not depend on the threads");
        // High land draws more air than a low coast does, without a cap.
        let rough = LandField::build(&Rough, MonsoonLand::Heat, 64, &2usize);
        let strongest = (0..6 * 65 * 65).map(|k| rough.strength(rough.gradient(Grid { n: 64 }.dir(k)).length())).fold(0.0, f64::max);
        assert!(strongest > 1.1, "the strongest pull is {strongest} of a low coast's");
    }

    // spec: GEN-117
    #[test]
    fn high_land_is_hotter_and_the_wind_bands_have_no_kink_at_the_thermal_equator() {
        /// Land everywhere, of one height.
        struct Plateau(f64);
        impl BaseElevation for Plateau {
            fn e0(&self, _: Vec3) -> f64 {
                self.0
            }
            fn land_depth(&self, _: Vec3) -> f64 {
                1.0
            }
        }
        for (height, heat) in [(-50.0, 1.0), (0.0, 1.0), (3000.0, 1.5), (6000.0, 2.0), (12_000.0, 2.5)] {
            let cells = heat_cells(&Plateau(height), 8, &1usize);
            assert!(cells.iter().all(|c| libm::fabs(c.heat - heat) < 1e-12), "land at {height} m has the heat {heat}");
            let area: f64 = halved(&cells, 8).iter().map(|c| c.area).sum();
            assert!(libm::fabs(area / (4.0 * core::f64::consts::PI) - 1.0) < 0.02, "the cells cover the sphere once: {area}");
        }
        // The slope just north and just south of the thermal equator.
        let slope = |field: &LandField, at: f64| {
            let band = |x: f64| field.band_latitude(x, libm::tanh(x / 4.0));
            (band(at + 0.01) - band(at - 0.01)) / 0.02
        };
        let grid = || Grid { n: 1 };
        let heat = LandField::Heat { grid: grid(), gradient: [vec![], vec![], vec![]] };
        let lattice = LandField::Lattice { grid: grid(), land: vec![] };
        assert!(libm::fabs(slope(&heat, 0.05) - slope(&heat, -0.05)) < 0.1, "no kink");
        assert!(libm::fabs(slope(&lattice, 0.05) - slope(&lattice, -0.05)) > 1.9, "the measure sees the kink of |x|");
    }
}
