//! The eroded terrain field (GEN-017, ADR 0030 point 1): the global bake's elevation plus ridged creases that cut deeper
//! where the bake is steep (SPIKE-04 variant B), a pure function of the direction. It replaces the plain fBm detail of
//! [`crate::terrain`] under its own implementation id; both are one field per ADR 0022 option 1 (no same-stage reads).
//!
//! `height(dir) = E(dir) + a0 * carve * S(dir)` where `E` is the bake ([`read_direction`]), `a0` grows with the ground
//! elevation, `carve` with the bake's slope at `dir` (a rotation-free central-difference gradient over a few bake cells),
//! and `S` in [-0.75, 0.25] sums, over [`OCTAVES`] octaves, the ridged creases `0.25 - (1 - |noise|)^3` (a crease is where
//! the noise crosses zero).
//!
//! Bounds are interval arithmetic over a cap: the bake's range and Lipschitz constant from the lattice cells the cap and the
//! slope stencil can read ([`crate::terrain::scan_base`]), the slope interval from the gradient at the centre and its
//! variation over the cap, the per-octave noise bounds ([`layer_noise_bounds`]), and the product of the intervals.

use std::sync::{Arc, Mutex, OnceLock};

use planet_core::cube::TangentWarp;
use planet_core::hash::hash_u64s;
use planet_core::Vec3;
use planet_world_def::{records_hash64, BodyId, GenContext, MissingNode, ReadRecord};

use crate::global::{
    read_direction, read_elevation_c1, read_elevation_c1_cached, LatticeSource, StencilCache, GLOBAL_VERSION, MAX_ELEVATION_M,
    MIN_ELEVATION_M, READER_C1_VERSION,
};
use crate::height::{layer_noise_bounds_t, layer_noise_t, turned_noise, HeightField};
use crate::terrain::scan_base;

thread_local! {
    /// The C1 stencils this thread loaded (see [`read_elevation_c1_cached`]).
    static STENCILS: std::cell::RefCell<StencilCache> = std::cell::RefCell::new(StencilCache::new());
    /// The unpinned detail at the layer cell centres this thread read, for one field (its id): the pin's memo (GEN-187).
    static PIN_MEMO: std::cell::RefCell<PinMemo> = std::cell::RefCell::new((0, std::collections::HashMap::new()));
    /// The last block of halo weights this thread read, with its key (halo, field content, face, block): the four cells of a point lie in one block almost always, so a thread meshing a tile
    /// takes the memo's lock once for thousands of heights (GEN-205). The value is the memo's, so it changes no bit.
    static HALO_LAST: std::cell::RefCell<Option<(HaloKey, crate::water_halo::BlockWeights)>> = const { std::cell::RefCell::new(None) };
    /// E1 Stop A: the unpinned crease detail at the layer cell centres (the crease share's pin, GEN-187 on the crease), for one field (its id).
    static CREASE_MEMO: std::cell::RefCell<PinMemo> = std::cell::RefCell::new((0, std::collections::HashMap::new()));
    /// E1 Stop A: the last bake stencil the B-spline driver read loaded (field id, face, i0, j0, the 16 nodes).
    static BS_LAST: std::cell::RefCell<Option<(u64, u8, i64, i64, [[f64; 4]; 4])>> = const { std::cell::RefCell::new(None) };
    /// SPIKE-166: the relief drivers at the layer's cell centres (gradient, height over the sea, recipe weights), for one field (its id).
    static DRIVER_MEMO: std::cell::RefCell<(u64, std::collections::HashMap<(u8, u32, u32), NodeRecord>)> = std::cell::RefCell::new((0, std::collections::HashMap::new()));
    /// SPIKE-166: the last quad of driver nodes this thread read (field id, face, node indices, the four records).
    static LAST_QUAD: std::cell::RefCell<Option<(u64, u8, i64, i64, [NodeRecord; 4])>> = const { std::cell::RefCell::new(None) };
    /// SPIKE-166 round 2: the last 3 x 3 driver nodes this thread read (field id, face, centre node, records).
    static LAST_NINE: std::cell::RefCell<Option<(u64, u8, i64, i64, [(f64, [f64; crate::local_relief::MAX_RECIPES]); 9])>> = const { std::cell::RefCell::new(None) };
    /// SPIKE-166 round 2: the driver nodes' height over the sea and recipe products, for one field (its id).
    static NODE2_MEMO: std::cell::RefCell<(u64, std::collections::HashMap<(u8, u32, u32), (f64, [f64; crate::local_relief::MAX_RECIPES])>)> = std::cell::RefCell::new((0, std::collections::HashMap::new()));
    /// SPIKE-166: the pre-relief height at the layer's cell centres, for one field (its id).
    static PRE_MEMO: std::cell::RefCell<(u64, std::collections::HashMap<(u8, u32, u32), f64>)> = std::cell::RefCell::new((0, std::collections::HashMap::new()));
    /// SPIKE-166: the fall line at the stamps' hex vertices, for one field (its id).
    static FALL_MEMO: std::cell::RefCell<(u64, std::collections::HashMap<(u8, i64, i64, u64), [f64; 2]>)> = std::cell::RefCell::new((0, std::collections::HashMap::new()));
}

/// SPIKE-166: a driver node's record: the height over the sea and the recipe weights at each slope cosine of [`RELIEF_SLOPE_COS`].
type NodeRecord = (f64, crate::local_relief::Factors);

/// SPIKE-166: the slope cosines a driver node tabulates the recipe weights at (descending; a point interpolates between them).
pub const RELIEF_SLOPE_COS: [f64; 9] = [1.0, 0.95, 0.9, 0.85, 0.8, 0.75, 0.7, 0.6, 0.45];

/// SPIKE-166 round 2: forgets this thread's pinned centres (their relief depends on the band limit, which a tile builder changes by level).
pub(crate) fn clear_pin_memo() {
    PIN_MEMO.with(|m| {
        let mut m = m.borrow_mut();
        m.0 = 0;
        m.1.clear();
    });
}

/// SPIKE-166: the relief fades in over this height above the sea level of the base (the creases stay below it).
pub const RELIEF_COAST_M: f64 = 10.0;

/// SPIKE-166: what the probe reads at a point.
#[derive(Clone, Copy, Debug)]
pub struct ReliefProbe {
    /// The base elevation, the pinned detail (the relief on land), the drawn height and the height without the water guard.
    pub e: f64,
    pub detail: f64,
    pub h: f64,
    pub h_unguarded: f64,
    /// The guard's band weight and the level it keeps, where a lake's bowl is within a cell.
    pub band: f64,
    pub level: f64,
    /// E1 step 0 (the shore fade, `shore = 1`): the ground without the relief, the relief before the fade, the fade, the band (m), the nominal and
    /// bound amplitudes, the nearest bowl's lake level (NaN without one within 2 cells) with its reach weight and whether the point's own cell is a
    /// bowl cell, the height before the safety net, and whether the net bound at the sea and at the lake.
    pub h_pre: f64,
    pub relief: f64,
    pub fade: f64,
    pub band_m: f64,
    pub a_nom: f64,
    pub a_bnd: f64,
    pub lake_level: f64,
    pub lake_wr: f64,
    pub in_bowl: bool,
    pub h_nonet: f64,
    pub bind_sea: bool,
    pub bind_lake: bool,
    /// E1 step 0b: the proven bounds, the distance to the nearest bowl cell (cells), the stored surface `B + L` and the land split's relief share.
    pub a_neg: f64,
    pub a_pos: f64,
    pub lake_d: f64,
    pub h0: f64,
    pub split: f64,
    /// E1 Stop A: the split's share from the other read of `B + L` (plain where the run reads halo-blended, and the reverse), the crease share's
    /// detail as drawn, and whether the safety net left the drawn ground under the sea or the lake level (post-net cut).
    pub split_alt: f64,
    pub crease: f64,
    pub cut_sea: bool,
    pub cut_lake: bool,
}

/// E1 step 0: the shore fade's result at a point.
#[derive(Clone, Copy, Debug)]
pub struct ShoreEval {
    pub e: f64,
    pub crease: f64,
    pub h_pre: f64,
    pub relief: f64,
    pub fade: f64,
    pub band_m: f64,
    pub a_nom: f64,
    pub a_bnd: f64,
    pub lake_level: f64,
    pub lake_wr: f64,
    pub in_bowl: bool,
    pub h_nonet: f64,
    pub h: f64,
    pub bind_sea: bool,
    pub bind_lake: bool,
    pub a_neg: f64,
    pub a_pos: f64,
    pub lake_d: f64,
    pub h0: f64,
    pub split: f64,
    pub split_alt: f64,
    pub cut_sea: bool,
    pub cut_lake: bool,
}

/// What names a block of halo weights: the halo, the field's content, the face and the block's indices.
type HaloKey = (u64, u64, u8, i32, i32);

/// A cell is wet for the water halo (GEN-205) where the lowest of the base plus the faded plain change at its centre and its four corners stands at or under the sea plus this many times the field's own
/// estimate of how far its pinned fine detail lies below the ground there: the fine octaves' share ([`pinned_detail_down_share`]) of the field's amplitude at the highest base the cell and its neighbours'
/// centres can have (one more rise over the cell), at the slope factor of the base's rise over the cell or of the bake's stencil at the centre of the block that holds the cell (so the answer is the cell's,
/// whichever block asks), lifted by the landform at the centre as the fine octaves are, times the relief factor `k` where the relief channels scale the detail (GEN-099). The factor above 1 is the slack for the coarse
/// octaves' residual under the pin and for a slope break the stencils do not see. It is an estimate, not a bound: the bound over a cap (the field's bounds, GEN-017) takes the cap's highest base and steepest slope
/// and reaches sea + 60 m on a coast (the bench's coast window was not smoothed at all), the dead zone that was the old rule's fault.
const HALO_WET_AMPLITUDES: f64 = 1.5;

/// The second wet test (GEN-205) calls a cell wet where the plain surface at one of its five points stands at or under the sea plus this share of the cell's margin: the room for the detail between the
/// points, where a pixel can dip under the sea while the five points do not.
const HALO_EXACT_SLACK: f64 = 0.25;
/// The face coordinate the halo reads a cell at, at most: a point beyond a face's edge by more than half a face (face coordinate 1.5; only on faces under 24 cells an edge, a test's) is read at the clamp, not on the far side of the cube mapping's pole.
const HALO_FACE_REACH: f64 = 1.5;
/// The tag of the key of a field that reads the layer plain: with no smoothing the halo (and its lakes) does not matter, so every plain field of one content has one key whatever it was given.
const PLAIN_READ_KEY: u64 = 0x706c_6169_6e72_6561;

/// The most the pinned fine detail (GEN-187) lies below the ground, as a share of the full crease amplitude at the elevation: the fine octaves (from [`CREASE_SPLIT`]) sum to at most 0.25 and at least
/// -0.75 of their weight over the norm, and the pin subtracts an interpolant of the detail at the four centres, which is at most the same maximum (the coarse octaves vary slowly over a cell and nearly cancel: their residual is the factor's slack, [`HALO_WET_AMPLITUDES`]).
fn pinned_detail_down_share() -> f64 {
    let (mut fine, mut norm, mut amp) = (0.0, 0.0, 1.0);
    for o in 0..OCTAVES {
        if o >= CREASE_SPLIT {
            fine += amp;
        }
        norm += amp;
        amp *= PERSISTENCE;
    }
    fine / norm
}

/// The field's id and the detail at the cells `(face, i, j)` of its centres.
type PinMemo = (u64, std::collections::HashMap<(u8, u32, u32), f64>);

/// The most centres a thread keeps in the pin's memo before it starts over (about 6 MB).
const PIN_MEMO_CAP: usize = 1 << 18;
static NEXT_FIELD_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Bump whenever any output of this module changes (ADR 0006); it also covers [`GLOBAL_VERSION`] through the bake key.
/// 3: the creases' turned lattices by default (GEN-140, owner 2026-11-19; the height key carries no lattice word of its own, numerics review).
pub const EROSION_VERSION: u32 = 3;
/// Names this implementation in cache keys (CON-07).
pub const EROSION_IMPLEMENTATION_ID: &str = "cpu-erosion-v1";
/// Bump whenever any output of the C1 variant changes (it also covers [`READER_C1_VERSION`] through its key).
/// 2: the creases' turned lattices by default (GEN-140, owner 2026-11-19).
pub const EROSION_C1_VERSION: u32 = 2;
/// Names the C1 variant in cache keys (GEN-107): the same field with the bake read by `read_elevation_c1` instead of the bilinear blend.
pub const EROSION_C1_IMPLEMENTATION_ID: &str = "cpu-erosion-v2";

/// Names this implementation with the relief channels on (CON-07): another field, another key.
pub const EROSION_RELIEF_IMPLEMENTATION_ID: &str = "cpu-erosion-v1+relief";

/// Names the C1 variant with the relief channels on (CON-07): another field, another key.
pub const EROSION_C1_RELIEF_IMPLEMENTATION_ID: &str = "cpu-erosion-v2+relief";

/// Names the relief field with the crease band on (CON-07): the creases above the layer's grid dropped (GEN-109), another field, another key.
pub const EROSION_BAND_IMPLEMENTATION_ID: &str = "cpu-erosion-v1+relief+band";
/// [`EROSION_BAND_IMPLEMENTATION_ID`] over the C1 base.
pub const EROSION_C1_BAND_IMPLEMENTATION_ID: &str = "cpu-erosion-v2+relief+band";
/// Bump whenever the crease band's weights or the way they apply change (it enters the inputs hash of a field with the band on).
pub const CREASE_BAND_VERSION: u32 = 1;
/// The version of the detail pinned to the layer's samples (GEN-187, ADR 0122 point 1): it enters the keys of every field that reads the layer.
pub const PINNED_DETAIL_VERSION: u32 = 1;

/// How far, in layer cells of angle, the cell centres a pinned point reads lie from it: the reach the bounds and a batch's footprint widen by (GEN-187). A centre of the point's own
/// face with a weight lies less than one cell away along each face axis, and the arc of a step along either axis of `TangentWarp` is at most one cell per cell, so it lies within 2
/// cells; within the edge blend (2 cells of an edge) the neighbouring face's centres lie within the blend plus that, so 4.
const PIN_REACH_CELLS: f64 = 4.0;

/// The implementation id of a field that reads the erosion layer (GEN-112) over the v1 base.
pub const EROSION_LAYER_IMPLEMENTATION_ID: &str = "cpu-erosion-v1+relief+band+layer";
/// The crease band without the relief channels (`k` 1, `m` unread) over the v1 base (GEN-109).
pub const EROSION_BAND_ONLY_IMPLEMENTATION_ID: &str = "cpu-erosion-v1+band";
/// [`EROSION_BAND_ONLY_IMPLEMENTATION_ID`] over the C1 base.
pub const EROSION_C1_BAND_ONLY_IMPLEMENTATION_ID: &str = "cpu-erosion-v2+band";
/// The erosion layer without the relief channels over the v1 base (GEN-112).
pub const EROSION_LAYER_ONLY_IMPLEMENTATION_ID: &str = "cpu-erosion-v1+band+layer";
/// [`EROSION_LAYER_ONLY_IMPLEMENTATION_ID`] over the C1 base.
pub const EROSION_C1_LAYER_ONLY_IMPLEMENTATION_ID: &str = "cpu-erosion-v2+band+layer";
/// [`EROSION_LAYER_IMPLEMENTATION_ID`] over the C1 base.
pub const EROSION_C1_LAYER_IMPLEMENTATION_ID: &str = "cpu-erosion-v2+relief+band+layer";

/// Domain tag of the crease lattice.
const LAYER_CREASE: u64 = 0x4552_0001;
const OCTAVES: u32 = 12;
/// Lowest octave frequency (lattice cells per unit radius): a crease spacing of about 25 km; the finest octave is 12 m.
const BASE_FREQUENCY: f64 = 256.0;
const PERSISTENCE: f64 = 0.55;
/// Amplitude in metres on the ocean floor and the extra amplitude at full land, before the slope factor.
const AMPLITUDE_OCEAN_M: f64 = 80.0;
const AMPLITUDE_LAND_M: f64 = 900.0;
/// Bake cells either side of a point over which the slope is measured.
const SLOPE_CELLS: f64 = 3.0;
/// How far from the cell of a direction the lattice reads of a height reach, in cells (GEN-020): the gradient stencil reaches [`SLOPE_CELLS`] cells (a bit
/// more on the chart, 2/sqrt(3) at most) and the bilinear read one more (the C1 read one below and two above: still within 8); a footprint taken from this hint is a superset of the exact one.
pub const GRADIENT_REACH_CELLS: u32 = 8;
/// The slope factor: this share of the amplitude on flat ground, the rest from slope 0.01 (rise over run) to 0.2.
const CARVE_FLOOR: f64 = 0.15;
const CARVE_FROM: f64 = 0.01;
const CARVE_TO: f64 = 0.2;
/// The octave the creases are split at (GEN-061): octaves below it (wavelengths over 1.6 km at 25 km spacing halving) keep the amplitude of the bake's
/// slope; the fine ones (under 1.6 km) lift it towards the full amplitude by the landform driver.
const CREASE_SPLIT: u32 = 4;
/// The crease sum lies in [-0.75, 0.25], so the detail lies in [-0.75, 0.25] times the largest amplitude.
const AMPLITUDE_MAX_M: f64 = AMPLITUDE_OCEAN_M + AMPLITUDE_LAND_M;
/// The lower bound of the crease sum.
const CREASE_LOW: f64 = -0.75;
const DETAIL_DOWN_M: f64 = 0.75 * AMPLITUDE_MAX_M;

/// Largest height the field takes in magnitude: the bake's elevation clamp plus the deepest incision.
pub const MAX_ABS_HEIGHT_M: f64 = (if MAX_ELEVATION_M > -MIN_ELEVATION_M { MAX_ELEVATION_M } else { -MIN_ELEVATION_M }) + DETAIL_DOWN_M;

use planet_core::smoothstep;

/// Crease amplitude at a ground elevation (nondecreasing) and a slope factor.
fn amplitude_m(elevation_m: f64, carve: f64) -> f64 {
    (AMPLITUDE_OCEAN_M + AMPLITUDE_LAND_M * smoothstep(-200.0, 300.0, elevation_m)) * carve
}

/// Share of the amplitude at a slope (rise over run; nondecreasing).
fn carve(slope: f64) -> f64 {
    CARVE_FLOOR + (1.0 - CARVE_FLOOR) * smoothstep(CARVE_FROM, CARVE_TO, slope)
}

/// The deepest cut (m, positive) the erosion makes into flat ground (slope below `CARVE_FROM`: the slope factor is `CARVE_FLOOR`) of
/// bake elevation `elevation_m`: `0.75 A(E)`, 0.75 being the lower bound of the crease sum.
pub fn flat_ground_incision_m(elevation_m: f64) -> f64 {
    -CREASE_LOW * amplitude_m(elevation_m, carve(0.0))
}

/// The highest bake elevation (m) at which flat ground can still lie below the level `level_m`: the fixed point of
/// `E = level + flat_ground_incision_m(E)`. Found by iterating from the level (the map is increasing and contracting, so the root is
/// unique and the result is the same bits everywhere, CON-14); `level_m = 0` gives about 64 m. The coastal band of the water field reads
/// it (ADR 0056).
pub fn flat_ground_band_elevation_m(level_m: f64) -> f64 {
    let mut e = level_m;
    for _ in 0..64 {
        e = level_m + flat_ground_incision_m(e);
    }
    e
}

/// One octave's term `0.25 - (1 - |n|)^3` for a noise value.
fn crease(n: f64) -> f64 {
    let t = (1.0 - n.abs()).max(0.0);
    0.25 - t * t * t
}

/// Range of [`crease`] over noise values in `[nlo, nhi]`.
fn crease_range(nlo: f64, nhi: f64) -> (f64, f64) {
    let (mut a, mut b) = if nlo >= 0.0 {
        (nlo, nhi)
    } else if nhi <= 0.0 {
        (-nhi, -nlo)
    } else {
        (0.0, (-nlo).max(nhi))
    };
    a = a.clamp(0.0, 1.0);
    b = b.clamp(0.0, 1.0);
    // The term grows with |n|.
    (crease(a), crease(b))
}

/// The normalised crease sum at a direction in two parts, the coarse octaves (below [`CREASE_SPLIT`]) and the fine ones: their sum lies in [-0.75, 0.25].
#[cfg(test)]
fn crease_parts(seed: u64, dir: Vec3) -> (f64, f64) {
    crease_parts_weighted(seed, dir, None)
}

/// [`crease_parts`] with an optional weight per octave (the crease band, GEN-109): an octave of weight 0 is not evaluated, one of weight `w` adds `w` times its term, and the
/// normaliser stays the sum of every octave's amplitude, so a kept octave keeps its own amplitude. With `None`, or all weights 1, the bits are those of the plain sum.
fn crease_parts_weighted(seed: u64, dir: Vec3, weights: Option<&[f64; OCTAVES as usize]>) -> (f64, f64) {
    let turned = turned_noise();
    let (mut coarse, mut fine, mut amp, mut norm, mut freq) = (0.0, 0.0, 1.0, 0.0, BASE_FREQUENCY);
    for o in 0..OCTAVES {
        let w = weights.map_or(1.0, |w| w[o as usize]);
        if w == 0.0 {
            norm += amp;
            amp *= PERSISTENCE;
            freq *= 2.0;
            continue;
        }
        let term = if w == 1.0 {
            amp * crease(layer_noise_t(turned, seed, LAYER_CREASE, o, dir * freq))
        } else {
            w * amp * crease(layer_noise_t(turned, seed, LAYER_CREASE, o, dir * freq))
        };
        if o < CREASE_SPLIT {
            coarse += term;
        } else {
            fine += term;
        }
        norm += amp;
        amp *= PERSISTENCE;
        freq *= 2.0;
    }
    (coarse / norm, fine / norm)
}

/// The slope factor of the fine creases (GEN-061): the factor of the bake's slope lifted towards 1 by the landform driver `l` in `[0, 1]`
/// (`l` 0 on a plain or at the coast: the factor of the slope alone; `l` 1 deep inland in a range zone: the full amplitude whatever the slope).
fn fine_carve(carve: f64, landform: f64) -> f64 {
    carve + (1.0 - carve) * landform
}

/// The detail in metres at a point of ground elevation `e`, bake slope factor `carve` and landform `landform`: the coarse creases at the amplitude of the
/// slope, the fine ones at the amplitude lifted by the landform.
fn detail_m(seed: u64, dir: Vec3, e: f64, carve: f64, landform: f64) -> f64 {
    detail_m_weighted(seed, dir, e, carve, landform, None)
}

/// [`detail_m`] over the crease octaves of the band's weights (GEN-109).
fn detail_m_weighted(seed: u64, dir: Vec3, e: f64, carve: f64, landform: f64, weights: Option<&[f64; OCTAVES as usize]>) -> f64 {
    let (coarse, fine) = crease_parts_weighted(seed, dir, weights);
    amplitude_m(e, carve) * coarse + amplitude_m(e, fine_carve(carve, landform)) * fine
}

/// The crease band (GEN-109, ADR 0098): where the erosion layer is read, the layer alone shapes erosion at its scales, so the crease octaves whose wavelength is at most `near_cells`
/// of the layer's cells keep their weight, those of `far_cells` or more are dropped, and in between the weight falls by a smoothstep in the logarithm of the wavelength. An octave's
/// wavelength is its lattice cell, `radius / (BASE_FREQUENCY 2^o)` (about 25 km for octave 0, 12 m for octave 11). Only the ground at or above `sea_level_m` takes the band: the sea
/// floor keeps today's creases (the layer is carved on land).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreaseBand {
    /// The layer's cell in metres (pass 2 of the bake: 101.8 m).
    pub layer_cell_m: f64,
    /// Octaves of at most this many layer cells keep their weight (2).
    pub near_cells: f64,
    /// Octaves of at least this many layer cells are dropped (4).
    pub far_cells: f64,
    /// The base elevation below which the creases stay as they are: the sea level of the definition.
    pub sea_level_m: f64,
    /// The height above the sea level over which the creases join: the detail is `(1 - s) plain + s banded` with `s` a smoothstep of the base elevation from the level to the level
    /// plus this (0: a hard step at the level, a cliff along every shoreline). Default 200 m.
    pub blend_m: f64,
}

impl CreaseBand {
    /// The band of the pass-2 cell of the bake: 101.8 m, 2 and 4 cells, over a sea at `sea_level_m`.
    pub fn of_the_bake(sea_level_m: f64) -> CreaseBand {
        CreaseBand { layer_cell_m: 101.8, near_cells: 2.0, far_cells: 4.0, sea_level_m, blend_m: 200.0 }
    }

    /// The share of the band's detail at a point of base elevation `e`: 0 below the sea level, 1 from the level plus the blend, a smoothstep between (1 at the level for a blend of 0).
    pub fn share(&self, e: f64) -> f64 {
        if e < self.sea_level_m {
            0.0
        } else if self.blend_m == 0.0 || e >= self.sea_level_m + self.blend_m {
            1.0
        } else {
            smoothstep(self.sea_level_m, self.sea_level_m + self.blend_m, e)
        }
    }

    /// The weight of an octave of lattice cell `wavelength_m`: 1 up to `near_cells` layer cells, 0 from `far_cells`, between `1 - smoothstep` of its place on the log scale.
    pub fn weight(&self, wavelength_m: f64) -> f64 {
        let (near, far) = (self.near_cells * self.layer_cell_m, self.far_cells * self.layer_cell_m);
        if wavelength_m <= near {
            return 1.0;
        }
        if wavelength_m >= far {
            return 0.0;
        }
        let t = libm::log2(wavelength_m / near) / libm::log2(far / near);
        1.0 - smoothstep(0.0, 1.0, t)
    }

    /// The weights of the field's octaves on a body of `radius_m`.
    fn octave_weights(&self, radius_m: f64) -> [f64; OCTAVES as usize] {
        let mut w = [0.0; OCTAVES as usize];
        for (o, slot) in w.iter_mut().enumerate() {
            *slot = self.weight(radius_m / (BASE_FREQUENCY * f64::from(1u32 << o)));
        }
        w
    }

    fn valid(&self) -> bool {
        self.layer_cell_m.is_finite()
            && self.layer_cell_m > 0.0
            && self.near_cells.is_finite()
            && self.near_cells > 0.0
            && self.far_cells.is_finite()
            && self.far_cells > self.near_cells
            && self.sea_level_m.is_finite()
            && self.blend_m.is_finite()
            && self.blend_m >= 0.0
    }
}

/// The eroded terrain field of one body over a baked global-coarse grid.
pub struct ErosionField<'a> {
    seed: u64,
    body: BodyId,
    radius_m: f64,
    inputs: u64,
    /// What the halo and the plain read add to the key (GEN-205): 0 for the sea alone or no lakes, a hash of the lakes' identity with lakes, [`PLAIN_READ_KEY`] for the plain read. Set by `with_water_halo` and
    /// `with_plain_read` alone, from their arguments, so the key does not depend on the order they are called in (see `key_inputs`).
    halo_key: u64,
    records: Vec<ReadRecord>,
    bake_key: [u8; 16],
    src: crate::global::ScaledLattice<'a>,
    /// The relief scale of the body (WDEF-017): the factor on the bake's elevation, which the bounds follow.
    relief: f64,
    /// The first read error of the bake, if any (see [`crate::terrain::TerrainField`]): a failed read gives NaN.
    error: Mutex<Option<String>>,
    /// The landform lattice of the seed (GEN-062), taken from the shared cache on first use.
    landform: OnceLock<Arc<crate::global::LandformLattice>>,
    /// Whether the base is read by the C1 interpolant ([`EROSION_C1_IMPLEMENTATION_ID`]).
    c1: bool,
    /// Names this field in the thread's stencil cache (one per built field).
    id: u64,
    /// The relief channels `k` and `m` (GEN-099): when present the height is `m + k (e - m) + k detail`, else today's `e + detail` (`k` 1, `m` not read).
    relief_channels: Option<Arc<crate::relief_lattice::ReliefLattice>>,
    /// The crease band and its octave weights (GEN-109), off unless [`ErosionField::with_crease_band`] is called.
    crease_band: Option<(CreaseBand, [f64; OCTAVES as usize])>,
    /// The erosion layer and the sea level its coast fade follows (GEN-112), off unless [`ErosionField::with_layer`] is called.
    layer: Option<(Arc<crate::erosion_layer::ErosionLayer>, f64)>,
    /// The water halo of the smoothed layer read (GEN-205): where the read is the plain one. Set with the layer (the sea alone) and replaced by [`ErosionField::with_water_halo`].
    halo: Option<Arc<crate::water_halo::WaterHalo>>,
    /// Whether the layer is read smoothed (GEN-205, the default) or as GEN-188's plain read alone ([`ErosionField::with_plain_read`]).
    smooth_read: bool,
    /// The baked channels the tile's driver block is filled from (GEN-119), off unless [`ErosionField::with_channels`] is called.
    channels: Option<Arc<dyn crate::channels::ChannelSource>>,
    /// SPIKE-166: the local relief chosen by the surface material, replacing the crease detail on land (pinned like it), off unless
    /// [`ErosionField::with_local_relief`] is called.
    local_relief: Option<Arc<crate::local_relief::LocalRelief>>,
}

impl ErosionField<'_> {
    /// Turns the relief channels on (GEN-099, the m9-bake switch, off by default): the field reads `k` and `m` once at each point and its keys change (the channels' content
    /// hash, their resolution and the channels' version enter the inputs hash, and the implementation id changes). The channels are of the bake as it is, so the body's relief scale must be 1:
    /// an error naming the scale otherwise.
    pub fn with_relief(mut self, channels: Arc<crate::relief_lattice::ReliefLattice>) -> Result<Self, String> {
        if self.crease_band.is_some() {
            return Err("turn the relief channels on before the crease band: the keys follow the order of the calls".into());
        }
        if self.relief != 1.0 {
            return Err(format!("the relief channels are of the bake at relief scale 1, the body's is {}", self.relief));
        }
        self.inputs = hash_u64s(
            0x7265_6c66,
            &[self.inputs, channels.id(), channels.cells() as u64, u64::from(crate::relief_channels::RELIEF_CHANNELS_VERSION)],
        );
        self.relief_channels = Some(channels);
        Ok(self)
    }

    /// SPIKE-166: turns the local relief on: on land (from the sea level plus [`RELIEF_COAST_M`] of the base) the crease detail is replaced by the
    /// relief of the surface material's recipe, pinned at the layer's centres as the detail is (GEN-187). Needs the layer; the relief's key enters the inputs.
    pub fn with_local_relief(mut self, lr: Arc<crate::local_relief::LocalRelief>) -> Self {
        self.inputs = hash_u64s(0x6c6f_6372, &[self.inputs, lr.key]);
        self.local_relief = Some(lr);
        self
    }

    /// Turns the crease band on (GEN-109, ADR 0098): the creases above the layer's grid are dropped where the base is at or above the band's sea level. The band is what the runtime
    /// layer read calls when it attaches the layer: without this call the field is today's field, whatever the relief switch says. It works with or without the relief channels
    /// (without them `k` is 1 and `m` is not read) and needs a valid band, an error naming the problem otherwise; its parameters and [`CREASE_BAND_VERSION`] enter the keys and the implementation id changes.
    pub fn with_crease_band(mut self, band: CreaseBand) -> Result<Self, String> {
        if !band.valid() {
            return Err(format!("the crease band needs a positive layer cell and 0 < near < far cells, got {band:?}"));
        }
        self.inputs = hash_u64s(
            0x6372_6273,
            &[
                self.inputs,
                band.layer_cell_m.to_bits(),
                band.near_cells.to_bits(),
                band.far_cells.to_bits(),
                band.sea_level_m.to_bits(),
                band.blend_m.to_bits(),
                u64::from(CREASE_BAND_VERSION),
            ],
        );
        let weights = band.octave_weights(self.radius_m);
        self.crease_band = Some((band, weights));
        Ok(self)
    }

    /// Turns the erosion layer on (GEN-112 to GEN-114, ADR 0088 point 5, m9-bake PR 6): the height is the relief base plus the layer's change (read C1, [`ErosionLayer::change_at`]) faded to 0 within
    /// [`crate::erosion_layer::COAST_FADE_M`] above `sea_level_m`, and the crease band of the bake ([`CreaseBand::of_the_bake`] over the same sea level) is switched on with it (ADR 0098).
    /// It works with or without the relief channels (without them the base is the lattice read at `k` 1) and needs the band off (the layer switches it on), an error naming the problem otherwise; the layer's identity, the sea level and the read's version enter
    /// the keys, and the implementation id changes. Without the call the field is today's, bit for bit.
    pub fn with_layer(self, layer: Arc<crate::erosion_layer::ErosionLayer>, sea_level_m: f64) -> Result<Self, String> {
        if self.crease_band.is_some() {
            return Err("the erosion layer switches the crease band on itself: call with_layer without with_crease_band".into());
        }
        if !sea_level_m.is_finite() {
            return Err(format!("the erosion layer needs a finite sea level, got {sea_level_m}"));
        }
        let mut f = self.with_crease_band(CreaseBand::of_the_bake(sea_level_m))?;
        f.inputs = hash_u64s(
            0x6c61_7972,
            &[
                f.inputs,
                layer.id(),
                sea_level_m.to_bits(),
                crate::erosion_layer::COAST_FADE_M.to_bits(),
                u64::from(crate::erosion_layer::LAYER_READ_VERSION),
                u64::from(PINNED_DETAIL_VERSION),
                u64::from(crate::water_halo::WATER_HALO_VERSION),
            ],
        );
        f.layer = Some((layer, sea_level_m));
        f.halo = Some(Arc::new(crate::water_halo::WaterHalo::sea_only()));
        Ok(f)
    }

    /// This field reading the layer as GEN-188's plain read alone, with no smoothing and no halo (GEN-205): the surface the tests of the stored samples are made on (the live flood is decided on the drawn surface, GEN-204). The keys change
    /// (the flag enters them), so a tile made with it is never mixed with one made without.
    pub fn with_plain_read(mut self) -> Self {
        self.smooth_read = false;
        self.halo_key = PLAIN_READ_KEY;
        self
    }

    /// This field with the halo `halo` (GEN-205): the baked lakes the smoothed read fades back to the plain one around, and the memo of the weights the fields built over the same halo share. A field
    /// with the layer on has the sea alone until this is called. A halo with lakes enters the keys; one without leaves them as the sea alone has them. An error naming the problem where the layer is off.
    pub fn with_water_halo(mut self, halo: Arc<crate::water_halo::WaterHalo>) -> Result<Self, String> {
        let Some((layer, _)) = &self.layer else {
            return Err("the water halo belongs to the erosion layer: call with_layer first".into());
        };
        // the halo reads the lake mask at the layer's cells (GEN-205): one grid, or a one-cell line of water could cover no cell centre
        if let Some(l) = halo.lakes() {
            if l.cells() != layer.cells() {
                return Err(format!(
                    "the lake mask has {} cells a face edge and the layer {}: the water halo reads both on one grid",
                    l.cells(),
                    layer.cells()
                ));
            }
        }
        // the lakes enter the key only where the halo is read: a plain field ignores it, and one halo with no lakes is the sea alone
        self.halo_key = if !self.smooth_read {
            PLAIN_READ_KEY
        } else if halo.lakes().is_some() {
            hash_u64s(0x6c61_6b65, &[1, halo.identity()])
        } else {
            0
        };
        self.halo = Some(halo);
        Ok(self)
    }

    /// This field with the driver block of its tiles filled from the baked channels `src` (GEN-119): the deposited depth into the soil code, the drainage area into the moisture code. The heights, their keys
    /// and the climate are unchanged; the field's climate version word changes (and with it every mesh key), so a tile made without the channels is never mixed with one made with them.
    pub fn with_channels(mut self, src: Arc<dyn crate::channels::ChannelSource>) -> Self {
        self.channels = Some(src);
        self
    }

    /// Whether the erosion layer is on.
    pub fn layer_on(&self) -> bool {
        self.layer.is_some()
    }

    /// Whether the crease band is on.
    pub fn crease_band_on(&self) -> bool {
        self.crease_band.is_some()
    }

    /// Whether the relief channels are on.
    pub fn relief_on(&self) -> bool {
        self.relief_channels.is_some()
    }

    /// The first error reading the bake since the field was built, if any.
    pub fn error(&self) -> Option<String> {
        self.error.lock().expect("erosion error mutex").clone()
    }

    fn landform(&self) -> &crate::global::LandformLattice {
        self.landform.get_or_init(|| crate::global::landform_lattice(self.seed))
    }

    fn fail_text(&self, e: &str) {
        let mut slot = self.error.lock().expect("erosion error mutex");
        if slot.is_none() {
            *slot = Some(e.to_string());
        }
    }

    fn fail(&self, e: &crate::global::ReadError) {
        let mut slot = self.error.lock().expect("erosion error mutex");
        if slot.is_none() {
            *slot = Some(e.to_string());
        }
    }

    /// The largest height the field takes in magnitude at its relief scale (WDEF-017): the elevation clamp times the scale plus the deepest incision; with the relief channels on,
    /// `max|1 - k| max|m| + k_max` times that (`m + k (e - m) + k detail = (1 - k) m + k (e + detail)`).
    fn max_abs_height(&self) -> f64 {
        // The detail lies in [-0.75 A, 0.25 A]; pinned where the layer is read (GEN-187) it is the difference of two such values, within [-A, A].
        let detail = if self.layer.is_some() { AMPLITUDE_MAX_M } else { DETAIL_DOWN_M };
        let today = MAX_ELEVATION_M.max(-MIN_ELEVATION_M) * self.relief + detail;
        // The layer adds its change times a fade of at most 1: the largest magnitude of its planet-wide range, a sound bound.
        let layer = self.layer.as_ref().map_or(0.0, |(l, _)| {
            let (lo, hi) = l.global_range();
            lo.abs().max(hi.abs())
        });
        layer
            + match &self.relief_channels {
                None => today,
                // `m + k (e - m) + k detail = (1 - k) m + k (e + detail)`: with `|e + detail|` inside `today` and `k`, `m` inside the channels' planet range, `|1 - k| m + k today`.
                Some(r) => {
                    let g = r.global_range();
                    let (k, m) = (g[1].max(0.0), g[2].abs().max(g[3].abs()));
                    let one_minus_k = (1.0 - g[0]).abs().max((g[1] - 1.0).abs());
                    one_minus_k * m + k * today
                }
            }
    }

    /// The bounds of the bake's elevation read over a cap (the base alone, no creases): `None` where the scan declines (a cap too wide, or the C1 read below res 4). For tests.
    #[doc(hidden)]
    pub fn base_bounds(&self, centre: Vec3, angular_radius: f64) -> Option<(f64, f64)> {
        scan_base(&self.src, centre, angular_radius, self.c1).ok().flatten().map(|s| (s.lo, s.hi))
    }

    /// The fine-detail term at a direction as ADR 0098 sets it, before any pinning (GEN-187). For tests.
    #[doc(hidden)]
    pub fn detail_unpinned(&self, dir: Vec3) -> f64 {
        self.detail_via_c(&self.src, dir, false).1
    }

    /// The ground elevation of the bake at a direction, without creases.
    pub fn base_elevation(&self, dir: Vec3) -> f64 {
        self.base_via(&self.src, dir)
    }

    fn base_via(&self, src: &dyn LatticeSource, dir: Vec3) -> f64 {
        self.base_via_c(src, dir, false)
    }

    /// [`Self::base_via`], with `cached` the C1 stencils kept in the thread's cache (a batch revisits the cells of its neighbours; one read does not).
    fn base_via_c(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> f64 {
        let read = if self.c1 && cached {
            // One cache a thread: the same field's stencils are the same values from any source of the same bake.
            STENCILS.with(|c| read_elevation_c1_cached(src, &TangentWarp, dir, &mut c.borrow_mut(), self.id))
        } else if self.c1 {
            read_elevation_c1(src, &TangentWarp, dir)
        } else {
            read_direction(src, &TangentWarp, dir).map(|s| s.elevation_m)
        };
        match read {
            Ok(e) => f64::from(e),
            Err(e) => {
                self.fail(&e);
                f64::NAN
            }
        }
    }

    /// Half the width, in radians, of the slope stencil.
    fn delta(&self) -> f64 {
        SLOPE_CELLS * core::f64::consts::FRAC_PI_2 / f64::from(self.src.res().max(1))
    }

    /// Magnitude of the bake's gradient at a direction, in metres per radian. The gradient is the sum over the three
    /// coordinate axes `a` of the central difference of the elevation along the tangent part `t` of `a` times `t`
    /// (`sum t t^T` is the tangent projector), so it does not depend on a chosen tangent basis and is smooth in the direction.
    pub fn gradient(&self, d: Vec3) -> f64 {
        self.gradient_via(&self.src, d)
    }

    fn gradient_via(&self, src: &dyn LatticeSource, d: Vec3) -> f64 {
        self.gradient_via_c(src, d, false)
    }

    fn gradient_via_c(&self, src: &dyn LatticeSource, d: Vec3, cached: bool) -> f64 {
        self.gradient_vec_via_c(src, d, cached).length()
    }

    /// The bake's gradient vector at `d` in metres per radian (tangent): what [`Self::gradient`] takes the magnitude of.
    fn gradient_vec_via_c(&self, src: &dyn LatticeSource, d: Vec3, cached: bool) -> Vec3 {
        let delta = self.delta();
        let mut g = Vec3::new(0.0, 0.0, 0.0);
        for a in [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)] {
            let t = a - d * a.dot(d);
            let rise =
                self.base_via_c(src, (d + t * delta).normalized(), cached) - self.base_via_c(src, (d - t * delta).normalized(), cached);
            g = g + t * (rise / (2.0 * delta));
        }
        g
    }
}

impl ErosionField<'_> {
    /// [`HeightField::height`] reading the lattice through `src`.
    fn height_via(&self, src: &dyn LatticeSource, dir: Vec3) -> f64 {
        self.height_via_c(src, dir, false)
    }

    fn height_via_c(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> f64 {
        if let Some(lr) = self.shore_mode() {
            return self.shore_eval(lr, src, dir, cached, false).h;
        }
        let (e, detail) = self.pinned_detail_via_c(src, dir, cached);
        let h = self.compose(dir, e, detail);
        match &self.local_relief {
            Some(lr) if lr.guard && detail < 0.0 => self.water_guard(dir, h, detail).0,
            _ => h,
        }
    }

    /// SPIKE-166's water guard: where a lake's bowl lies within a cell of the point (a weight bilinear over the four cell centres around it, so the guard
    /// fades in over a cell), the relief may raise the ground but not cut it below the lake's level (`max(h, min(h_pre, level))`, `h_pre` the ground
    /// without the detail). Returns the guarded height, the band weight and the level (NaN without a bowl).
    fn water_guard(&self, dir: Vec3, h: f64, detail: f64) -> (f64, f64, f64) {
        let none = (h, 0.0, f64::NAN);
        let Some(halo) = &self.halo else { return none };
        let Some(lakes) = halo.lakes() else { return none };
        let n = lakes.cells() as f64;
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let (x, y) = ((s + 1.0) * 0.5 * n - 0.5, (t + 1.0) * 0.5 * n - 0.5);
        let (i0, j0) = (libm::floor(x) as i64, libm::floor(y) as i64);
        let (fx, fy) = (x - i0 as f64, y - j0 as f64);
        if lakes.lake_free_box(face, i0 - 2, j0 - 2, i0 + 3, j0 + 3) {
            return none;
        }
        let corner = |ci: i64, cj: i64| -> Option<f64> {
            let mut best: Option<f64> = None;
            for dj in -1..=1 {
                for di in -1..=1 {
                    if let Ok(Some(c)) = lakes.bowl_at(face, ci + di, cj + dj) {
                        best = Some(best.map_or(c.level_m, |b: f64| b.max(c.level_m)));
                    }
                }
            }
            best
        };
        let c = [corner(i0, j0), corner(i0 + 1, j0), corner(i0, j0 + 1), corner(i0 + 1, j0 + 1)];
        let wts = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
        let mut w = 0.0;
        let mut level = f64::NEG_INFINITY;
        for k in 0..4 {
            if let Some(l) = c[k] {
                w += wts[k];
                level = level.max(l);
            }
        }
        if w <= 0.0 {
            return none;
        }
        let h_pre = h - detail;
        let floor = h_pre.min(level);
        (h + w * (h.max(floor) - h), w, level)
    }

    /// E1 step 0: the relief when the shore fade is on (`shore = 1`, with the layer).
    fn shore_mode(&self) -> Option<&crate::local_relief::LocalRelief> {
        match (&self.local_relief, &self.layer) {
            (Some(lr), Some(_)) if lr.file.shore > 0.0 => Some(lr),
            _ => None,
        }
    }

    /// E1 step 0: the nearest bowl cell's lake within 2 cells of `dir` (F13: the lake whose bowl is nearest, not the highest level): its level, the
    /// reach weight (1 within 1 cell of the bowl cell's square, a smoothstep to 0 at 2 cells) and whether the point's own cell is that bowl cell.
    pub fn nearest_bowl(&self, dir: Vec3) -> Option<(f64, f64, bool)> {
        self.nearest_bowl_rule(dir, 0.0).map(|(l, w, b, _)| (l, w, b))
    }

    /// E1 step 0b: [`Self::nearest_bowl`] under the reach rule `rule` (`lake_reach`), with the distance in cells.
    pub fn nearest_bowl_rule(&self, dir: Vec3, rule: f64) -> Option<(f64, f64, bool, f64)> {
        let reach: i64 = if rule >= 2.0 { 3 } else { 2 };
        let halo = self.halo.as_ref()?;
        let lakes = halo.lakes()?;
        let n = lakes.cells() as f64;
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let (x, y) = ((s + 1.0) * 0.5 * n, (t + 1.0) * 0.5 * n);
        let (i0, j0) = (libm::floor(x) as i64, libm::floor(y) as i64);
        if lakes.lake_free_box(face, i0 - reach - 1, j0 - reach - 1, i0 + reach + 1, j0 + reach + 1) {
            return None;
        }
        let mut best: Option<(f64, f64, i64, i64)> = None;
        for dj in -reach..=reach {
            for di in -reach..=reach {
                let (ci, cj) = (i0 + di, j0 + dj);
                if let Ok(Some(c)) = lakes.bowl_at(face, ci, cj) {
                    // the distance from the point to the cell's square, in cells
                    let dx = (ci as f64 - x).max(x - (ci + 1) as f64).max(0.0);
                    let dy = (cj as f64 - y).max(y - (cj + 1) as f64).max(0.0);
                    let d = libm::sqrt(dx * dx + dy * dy);
                    // ties: the lower level (a cascade's lower shore keeps its own lake), then the cell order (deterministic)
                    let better = match best {
                        None => true,
                        Some((bd, bl, bi, bj)) => d < bd || (d == bd && (c.level_m < bl || (c.level_m == bl && (cj, ci) < (bj, bi)))),
                    };
                    if better {
                        best = Some((d, c.level_m, ci, cj));
                    }
                }
            }
        }
        let (d, level, _, _) = best?;
        let end = if rule >= 2.0 { 3.0 } else { 2.0 };
        if d >= end {
            return None;
        }
        let wr = if rule >= 2.0 {
            1.0 - smoothstep(2.0, 3.0, d)
        } else if rule >= 1.0 {
            1.0
        } else {
            1.0 - smoothstep(1.0, 2.0, d)
        };
        Some((level, wr, d == 0.0, d))
    }

    /// E1 step 0: the shore fade of ADR 0144 point 6: the relief scaled by `smoothstep(0, band, h_pre - level)` at the sea level and at the nearest
    /// bowl's lake level (faded in by its reach weight), `h_pre` the ground without the relief; then the safety net `max(h, level)` where `h_pre >= level`.
    fn shore_eval(
        &self,
        lr: &crate::local_relief::LocalRelief,
        src: &dyn LatticeSource,
        dir: Vec3,
        cached: bool,
        plain_only: bool,
    ) -> ShoreEval {
        let Some((_, sea)) = &self.layer else { unreachable!("the shore fade needs the layer") };
        let sea = *sea;
        let e = self.base_via_c(src, dir, cached);
        let gvec = self.gradient_vec_via_c(src, dir, cached);
        // E1 Stop A: `B + L` read as the field reads it (halo-blended where the halo weighs: step 0b) and plain (GEN-230); `split_read` picks one
        let h0_field = self.compose_with(dir, e, 0.0, plain_only);
        let h0_plain = if plain_only { h0_field } else { self.compose_with(dir, e, 0.0, true) };
        let (h0, h0_alt) = if lr.file.split_read > 0.0 { (h0_plain, h0_field) } else { (h0_field, h0_plain) };
        let f = if lr.file.split_pre > 0.0 { smoothstep(sea, sea + lr.file.split_m, h0) } else { smoothstep(sea, sea + RELIEF_COAST_M, e) };
        let f_alt = if lr.file.split_pre > 0.0 { smoothstep(sea, sea + lr.file.split_m, h0_alt) } else { f };
        // E1 Stop A: the crease share's pin (`pin > 0`): `(1 - f) (c - I(c))`, `I` GEN-187's interpolant of the crease at the four layer centres
        let crease = if f < 1.0 {
            let c = self.crease_detail(dir, e, gvec.length() / self.radius_m);
            let c = if lr.file.pin > 0.0 { c - self.crease_interpolant(src, dir, cached) } else { c };
            (1.0 - f) * c
        } else {
            0.0
        };
        let band_cell = crate::local_relief::band_min_cell();
        let (rel, a_nom, a_bnd, a_neg, a_pos) =
            if f > 0.0 && (band_cell <= 0.0 || lr.max_cell() >= band_cell) && crate::local_relief::prof() & 8 == 0 {
                let pt = if lr.file.centre_drivers > 0.0 {
                    self.relief_point_centres(lr, dir, sea, gvec)
                } else {
                    self.relief_point(lr, src, dir, e, sea, gvec)
                };
                let fall = |cell: f64, i: i64, j: i64| self.hex_fall(lr, pt.face, i, j, cell);
                let (an, ab) = lr.amplitude_at(&pt);
                let (pn, pp) = lr.amplitude_proven(&pt);
                (f * lr.relief(&pt, &fall), f * an, f * ab, f * pn, f * pp)
            } else {
                (0.0, 0.0, 0.0, 0.0, 0.0)
            };
        let h_pre = self.compose_with(dir, e, crease, plain_only);
        let band_m = if lr.file.shore_band_mult > 0.0 {
            (lr.file.shore_band_mult
                * if lr.file.shore_amp >= 2.0 {
                    a_neg
                } else if lr.file.shore_amp > 0.0 {
                    a_bnd
                } else {
                    a_nom
                })
            .max(lr.file.shore_band_m)
        } else {
            lr.file.shore_band_m
        };
        let fade_at = |x: f64| {
            if x <= 0.0 {
                0.0
            } else if x >= band_m {
                1.0
            } else {
                smoothstep(0.0, band_m, x)
            }
        };
        let s_sea = fade_at(h_pre - sea);
        let lake = self.nearest_bowl_rule(dir, lr.file.lake_reach);
        let (lake_level, lake_wr, in_bowl, lake_d) = lake.unwrap_or((f64::NAN, 0.0, false, f64::NAN));
        let s_lake = if lake.is_some() { 1.0 - lake_wr * (1.0 - fade_at(h_pre - lake_level)) } else { 1.0 };
        let fade = s_sea * s_lake;
        let h_nonet = if rel == 0.0 { h_pre } else { h_pre + fade * rel };
        let mut h = h_nonet;
        let (mut bind_sea, mut bind_lake) = (false, false);
        if lr.file.net_rule > 0.0 {
            // GEN-234: binds are counted before the net; the net raises by `w max(0, min(h_pre, level) - h)`
            bind_sea = h_pre >= sea && h_nonet < sea;
            bind_lake = lake.is_some() && lake_wr > 0.0 && h_pre >= lake_level && h_nonet < lake_level;
            if lr.file.shore_net > 0.0 {
                h += (h_pre.min(sea) - h).max(0.0);
                if lake.is_some() && lake_wr > 0.0 {
                    h += lake_wr * (h_pre.min(lake_level) - h).max(0.0);
                }
            }
        } else if lr.file.shore_net > 0.0 {
            if h_pre >= sea && h < sea {
                h = sea;
                bind_sea = true;
            }
            if lake.is_some() && lake_wr > 0.0 && h_pre >= lake_level && h < lake_level {
                h = lake_level;
                bind_lake = true;
            }
        }
        let cut_sea = h_pre >= sea && h < sea;
        let cut_lake = lake.is_some() && lake_wr > 0.0 && h_pre >= lake_level && h < lake_level;
        ShoreEval {
            e,
            crease,
            h_pre,
            relief: rel,
            fade,
            band_m,
            a_nom,
            a_bnd,
            lake_level,
            lake_wr,
            in_bowl,
            h_nonet,
            h,
            bind_sea,
            bind_lake,
            a_neg,
            a_pos,
            lake_d,
            h0,
            split: f,
            split_alt: f_alt,
            cut_sea,
            cut_lake,
        }
    }

    /// E1 Stop A: GEN-187's interpolant of the crease detail from the four layer cell centres around `dir` (cross-faded at a cube edge as the
    /// layer's stencil is); 0 at a centre.
    fn crease_interpolant(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> f64 {
        let Some((layer, _)) = &self.layer else { return 0.0 };
        let stencil = layer.centres_around(dir);
        if stencil.at_centre {
            return 0.0;
        }
        let mut interpolant = 0.0;
        for ((centre, w), cell) in stencil.centres.iter().zip(&stencil.cells) {
            if *w > 0.0 {
                interpolant += w * self.crease_centre(src, *centre, *cell, cached);
            }
        }
        interpolant
    }

    /// E1 Stop A: the unpinned crease detail at a layer cell centre (main's `centre_detail` without the spike's relief), memoised by this thread.
    fn crease_centre(&self, src: &dyn LatticeSource, centre: Vec3, cell: (u8, u32, u32), cached: bool) -> f64 {
        if let Some(v) = CREASE_MEMO.with(|m| {
            let m = m.borrow();
            if m.0 == self.id {
                m.1.get(&cell).copied()
            } else {
                None
            }
        }) {
            return v;
        }
        let e = self.base_via_c(src, centre, cached);
        let g = self.gradient_vec_via_c(src, centre, cached).length() / self.radius_m;
        let v = self.crease_detail(centre, e, g);
        if v.is_finite() {
            CREASE_MEMO.with(|m| {
                let mut m = m.borrow_mut();
                if m.0 != self.id || m.1.len() >= PIN_MEMO_CAP {
                    m.0 = self.id;
                    m.1.clear();
                }
                m.1.insert(cell, v);
            });
        }
        v
    }

    /// E1 Stop A: GEN-231's `B_s`: the cubic B-spline of the bake's 4 x 4 lattice stencil at `dir` (drivers only), with its tangent gradient in metres
    /// per radian and its Laplacian in metres per radian squared (on the face's lattice axes; no cube-edge cross-fade: an interior read).
    pub fn bspline_base(&self, src: &dyn LatticeSource, dir: Vec3) -> Result<(f64, Vec3, f64), String> {
        let res = src.res();
        let at = crate::global::locate_direction(res, &TangentWarp, dir).map_err(|e| format!("{e:?}"))?;
        let (i0, j0) = (i64::from(at.i) - 1, i64::from(at.j) - 1);
        let hit =
            BS_LAST.with(|c| c.borrow().filter(|(id, f, a, b, _)| *id == self.id && *f == at.face.0 && *a == i0 && *b == j0).map(|x| x.4));
        let p = match hit {
            Some(p) => p,
            None => {
                let mut p = [[0.0f64; 4]; 4];
                for (r, row) in p.iter_mut().enumerate() {
                    for (c, v) in row.iter_mut().enumerate() {
                        *v = crate::global::c1_node(src, &TangentWarp, at.face, i0 + c as i64, j0 + r as i64)
                            .map_err(|e| format!("{e:?}"))?;
                    }
                }
                BS_LAST.with(|c| *c.borrow_mut() = Some((self.id, at.face.0, i0, j0, p)));
                p
            }
        };
        let w = |t: f64| {
            let (t2, t3) = (t * t, t * t * t);
            [
                (1.0 - t) * (1.0 - t) * (1.0 - t) / 6.0,
                (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
                (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
                t3 / 6.0,
            ]
        };
        let w1 = |t: f64| [-0.5 * (1.0 - t) * (1.0 - t), 1.5 * t * t - 2.0 * t, -1.5 * t * t + t + 0.5, 0.5 * t * t];
        let w2 = |t: f64| [1.0 - t, 3.0 * t - 2.0, 1.0 - 3.0 * t, t];
        let (tu, tv) = (at.wu, at.wv);
        let (wx, wy, dx, dy, ddx, ddy) = (w(tu), w(tv), w1(tu), w1(tv), w2(tu), w2(tv));
        let (mut v, mut gx, mut gy, mut lxx, mut lyy) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for r in 0..4 {
            for c in 0..4 {
                v += wy[r] * wx[c] * p[r][c];
                gx += wy[r] * dx[c] * p[r][c];
                gy += dy[r] * wx[c] * p[r][c];
                lxx += wy[r] * ddx[c] * p[r][c];
                lyy += ddy[r] * wx[c] * p[r][c];
            }
        }
        // the tangent of a lattice step along each axis (radians a cell), at the point
        let half = f64::from(res) * 0.5;
        let (x, y) = (f64::from(at.i) + tu, f64::from(at.j) + tv);
        let at_dir = |xx: f64, yy: f64| planet_core::cube::face_to_direction(&TangentWarp, at.face, xx / half - 1.0, yy / half - 1.0);
        let tan = |q: Vec3| q - dir * q.dot(dir);
        let a = tan(at_dir(x + 0.5, y) - at_dir(x - 0.5, y));
        let b = tan(at_dir(x, y + 0.5) - at_dir(x, y - 0.5));
        let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b));
        let det = aa * bb - ab * ab;
        let (al, be) = ((gx * bb - gy * ab) / det, (gy * aa - gx * ab) / det);
        Ok((v, a * al + b * be, lxx / aa + lyy / bb))
    }

    /// SPIKE-166: the layer's cells a face edge and the sea level, if the layer is read.
    pub fn layer_cells_and_sea(&self) -> Option<(usize, f64)> {
        self.layer.as_ref().map(|(l, sea)| (l.cells(), *sea))
    }

    /// SPIKE-166: the probe's reads at `dir` (the full source).
    pub fn relief_probe(&self, dir: Vec3) -> ReliefProbe {
        if let Some(lr) = self.shore_mode() {
            let s = self.shore_eval(lr, &self.src, dir, true, false);
            return ReliefProbe {
                e: s.e,
                detail: s.crease + s.fade * s.relief,
                h: s.h,
                h_unguarded: s.h_nonet,
                band: 0.0,
                level: f64::NAN,
                h_pre: s.h_pre,
                relief: s.relief,
                fade: s.fade,
                band_m: s.band_m,
                a_nom: s.a_nom,
                a_bnd: s.a_bnd,
                lake_level: s.lake_level,
                lake_wr: s.lake_wr,
                in_bowl: s.in_bowl,
                h_nonet: s.h_nonet,
                bind_sea: s.bind_sea,
                bind_lake: s.bind_lake,
                a_neg: s.a_neg,
                a_pos: s.a_pos,
                lake_d: s.lake_d,
                h0: s.h0,
                split: s.split,
                split_alt: s.split_alt,
                crease: s.crease,
                cut_sea: s.cut_sea,
                cut_lake: s.cut_lake,
            };
        }
        let (e, detail) = self.pinned_detail_via_c(&self.src, dir, true);
        let h0 = self.compose(dir, e, detail);
        let (h, band, level) = self.water_guard(dir, h0, detail);
        let guarded = matches!(&self.local_relief, Some(lr) if lr.guard) && detail < 0.0;
        // the shore fields for the old guard: the ground without the detail and the nearest bowl (for the same counts)
        let lake = self.nearest_bowl(dir);
        let (lake_level, lake_wr, in_bowl) = lake.unwrap_or((f64::NAN, 0.0, false));
        let hd = if guarded { h } else { h0 };
        ReliefProbe {
            e,
            detail,
            h: hd,
            h_unguarded: h0,
            band,
            level,
            h_pre: h0 - detail,
            relief: detail,
            fade: 1.0,
            band_m: 0.0,
            a_nom: f64::NAN,
            a_bnd: f64::NAN,
            lake_level,
            lake_wr,
            in_bowl,
            h_nonet: h0,
            bind_sea: false,
            bind_lake: hd != h0,
            a_neg: f64::NAN,
            a_pos: f64::NAN,
            lake_d: f64::NAN,
            h0: f64::NAN,
            split: f64::NAN,
            split_alt: f64::NAN,
            crease: f64::NAN,
            cut_sea: false,
            cut_lake: false,
        }
    }

    /// The plain surface at `dir` (GEN-188's read of the change, no halo weight): what the field draws on water and its shore, and what a direct read of the ground under the sea measures (GEN-205's second wet test).
    fn plain_surface_at(&self, dir: Vec3) -> f64 {
        if let Some(lr) = self.shore_mode() {
            let r = self.shore_eval(lr, &self.src, dir, true, true);
            return if lr.file.wet_pre > 0.0 { r.h_pre } else { r.h };
        }
        let (e, detail) = self.pinned_detail_via_c(&self.src, dir, true);
        let h = self.compose_with(dir, e, detail, true);
        match &self.local_relief {
            Some(lr) if lr.guard && detail < 0.0 => self.water_guard(dir, h, detail).0,
            _ => h,
        }
    }

    /// The base elevation and the detail at `dir`, the detail pinned to the stored samples where the layer is read (GEN-187, ADR 0122 point 1).
    fn pinned_detail_via_c(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> (f64, f64) {
        let (e, detail) = self.detail_via_c(src, dir, cached);
        // GEN-187 (ADR 0122 point 1): where the layer is read the detail is pinned to the stored samples: minus its bilinear interpolant from the four
        // surrounding cell centres of the layer, so it is 0 at every centre and the ground there is the stored base plus the change.
        let detail = match &self.layer {
            None => detail,
            Some(_) if matches!(&self.local_relief, Some(lr) if lr.file.pin == 0.0) => detail,
            Some((layer, sea)) => {
                let stencil = layer.centres_around(dir);
                let kernel = self.local_relief.as_ref().map_or(0.0, |lr| lr.file.pin_kernel);
                if stencil.at_centre {
                    0.0
                } else {
                    // SPIKE-166's local pin on land (the sea floor's creases keep the bilinear pin: their long wavelengths need it), blended in over
                    // 10 to 60 m above the sea level of the base; both pins are 0 at every centre, so the blend is too
                    let b = if kernel > 0.0 { smoothstep(*sea + RELIEF_COAST_M, *sea + RELIEF_COAST_M + 50.0, e) } else { 0.0 };
                    let kernel_pinned = if b > 0.0 { self.kernel_pinned(src, dir, detail, kernel, cached) } else { 0.0 };
                    let bilinear_pinned = if b < 1.0 {
                        let mut interpolant = 0.0;
                        for ((centre, w), cell) in stencil.centres.iter().zip(&stencil.cells) {
                            if *w > 0.0 {
                                // The centres' reads are in a gathered batch's footprint (`gather_footprint`). A centre's detail is a pure function of the field and
                                // the cell, so this thread keeps it for the points around it (a neighbouring sample reads the same four).
                                interpolant += w * self.centre_detail(src, *centre, *cell, cached);
                            }
                        }
                        match &self.local_relief {
                            Some(lr) if lr.file.pin_compensation > 0.0 => {
                                // SPIKE-166: the residual's variance grows by `1 + sum w^2` between the centres for relief finer than a cell; scale it back.
                                let w2: f64 = stencil.centres.iter().map(|(_, w)| w * w).sum();
                                let k = 1.0 + lr.file.pin_compensation * (1.0 / libm::sqrt(1.0 + w2) - 1.0);
                                (detail - interpolant) * k
                            }
                            _ => detail - interpolant,
                        }
                    } else {
                        0.0
                    };
                    if b >= 1.0 {
                        kernel_pinned
                    } else if b <= 0.0 {
                        bilinear_pinned
                    } else {
                        (1.0 - b) * bilinear_pinned + b * kernel_pinned
                    }
                }
            }
        };
        (e, detail)
    }

    /// SPIKE-166's local pin: only the nearest centre's value, faded out by `(1 - (d / r)^2)^3` within `r` cells of it (`r` varying by `pin_kernel_var`
    /// with a noise in round 2), so the relief is 0 at every centre and untouched beyond `r`: no cell-wide amplitude pattern, one centre read.
    fn kernel_pinned(&self, src: &dyn LatticeSource, dir: Vec3, detail: f64, kernel: f64, cached: bool) -> f64 {
        let Some((layer, _)) = &self.layer else { return detail };
        let n = layer.cells() as f64;
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let (x, y) = (((s + 1.0) * 0.5 * n - 0.5).clamp(0.0, n - 1.0), ((t + 1.0) * 0.5 * n - 0.5).clamp(0.0, n - 1.0));
        let (ri, rj) = (libm::round(x), libm::round(y));
        let r = match &self.local_relief {
            Some(lr) if lr.file.pin_kernel_var > 0.0 => {
                let pp = [dir.x * self.radius_m, dir.y * self.radius_m, dir.z * self.radius_m];
                kernel
                    * (1.0
                        + lr.file.pin_kernel_var * crate::local_relief::perlin_world(pp, 150.0, 31, (lr.seed as u32) ^ 0x7069_6e72).0 * 2.0)
                        .max(0.2)
            }
            _ => kernel,
        };
        let d2 = ((x - ri) * (x - ri) + (y - rj) * (y - rj)) / (r * r);
        if d2 >= 1.0 {
            detail
        } else {
            let k = (1.0 - d2) * (1.0 - d2) * (1.0 - d2);
            let cell = (face.0, ri as u32, rj as u32);
            let centre = Self::node_dir(face.0, n, ri as i64, rj as i64);
            detail - k * self.centre_detail(src, centre, cell, cached)
        }
    }

    /// The unpinned detail at a layer cell centre, from this thread's memo of the field's centres (GEN-187): the same value as evaluating it, bit for bit.
    fn centre_detail(&self, src: &dyn LatticeSource, centre: Vec3, cell: (u8, u32, u32), cached: bool) -> f64 {
        if let Some(v) = PIN_MEMO.with(|m| {
            let m = m.borrow();
            if m.0 == self.id {
                m.1.get(&cell).copied()
            } else {
                None
            }
        }) {
            return v;
        }
        let v = self.detail_via_c(src, centre, cached).1;
        // A failed read (NaN, recorded) is not kept: the next read tries again.
        if v.is_finite() {
            PIN_MEMO.with(|m| {
                let mut m = m.borrow_mut();
                if m.0 != self.id || m.1.len() >= PIN_MEMO_CAP {
                    m.0 = self.id;
                    m.1.clear();
                }
                m.1.insert(cell, v);
            });
        }
        v
    }

    /// The lattice reads of a height at `dir` for a gathered batch (GEN-020): the base and its gradient at the point and, where the detail is pinned (GEN-187), at the layer's
    /// cell centres the pin reads.
    fn gather_footprint(&self, g: &dyn LatticeSource, dir: Vec3) {
        self.base_via(g, dir);
        self.gradient_via(g, dir);
        if let Some((layer, _)) = &self.layer {
            let stencil = layer.centres_around(dir);
            if !stencil.at_centre {
                for (centre, w) in stencil.centres {
                    if w > 0.0 {
                        self.base_via(g, centre);
                        self.gradient_via(g, centre);
                    }
                }
            }
        }
    }

    /// The reach in bake cells of a height's reads around its point: the gradient's, and the pin's centres where the layer is read (GEN-187).
    fn gather_reach(&self) -> u32 {
        match &self.layer {
            None => GRADIENT_REACH_CELLS,
            Some((layer, _)) => {
                let pin = libm::ceil(PIN_REACH_CELLS * f64::from(self.src.res()) / layer.cells() as f64) as u32;
                GRADIENT_REACH_CELLS + pin
            }
        }
    }

    /// The base elevation at `dir` and the fine-detail term there as ADR 0098 sets it (the crease octaves, banded where the band is on).
    fn detail_via_c(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> (f64, f64) {
        if let (Some(lr), Some((_, sea))) = (&self.local_relief, &self.layer) {
            let e = self.base_via_c(src, dir, cached);
            let gvec = self.gradient_vec_via_c(src, dir, cached);
            let f = smoothstep(*sea, *sea + RELIEF_COAST_M, e);
            let plain = if f < 1.0 { self.crease_detail(dir, e, gvec.length() / self.radius_m) } else { 0.0 };
            // round 2's coarse-tile band limit: nothing of the relief is at or above the limit, so nothing is read
            let band = crate::local_relief::band_min_cell();
            let rel =
                if f > 0.0 && (band <= 0.0 || lr.max_cell() >= band) { self.local_relief_at(lr, src, dir, e, *sea, gvec) } else { 0.0 };
            return (e, (1.0 - f) * plain + f * rel);
        }
        let e = self.base_via_c(src, dir, cached);
        let slope = self.gradient_via_c(src, dir, cached) / self.radius_m;
        let c = carve(slope);
        // Where the slope factor is 1 the landform changes nothing (`fine_carve(1, L)` is 1), so it is not evaluated.
        let l = if c >= 1.0 { 0.0 } else { self.landform().at(dir) };
        let detail = match &self.crease_band {
            Some((band, weights)) => {
                let s = band.share(e);
                if s <= 0.0 {
                    detail_m(self.seed, dir, e, c, l)
                } else if s >= 1.0 {
                    detail_m_weighted(self.seed, dir, e, c, l, Some(weights))
                } else {
                    (1.0 - s) * detail_m(self.seed, dir, e, c, l) + s * detail_m_weighted(self.seed, dir, e, c, l, Some(weights))
                }
            }
            None => detail_m(self.seed, dir, e, c, l),
        };
        (e, detail)
    }

    /// The crease detail at `dir` of base `e` and bake slope `slope` (what [`Self::detail_via_c`] computes without the local relief).
    fn crease_detail(&self, dir: Vec3, e: f64, slope: f64) -> f64 {
        let c = carve(slope);
        let l = if c >= 1.0 { 0.0 } else { self.landform().at(dir) };
        match &self.crease_band {
            Some((band, weights)) => {
                let s = band.share(e);
                if s <= 0.0 {
                    detail_m(self.seed, dir, e, c, l)
                } else if s >= 1.0 {
                    detail_m_weighted(self.seed, dir, e, c, l, Some(weights))
                } else {
                    (1.0 - s) * detail_m(self.seed, dir, e, c, l) + s * detail_m_weighted(self.seed, dir, e, c, l, Some(weights))
                }
            }
            None => detail_m(self.seed, dir, e, c, l),
        }
    }

    /// SPIKE-166: the layer's plain change at `d`, NaN (recorded) on a failed read.
    fn change_plain(&self, d: Vec3) -> f64 {
        match &self.layer {
            None => 0.0,
            Some((layer, _)) => match layer.change_at(d) {
                Ok(c) => c,
                Err(e) => {
                    self.fail_text(&e);
                    f64::NAN
                }
            },
        }
    }

    /// SPIKE-166: the tangent gradient (m/m) of the pre-relief surface at `d`: the bake's (`gvec`, m/rad) plus the layer change's, central differences
    /// a quarter of a layer cell apart along the three tangent projections.
    fn surface_gradient(&self, d: Vec3, gvec: Vec3) -> Vec3 {
        let mut g = gvec * (1.0 / self.radius_m);
        if crate::local_relief::prof() & 1 != 0 {
            return g;
        }
        if let Some((layer, _)) = &self.layer {
            let delta = 0.25 * core::f64::consts::FRAC_PI_2 / layer.cells() as f64;
            let mut gl = Vec3::new(0.0, 0.0, 0.0);
            for a in [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)] {
                let t = a - d * a.dot(d);
                let rise = self.change_plain((d + t * delta).normalized()) - self.change_plain((d - t * delta).normalized());
                gl = gl + t * (rise / (2.0 * delta));
            }
            g = g + gl * (1.0 / self.radius_m);
        }
        g
    }

    /// SPIKE-166: the fall line at a stamps' hex vertex `(i, j)` of `face` (a unit vector on the turned face plane), from the gradient there (the full
    /// source: a vertex lies outside a gathered batch's footprint), with a hashed direction where the ground is flat; memoised by this thread.
    fn hex_fall(&self, lr: &crate::local_relief::LocalRelief, face: u8, i: i64, j: i64, cell_m: f64) -> [f64; 2] {
        if let Some(v) = FALL_MEMO.with(|m| {
            let m = m.borrow();
            if m.0 == self.id {
                m.1.get(&(face, i, j, cell_m.to_bits())).copied()
            } else {
                None
            }
        }) {
            return v;
        }
        let pl = crate::local_relief::hex_vertex(i, j, cell_m);
        let turn = crate::local_relief::HEX_TURN_DEG.to_radians();
        let (c, s) = (libm::cos(turn), libm::sin(turn));
        // undo the turn: plane = R(turn) (x, y)
        let (x, y) = (pl[0] * c + pl[1] * s, -pl[0] * s + pl[1] * c);
        let k = self.radius_m * core::f64::consts::FRAC_PI_4;
        let f = planet_core::Face(face);
        let vd = planet_core::cube::face_to_direction(&TangentWarp, f, x / k, y / k);
        // the fall line from the driver lattice where the drivers are read there (no reads of its own), else from the vertex's own gradient
        let g = match &self.layer {
            Some((_, sea)) if lr.file.centre_drivers > 0.0 => {
                let p = self.relief_point_centres(lr, vd, *sea, self.gradient_vec_via_c(&self.src, vd, false));
                Vec3::new(p.grad[0], p.grad[1], p.grad[2])
            }
            _ => self.surface_gradient(vd, self.gradient_vec_via_c(&self.src, vd, false)),
        };
        let (u, v) = (f.u_axis(), f.v_axis());
        let (gu, gv) = (g.dot(u), g.dot(v));
        let (gx, gy) = (gu * c - gv * s, gu * s + gv * c);
        let h = crate::local_relief::hash3(i, j, i64::from(face), (lr.seed & 0xffff_ffff) as u32 ^ 0x0066_616c);
        let ang = crate::local_relief::unit(h) * core::f64::consts::TAU;
        let (fx, fy) = (-gx + 0.03 * libm::cos(ang), -gy + 0.03 * libm::sin(ang));
        let l = libm::sqrt(fx * fx + fy * fy);
        let out = [fx / l, fy / l];
        if out[0].is_finite() {
            FALL_MEMO.with(|m| {
                let mut m = m.borrow_mut();
                if m.0 != self.id || m.1.len() >= PIN_MEMO_CAP {
                    m.0 = self.id;
                    m.1.clear();
                }
                m.1.insert((face, i, j, cell_m.to_bits()), out);
            });
        }
        out
    }

    /// SPIKE-166: the recipe weights at `dir` from ADR 0138's material weights over the driver vector of the pre-relief height `h` and gradient `g` (m/m).
    fn driver_vec(
        &self,
        lr: &crate::local_relief::LocalRelief,
        src: &dyn LatticeSource,
        dir: Vec3,
        h: f64,
        g: Vec3,
        sea: f64,
    ) -> [f64; 11] {
        let gl2 = g.dot(g);
        let slope_cos = 1.0 / libm::sqrt(1.0 + gl2);
        let (t0, precip) = match read_direction(&crate::climate::SeaLevelLattice(src), &TangentWarp, dir) {
            Ok(s) => (f64::from(s.temperature_c), f64::from(s.precipitation_mm)),
            Err(er) => {
                self.fail(&er);
                (f64::NAN, f64::NAN)
            }
        };
        let temperature = t0 - crate::global::lapse_c(h);
        let (mut soil, mut moisture, mut fill, mut erosion) = (crate::drivers::NEUTRAL_SOIL_M, crate::drivers::NEUTRAL_MOISTURE, 0.0, 0.0);
        if let Some(ch) = &self.channels {
            let rd = |r: Result<Option<f32>, String>| r.ok().flatten().filter(|x| x.is_finite()).map(f64::from);
            if let Some(x) = rd(ch.deposited_depth_m(dir)) {
                soil = x;
            }
            if let Some(m) = rd(ch.moisture(dir)) {
                moisture = m;
            } else if let Some(a) = rd(ch.area_log2_cells(dir)) {
                moisture = crate::drivers::wetness_of_area_log2(a);
            }
            if let Some(x) = rd(ch.fill_depth_m(dir)) {
                fill = x;
            }
            if let Some(x) = rd(ch.erosion_depth_m(dir)) {
                erosion = x;
            }
        }
        let lat = libm::asin(dir.z.clamp(-1.0, 1.0));
        let insolation = crate::drivers::neutral_insolation(lat);
        let b = crate::surface_material::breakup(dir, self.radius_m);
        let v = [slope_cos, h - sea, 0.0, temperature, precip, soil, moisture, insolation, fill, erosion, b];
        let _ = lr;
        v
    }

    /// SPIKE-166: the recipe weights at `dir` from ADR 0138's material weights over the driver vector of the pre-relief height `h` and gradient `g` (m/m).
    fn recipe_weights_at(
        &self,
        lr: &crate::local_relief::LocalRelief,
        src: &dyn LatticeSource,
        dir: Vec3,
        h: f64,
        g: Vec3,
        sea: f64,
    ) -> Vec<f64> {
        let v = self.driver_vec(lr, src, dir, h, g, sea);
        let mw = crate::surface_material::material_weights(&lr.table, &v, None);
        lr.recipe_weights(&mw)
    }

    /// SPIKE-166: the material drivers and the relief's point inputs at `dir` (base `e`, sea level `sea`, bake gradient `gvec` in m/rad).
    pub fn relief_point(
        &self,
        lr: &crate::local_relief::LocalRelief,
        src: &dyn LatticeSource,
        dir: Vec3,
        e: f64,
        sea: f64,
        gvec: Vec3,
    ) -> crate::local_relief::PointIn {
        let g = self.surface_gradient(dir, gvec);
        let h = e + self.change_plain(dir);
        if crate::local_relief::prof() & 2 != 0 {
            let mut rw = vec![0.0; lr.file.recipes.len()];
            rw.iter_mut().take(2).for_each(|w| *w = 0.5);
            return crate::local_relief::PointIn {
                p: [dir.x * self.radius_m, dir.y * self.radius_m, dir.z * self.radius_m],
                d: dir,
                grad: [g.x, g.y, g.z],
                height_over_sea_m: h - sea,
                recipe_weights: rw,
                face: 0,
                plane: [0.0, 0.0],
            };
        }
        let rw = self.recipe_weights_at(lr, src, dir, h, g, sea);
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let k = self.radius_m * core::f64::consts::FRAC_PI_4;
        let (x, y) = (s * k, t * k);
        let turn = crate::local_relief::HEX_TURN_DEG.to_radians();
        let (c, sn) = (libm::cos(turn), libm::sin(turn));
        crate::local_relief::PointIn {
            p: [dir.x * self.radius_m, dir.y * self.radius_m, dir.z * self.radius_m],
            d: dir,
            grad: [g.x, g.y, g.z],
            height_over_sea_m: h - sea,
            recipe_weights: rw,
            face: face.0,
            plane: [x * c - y * sn, x * sn + y * c],
        }
    }

    /// SPIKE-166: the direction of driver lattice node `(i, j)` of `face` (the layer's cell centres; `n` cells an edge).
    fn node_dir(face: u8, n: f64, i: i64, j: i64) -> Vec3 {
        planet_core::cube::face_to_direction(
            &TangentWarp,
            planet_core::Face(face),
            2.0 * (i as f64 + 0.5) / n - 1.0,
            2.0 * (j as f64 + 0.5) / n - 1.0,
        )
    }

    /// SPIKE-166: the pre-relief height at a layer cell centre (base plus the plain change: the stored sample), memoised by this thread.
    fn node_h(&self, face: u8, n: f64, i: i64, j: i64) -> f64 {
        let key = (face, i as u32, j as u32);
        if let Some(v) = PRE_MEMO.with(|m| {
            let m = m.borrow();
            if m.0 == self.id {
                m.1.get(&key).copied()
            } else {
                None
            }
        }) {
            return v;
        }
        let d = Self::node_dir(face, n, i, j);
        let v = self.base_via_c(&self.src, d, true) + self.change_plain(d);
        if v.is_finite() {
            PRE_MEMO.with(|m| {
                let mut m = m.borrow_mut();
                if m.0 != self.id || m.1.len() >= PIN_MEMO_CAP {
                    m.0 = self.id;
                    m.1.clear();
                }
                m.1.insert(key, v);
            });
        }
        v
    }

    /// SPIKE-166: the drivers at a node of the driver lattice (every `k`-th layer cell centre): the height over the sea and the recipe weights
    /// tabulated over [`RELIEF_SLOPE_COS`] (every driver of the node but the slope, which the point gives); memoised by this thread.
    fn node_drivers(&self, lr: &crate::local_relief::LocalRelief, face: u8, n: f64, i: i64, j: i64, sea: f64) -> NodeRecord {
        let key = (face, i as u32, j as u32);
        if let Some(r) = DRIVER_MEMO.with(|m| {
            let m = m.borrow();
            if m.0 == self.id {
                m.1.get(&key).copied()
            } else {
                None
            }
        }) {
            return r;
        }
        let d = Self::node_dir(face, n, i, j);
        let h = self.node_h(face, n, i, j);
        let v = self.driver_vec(lr, &self.src, d, h, Vec3::new(0.0, 0.0, 0.0), sea);
        let tab = crate::local_relief::node_factors(&lr.table, &v);
        let r = (h - sea, tab);
        if r.0.is_finite() {
            DRIVER_MEMO.with(|m| {
                let mut m = m.borrow_mut();
                if m.0 != self.id || m.1.len() >= PIN_MEMO_CAP {
                    m.0 = self.id;
                    m.1.clear();
                }
                m.1.insert(key, r);
            });
        }
        r
    }

    /// SPIKE-166: the relief's inputs at `dir` with the drivers on the driver lattice (every `centre_drivers`-th layer cell centre of the point's face,
    /// bilinear between the four nodes around it; ADR 0138 point 7's fixed reads) and the slope the point's own: the bake's gradient `gvec` (m/rad)
    /// plus the layer change's from one stencil read; the weights are read from each node's table at the point's slope cosine.
    fn relief_point_centres(&self, lr: &crate::local_relief::LocalRelief, dir: Vec3, sea: f64, gvec: Vec3) -> crate::local_relief::PointIn {
        if lr.drivers_mode() {
            return self.relief_point_r2(lr, dir, sea, gvec);
        }
        let Some((layer, _)) = &self.layer else { unreachable!("the relief needs the layer") };
        let n = layer.cells() as f64;
        let k = (lr.file.centre_drivers as i64).max(1);
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let top = ((n as i64 - 1) / k) * k;
        let (x, y) = ((((s + 1.0) * 0.5 * n - 0.5) / k as f64).max(0.0), (((t + 1.0) * 0.5 * n - 0.5) / k as f64).max(0.0));
        let (xi, yi) = ((libm::floor(x) as i64 * k).min(top - k), (libm::floor(y) as i64 * k).min(top - k));
        let (fx, fy) = ((x - (xi / k) as f64).clamp(0.0, 1.0), (y - (yi / k) as f64).clamp(0.0, 1.0));
        // the point's slope
        let mut g = gvec * (1.0 / self.radius_m);
        match if crate::local_relief::prof() & 1 != 0 { Ok(Vec3::new(0.0, 0.0, 0.0)) } else { layer.change_gradient(dir) } {
            Ok(gl) => g = g + gl * (1.0 / self.radius_m),
            Err(e) => self.fail_text(&e),
        }
        let c = 1.0 / libm::sqrt(1.0 + g.dot(g));
        // the four nodes' records: this thread's last quad when the point lies in it (neighbouring vertices almost always do)
        let quad = match LAST_QUAD
            .with(|q| q.borrow().filter(|(id, f, a, b, _)| *id == self.id && *f == face.0 && *a == xi && *b == yi).map(|x| x.4))
        {
            Some(q) => q,
            None => {
                let q = [
                    self.node_drivers(lr, face.0, n, xi, yi, sea),
                    self.node_drivers(lr, face.0, n, xi + k, yi, sea),
                    self.node_drivers(lr, face.0, n, xi, yi + k, sea),
                    self.node_drivers(lr, face.0, n, xi + k, yi + k, sea),
                ];
                LAST_QUAD.with(|cq| *cq.borrow_mut() = Some((self.id, face.0, xi, yi, q)));
                q
            }
        };
        let mut hos = 0.0;
        let mut fac = crate::local_relief::Factors::default();
        for (qi, w) in [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy].into_iter().enumerate() {
            if w <= 0.0 {
                continue;
            }
            hos += w * quad[qi].0;
            fac.lerp_add(&quad[qi].1, w);
        }
        let rw = lr.weights_from_factors(&fac, c);
        let kk = self.radius_m * core::f64::consts::FRAC_PI_4;
        let (px, py) = (s * kk, t * kk);
        let turn = crate::local_relief::HEX_TURN_DEG.to_radians();
        let (cs, sn) = (libm::cos(turn), libm::sin(turn));
        crate::local_relief::PointIn {
            p: [dir.x * self.radius_m, dir.y * self.radius_m, dir.z * self.radius_m],
            d: dir,
            grad: [g.x, g.y, g.z],
            height_over_sea_m: hos,
            recipe_weights: rw,
            face: face.0,
            plane: [px * cs - py * sn, px * sn + py * cs],
        }
    }

    /// SPIKE-166 round 2: a driver node's height over the sea and recipe products (the stage drivers at the node: height, temperature, precipitation,
    /// rock hardness, the channels when present); memoised by this thread.
    fn node_drivers_r2(
        &self,
        lr: &crate::local_relief::LocalRelief,
        face: u8,
        n: f64,
        i: i64,
        j: i64,
        sea: f64,
    ) -> (f64, [f64; crate::local_relief::MAX_RECIPES]) {
        let key = (face, i as u32, j as u32);
        if let Some(r) = NODE2_MEMO.with(|m| {
            let m = m.borrow();
            if m.0 == self.id {
                m.1.get(&key).copied()
            } else {
                None
            }
        }) {
            return r;
        }
        let d = Self::node_dir(face, n, i, j);
        let h = self.node_h(face, n, i, j);
        let (t0, precip) = match read_direction(&crate::climate::SeaLevelLattice(&self.src), &TangentWarp, d) {
            Ok(s) => (f64::from(s.temperature_c), f64::from(s.precipitation_mm)),
            Err(er) => {
                self.fail(&er);
                (f64::NAN, f64::NAN)
            }
        };
        let hardness = lr.lithology.as_ref().map_or(0.5, |l| l.hardness(d));
        let (mut soil, mut moisture, mut fill, mut erosion) = (crate::drivers::NEUTRAL_SOIL_M, crate::drivers::NEUTRAL_MOISTURE, 0.0, 0.0);
        if let Some(ch) = &self.channels {
            let rd = |r: Result<Option<f32>, String>| r.ok().flatten().filter(|x| x.is_finite()).map(f64::from);
            if let Some(x) = rd(ch.deposited_depth_m(d)) {
                soil = x;
            }
            if let Some(m) = rd(ch.moisture(d)) {
                moisture = m;
            } else if let Some(a) = rd(ch.area_log2_cells(d)) {
                moisture = crate::drivers::wetness_of_area_log2(a);
            }
            if let Some(x) = rd(ch.fill_depth_m(d)) {
                fill = x;
            }
            if let Some(x) = rd(ch.erosion_depth_m(d)) {
                erosion = x;
            }
        }
        // `node_noise`: white noise a node in [0, 1) (the grid test's worst case: a driver that changes from node to node)
        let node_noise = crate::local_relief::unit(crate::local_relief::hash3(i, j, i64::from(face), 0x6e6f_6465));
        let nd = [0.0, 0.0, h - sea, t0 - crate::global::lapse_c(h), precip, hardness, soil, moisture, erosion, fill, node_noise];
        let r = (h - sea, lr.node_products(&nd));
        if r.0.is_finite() {
            NODE2_MEMO.with(|m| {
                let mut m = m.borrow_mut();
                if m.0 != self.id || m.1.len() >= PIN_MEMO_CAP {
                    m.0 = self.id;
                    m.1.clear();
                }
                m.1.insert(key, r);
            });
        }
        r
    }

    /// SPIKE-166 round 2: the relief's inputs at `dir` from the stage drivers (not the material weights: material stays downstream of the final
    /// surface). The node drivers are read through a noise-displaced point (displacement up to `node_jitter` node spacings, its amplitude varying
    /// with a second noise) with quadratic B-spline weights over 3 x 3 nodes (C1, no straight seam along a node row); the slope and the curvature
    /// are the point's own, of the pre-relief surface (the bake's gradient plus the layer change's gradient and Laplacian from one stencil).
    fn relief_point_r2(&self, lr: &crate::local_relief::LocalRelief, dir: Vec3, sea: f64, gvec: Vec3) -> crate::local_relief::PointIn {
        let Some((layer, _)) = &self.layer else { unreachable!("the relief needs the layer") };
        let n = layer.cells() as f64;
        let k = (lr.file.centre_drivers as i64).max(1);
        let kf = k as f64;
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let p = [dir.x * self.radius_m, dir.y * self.radius_m, dir.z * self.radius_m];
        // the displaced read point in node units
        let (mut x, mut y) = (((s + 1.0) * 0.5 * n - 0.5) / kf, ((t + 1.0) * 0.5 * n - 0.5) / kf);
        if lr.file.node_jitter > 0.0 {
            let cell_m = kf * self.radius_m * core::f64::consts::FRAC_PI_2 / n;
            let salt = (lr.seed as u32) ^ 0x6a69_7474;
            let amp = 0.5 + 0.5 * crate::local_relief::perlin_world(p, 1.7 * 2.0 * cell_m, 30, salt ^ 3).0;
            x += lr.file.node_jitter * amp * crate::local_relief::perlin_world(p, 2.0 * cell_m, 28, salt ^ 1).0 * 2.0;
            y += lr.file.node_jitter * amp * crate::local_relief::perlin_world(p, 2.0 * cell_m, 29, salt ^ 2).0 * 2.0;
        }
        let top = ((n as i64 - 1) / k) as f64;
        let (x, y) = (x.clamp(1.0, top - 1.0), y.clamp(1.0, top - 1.0));
        let (ic, jc) = (libm::round(x), libm::round(y));
        let (tx, ty) = (x - ic, y - jc);
        // quadratic B-spline (C1) by default; `node_interp = 0` the bilinear read for comparison
        let bspline = lr.file.node_interp > 0.0;
        let bs = |t: f64| {
            if bspline {
                [0.5 * (0.5 - t) * (0.5 - t), 0.75 - t * t, 0.5 * (0.5 + t) * (0.5 + t)]
            } else if t >= 0.0 {
                [0.0, 1.0 - t, t]
            } else {
                [-t, 1.0 + t, 0.0]
            }
        };
        let (wx, wy) = (bs(tx), bs(ty));
        let mut prod = [0.0; crate::local_relief::MAX_RECIPES];
        let mut hos = 0.0;
        // this thread's last 3 x 3 nodes (neighbouring vertices share them): the same records as reading the memo
        let (ici, jci) = (ic as i64, jc as i64);
        let nine = match LAST_NINE
            .with(|c| c.borrow().filter(|(id, f, a, b, _)| *id == self.id && *f == face.0 && *a == ici && *b == jci).map(|x| x.4))
        {
            Some(q) => q,
            None => {
                let mut q = [(0.0, [0.0; crate::local_relief::MAX_RECIPES]); 9];
                for (m, slot) in q.iter_mut().enumerate() {
                    let (a, b) = ((m % 3) as i64, (m / 3) as i64);
                    *slot = self.node_drivers_r2(lr, face.0, n, (ici + a - 1) * k, (jci + b - 1) * k, sea);
                }
                LAST_NINE.with(|c| *c.borrow_mut() = Some((self.id, face.0, ici, jci, q)));
                q
            }
        };
        for (b, wyb) in wy.iter().enumerate() {
            for (a, wxa) in wx.iter().enumerate() {
                let w = wxa * wyb;
                let rec = nine[b * 3 + a];
                hos += w * rec.0;
                for c in 0..crate::local_relief::MAX_RECIPES {
                    prod[c] += w * rec.1[c];
                }
            }
        }
        // the point's slope and curvature
        let mut g = gvec * (1.0 / self.radius_m);
        let mut lap = 0.0;
        if lr.file.driver_read > 0.0 {
            // E1 Stop A: GEN-231's `B_s + L_s`: the bake's B-spline gradient and Laplacian replace the C1 base's central difference
            match self.bspline_base(&self.src, dir) {
                Ok((_, gb, lb)) => {
                    g = gb * (1.0 / self.radius_m);
                    lap = lb / (self.radius_m * self.radius_m);
                }
                Err(e) => self.fail_text(&e),
            }
        }
        match if lr.file.slope_read > 0.0 { layer.change_gradient_lap_smoothed(dir) } else { layer.change_gradient_lap(dir) } {
            Ok((gl, l)) => {
                g = g + gl * (1.0 / self.radius_m);
                lap = l / (self.radius_m * self.radius_m);
            }
            Err(e) => self.fail_text(&e),
        }
        let sd = libm::atan(libm::sqrt(g.dot(g))).to_degrees();
        let rw = lr.point_weights(&prod, sd, lap);
        let kk = self.radius_m * core::f64::consts::FRAC_PI_4;
        let (px, py) = (s * kk, t * kk);
        let turn = crate::local_relief::HEX_TURN_DEG.to_radians();
        let (cs, sn) = (libm::cos(turn), libm::sin(turn));
        crate::local_relief::PointIn {
            p,
            d: dir,
            grad: [g.x, g.y, g.z],
            height_over_sea_m: hos,
            recipe_weights: rw,
            face: face.0,
            plane: [px * cs - py * sn, px * sn + py * cs],
        }
    }

    /// SPIKE-166: the unpinned local relief at `dir`.
    fn local_relief_at(
        &self,
        lr: &crate::local_relief::LocalRelief,
        src: &dyn LatticeSource,
        dir: Vec3,
        e: f64,
        sea: f64,
        gvec: Vec3,
    ) -> f64 {
        if crate::local_relief::prof() & 8 != 0 {
            return 0.0;
        }
        let pt = if lr.file.centre_drivers > 0.0 {
            self.relief_point_centres(lr, dir, sea, gvec)
        } else {
            self.relief_point(lr, src, dir, e, sea, gvec)
        };
        if crate::local_relief::prof() & 4 != 0 {
            return pt.height_over_sea_m * 1e-9;
        }
        let fall = |cell: f64, i: i64, j: i64| self.hex_fall(lr, pt.face, i, j, cell);
        lr.relief(&pt, &fall)
    }

    /// SPIKE-166: the point inputs at `dir` through the full source (the GPU twin's oracle cases), `None` without the relief or the layer.
    pub fn relief_inputs(&self, dir: Vec3) -> Option<crate::local_relief::PointIn> {
        let (Some(lr), Some((_, sea))) = (&self.local_relief, &self.layer) else { return None };
        let e = self.base_via_c(&self.src, dir, true);
        let gvec = self.gradient_vec_via_c(&self.src, dir, true);
        Some(self.relief_point(lr, &self.src, dir, e, *sea, gvec))
    }

    /// SPIKE-166 round 2: the probe's view of the drivers at `dir`: the pre-relief slope (degrees), curvature (1/m) and the recipe weights.
    pub fn relief_r2_debug(&self, dir: Vec3) -> Option<(f64, f64, Vec<f64>)> {
        let (Some(lr), Some((layer, sea))) = (&self.local_relief, &self.layer) else { return None };
        let gvec = self.gradient_vec_via_c(&self.src, dir, true);
        let pt = self.relief_point_r2(lr, dir, *sea, gvec);
        let lap = if lr.file.slope_read > 0.0 { layer.change_gradient_lap_smoothed(dir) } else { layer.change_gradient_lap(dir) }
            .map_or(f64::NAN, |(_, l)| l / (self.radius_m * self.radius_m));
        let lap = if lr.file.driver_read > 0.0 {
            lap + self.bspline_base(&self.src, dir).map_or(f64::NAN, |(_, _, l)| l / (self.radius_m * self.radius_m))
        } else {
            lap
        };
        Some((crate::local_relief::slope_deg(pt.grad), lap, pt.recipe_weights))
    }

    /// E1 step 0: the slope's parts at `dir` (m/m): the bake's gradient, the layer change's plain-read gradient and its smoothed-read gradient (x, y in
    /// the tangent plane as world vectors), and the bake's cells a face edge.
    pub fn bspline_slope(&self, dir: Vec3) -> Option<Vec3> {
        self.bspline_base(&self.src, dir).ok().map(|(_, g, _)| g * (1.0 / self.radius_m))
    }

    /// E1 step 0: the slope's parts at `dir` (m/m): see [`Self::bspline_slope`] for GEN-231's `B_s` gradient.
    pub fn slope_parts(&self, dir: Vec3) -> Option<(Vec3, Vec3, Vec3, u32)> {
        let (layer, _) = self.layer.as_ref()?;
        let g = self.gradient_vec_via_c(&self.src, dir, false) * (1.0 / self.radius_m);
        let p = layer.change_gradient_lap(dir).ok()?.0 * (1.0 / self.radius_m);
        let q = layer.change_gradient_lap_smoothed(dir).ok()?.0 * (1.0 / self.radius_m);
        Some((g, p, q, self.src.res()))
    }

    /// E1 step 0b: the layer change's plain read at `dir` (its stored value at a cell centre), NaN without the layer.
    pub fn layer_change_plain(&self, dir: Vec3) -> f64 {
        self.layer.as_ref().and_then(|(l, _)| l.change_at(dir).ok()).unwrap_or(f64::NAN)
    }

    /// SPIKE-166: the fall line the stamps read at a hex vertex (the GPU twin's per-vertex input).
    pub fn relief_fall(&self, face: u8, i: i64, j: i64, cell_m: f64) -> Option<[f64; 2]> {
        let lr = self.local_relief.as_ref()?;
        Some(self.hex_fall(lr, face, i, j, cell_m))
    }

    /// The height from the base elevation `e` and the detail term: the relief base, then the layer's change.
    fn compose(&self, dir: Vec3, e: f64, detail: f64) -> f64 {
        self.compose_with(dir, e, detail, false)
    }

    /// [`ErosionField::compose`], with the layer read plain where `plain_only` (no halo weight made).
    fn compose_with(&self, dir: Vec3, e: f64, detail: f64, plain_only: bool) -> f64 {
        let base = match &self.relief_channels {
            None => e + detail,
            // GEN-099: each term one read at the point.
            Some(r) => {
                let (k, m) = r.at(dir);
                m + k * (e - m) + k * detail
            }
        };
        match &self.layer {
            None => base,
            // GEN-112: the layer's change, faded at the coast, added after the relief base (not scaled by `k`). GEN-205: the plain read and the smoothed one, blended by the water halo's weight.
            Some((layer, sea)) => match layer.change_pair(dir) {
                Ok((plain, smoothed)) => {
                    let fade = crate::erosion_layer::coast_fade(e, *sea);
                    // the weight is made only where it can matter: where the fade is 0 (the sea) and where the two reads agree bit for bit (outside the layer's tiles, on flat ground) it does not
                    let change = if plain_only || !self.smooth_read || fade <= 0.0 || smoothed.to_bits() == plain.to_bits() {
                        plain
                    } else {
                        let w = self.halo_weight(dir);
                        if w >= 1.0 {
                            smoothed
                        } else if w <= 0.0 {
                            plain
                        } else {
                            plain + w * (smoothed - plain)
                        }
                    };
                    base + fade * change
                }
                Err(e) => {
                    self.fail_text(&e);
                    f64::NAN
                }
            },
        }
    }

    /// The weight of the smoothed read at `dir` (GEN-205). For tests.
    #[doc(hidden)]
    pub fn halo_weight_at(&self, dir: Vec3) -> f64 {
        self.halo_weight(dir)
    }

    /// The weight of the smoothed read at `dir` (GEN-205): the bilinear read of the halo's cell weights over the four cells around the point, cross-faded across a cube edge as the layer's read is (the
    /// own face 1, a neighbour `1 - smoothstep` of the distance to the edge, the sum normalised), so it is 0 at and beside water, 1 away from it, and continuous. NaN when a read fails (recorded).
    fn halo_weight(&self, dir: Vec3) -> f64 {
        let (Some(halo), Some((layer, _))) = (&self.halo, &self.layer) else { return 1.0 };
        let n = layer.cells() as i64;
        let nf = n as f64;
        // the weights of one face at `dir`, read on the plane of that face (a direction of a neighbouring face at the plane's continuation, clamped to the face's cells, as the layer's own read)
        let on_face = |face: planet_core::Face| -> f64 {
            let w = dir.dot(face.normal());
            let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
            let (s, t) = (plane(dir.dot(face.u_axis()) / w), plane(dir.dot(face.v_axis()) / w));
            let top = nf - 1.0;
            let (x, y) = (((s + 1.0) * 0.5 * nf - 0.5).clamp(0.0, top), ((t + 1.0) * 0.5 * nf - 0.5).clamp(0.0, top));
            let (i0, j0) = ((x as i64).min(n - 2), (y as i64).min(n - 2));
            let (fx, fy) = (x - i0 as f64, y - j0 as f64);
            // lerp form, so that four equal weights (all 1 away from water, all 0 beside it) give that weight exactly
            let (w00, w10) = (self.halo_cell(halo, face, n, i0, j0), self.halo_cell(halo, face, n, i0 + 1, j0));
            let (w01, w11) = (self.halo_cell(halo, face, n, i0, j0 + 1), self.halo_cell(halo, face, n, i0 + 1, j0 + 1));
            let (r0, r1) = (w00 + fx * (w10 - w00), w01 + fx * (w11 - w01));
            r0 + fy * (r1 - r0)
        };
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let own = on_face(face);
        let (x, y) = ((s + 1.0) * 0.5 * nf, (t + 1.0) * 0.5 * nf);
        let beyond = 1.0 + 2.0 / nf;
        let neighbour = |so: f64, to: f64| {
            planet_core::cube::direction_to_face(&TangentWarp, planet_core::cube::face_to_direction(&TangentWarp, face, so, to)).0
        };
        let blend = |dist: f64| {
            let u = (dist / crate::erosion_layer::EDGE_BLEND_CELLS).min(1.0);
            1.0 - u * u * (3.0 - 2.0 * u)
        };
        let (mut sum, mut total) = (own, 1.0);
        let (dx, dy) = (x.min(nf - x), y.min(nf - y));
        if dx < crate::erosion_layer::EDGE_BLEND_CELLS {
            let wb = blend(dx);
            sum += wb * on_face(neighbour(if x < nf - x { -beyond } else { beyond }, t));
            total += wb;
        }
        if dy < crate::erosion_layer::EDGE_BLEND_CELLS {
            let wb = blend(dy);
            sum += wb * on_face(neighbour(s, if y < nf - y { -beyond } else { beyond }));
            total += wb;
        }
        sum / total
    }

    /// The halo's weight of cell `(i, j)` of `face` (in range): from the block that holds it, made once and kept. NaN when the block could not be made (the error is the field's).
    fn halo_cell(&self, halo: &crate::water_halo::WaterHalo, face: planet_core::Face, n: i64, i: i64, j: i64) -> f64 {
        use crate::water_halo::BLOCK_CELLS;
        let (bi, bj) = (i.div_euclid(BLOCK_CELLS), j.div_euclid(BLOCK_CELLS));
        let key: HaloKey = (halo.id(), self.key_inputs(), face.0, bi as i32, bj as i32);
        let last = HALO_LAST.with(|c| c.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, b)| Arc::clone(b)));
        let made = match last {
            Some(b) => Some(b),
            None => {
                let made = halo.block(self.key_inputs(), face.0, bi as i32, bj as i32, &mut |ci, cj| {
                    if self.block_dry(halo, face, n, ci, cj) {
                        return Some(vec![1.0; (BLOCK_CELLS * BLOCK_CELLS) as usize]);
                    }
                    // a block whose eight neighbours lie in the face reads their wet flags from the memo (each block's own cells are tested once, not once for each of nine windows)
                    let blocks = n / BLOCK_CELLS;
                    if halo.core_memo() && n % BLOCK_CELLS == 0 && (1..blocks - 1).contains(&bi) && (1..blocks - 1).contains(&bj) {
                        let mut cores: Vec<Option<Arc<Vec<u8>>>> = Vec::with_capacity(9);
                        for dj in -1..=1i64 {
                            for di in -1..=1i64 {
                                let core = halo.wet_core(self.key_inputs(), face.0, (bi + di) as i32, (bj + dj) as i32, &mut || {
                                    self.halo_wet_core(halo, face, n, bi + di, bj + dj)
                                });
                                core.as_ref()?;
                                cores.push(core);
                            }
                        }
                        let wet_at = |a: i64, b: i64| -> Option<bool> {
                            let (cbi, cbj) = (a.div_euclid(BLOCK_CELLS) - bi + 1, b.div_euclid(BLOCK_CELLS) - bj + 1);
                            let core = cores[(cbj * 3 + cbi) as usize].as_ref()?;
                            Some(core[(b.rem_euclid(BLOCK_CELLS) * BLOCK_CELLS + a.rem_euclid(BLOCK_CELLS)) as usize] != 0)
                        };
                        return crate::water_halo::block_weights(ci, cj, &mut |a, b| wet_at(a, b));
                    }
                    // the probes of the block's cells (a corner is shared by four cells): the base and the faded plain change at a point, made once
                    let mut block = HaloBlock {
                        carves: std::collections::HashMap::new(),
                        probes: ProbeGrid::new(ci, cj, crate::water_halo::HALO_SEARCH_CELLS + 1),
                        exact: std::collections::HashMap::new(),
                        lake: self.halo_lake_window(halo, face, ci, cj, crate::water_halo::HALO_SEARCH_CELLS + 1),
                    };
                    crate::water_halo::block_weights(ci, cj, &mut |a, b| self.halo_wet(halo, face, n, a, b, &mut block))
                });
                if let Some(b) = &made {
                    HALO_LAST.with(|c| *c.borrow_mut() = Some((key, Arc::clone(b))));
                }
                made
            }
        };
        match made {
            Some(w) => f64::from(w[((j - bj * BLOCK_CELLS) * BLOCK_CELLS + (i - bi * BLOCK_CELLS)) as usize]),
            None => f64::NAN,
        }
    }

    /// The baked lakes' water and bowl flags over the cells the wet tests of the block starting at `(ci, cj)` read: the block, [`HALO_SEARCH_CELLS`] round it and one more ring for a rim (GEN-205: one read of
    /// each tile the window meets instead of ten locked lookups a cell). `None` without lakes or where the read fails: the wet test then reads the cells one by one.
    fn halo_lake_window(
        &self,
        halo: &crate::water_halo::WaterHalo,
        face: planet_core::Face,
        ci: i64,
        cj: i64,
        reach: i64,
    ) -> Option<LakeWindow> {
        use crate::water_halo::BLOCK_CELLS;
        let lakes = halo.lakes()?;
        let side = BLOCK_CELLS + 2 * reach;
        let (i0, j0) = (ci - reach, cj - reach);
        let flags = lakes.window_flags(face, i0, j0, side as usize, side as usize).ok()?;
        Some(LakeWindow { face, i0, j0, side, cells: lakes.cells() as i64, flags })
    }

    /// The wet flags of the cells of block `(bi, bj)` of `face` (`BLOCK_CELLS` rows of `BLOCK_CELLS`): the wet test of each cell, made with the block's own probes and one window of the baked lakes (the block and one
    /// ring). `None` where a test fails.
    fn halo_wet_core(&self, halo: &crate::water_halo::WaterHalo, face: planet_core::Face, n: i64, bi: i64, bj: i64) -> Option<Vec<u8>> {
        use crate::water_halo::BLOCK_CELLS;
        let (ci, cj) = (bi * BLOCK_CELLS, bj * BLOCK_CELLS);
        let mut block = HaloBlock {
            carves: std::collections::HashMap::new(),
            probes: ProbeGrid::new(ci, cj, 1),
            exact: std::collections::HashMap::new(),
            lake: self.halo_lake_window(halo, face, ci, cj, 1),
        };
        let mut flags = Vec::with_capacity((BLOCK_CELLS * BLOCK_CELLS) as usize);
        for b in 0..BLOCK_CELLS {
            for a in 0..BLOCK_CELLS {
                flags.push(u8::from(self.halo_wet(halo, face, n, ci + a, cj + b, &mut block)?));
            }
        }
        Some(flags)
    }

    /// The inputs of the field's key (GEN-205): the content, and what the halo and the plain read add ([`ErosionField::halo_key`]) where they are set.
    fn key_inputs(&self) -> u64 {
        if self.halo_key == 0 {
            self.inputs
        } else {
            hash_u64s(0x6861_6c6f, &[self.inputs, self.halo_key])
        }
    }

    /// The direction of the point `(u2, v2)` of `face`'s cell grid in half cells (a cell `i` has its centre at `2 i + 1` and its corners at `2 i` and `2 i + 2`), the face coordinate clamped to
    /// [`HALO_FACE_REACH`]: a cell beyond the face is read where its centre lies on the neighbouring face, and never past the cube mapping's pole on a face of a few cells.
    fn halo_point(face: planet_core::Face, n: i64, u2: i64, v2: i64) -> Vec3 {
        let nf = n as f64;
        let at = |u: i64| (u as f64 / nf - 1.0).clamp(-HALO_FACE_REACH, HALO_FACE_REACH);
        planet_core::cube::face_to_direction(&TangentWarp, face, at(u2), at(v2))
    }

    /// The base and the faded plain change at `dir` (a read of the base and one of the layer, no surface): what the wet test compares with the sea, with the base elevation and the relief factor. With the relief
    /// channels on the base is `m + k (e - m)` and `k` scales the detail, as `compose` takes them (GEN-099). `None` when a read fails (recorded as the field's error) or is not finite.
    fn halo_probe(&self, dir: Vec3) -> Option<Probe> {
        let (layer, sea) = self.layer.as_ref()?;
        // the thread's stencil cache: the probes of a block lie in a few lattice cells (the same bits as the plain read, GEN-107)
        let e0 = self.base_via_c(&self.src, dir, true);
        let change = match layer.change_at(dir) {
            Ok(c) => c,
            Err(e) => {
                self.fail_text(&e);
                return None;
            }
        };
        let (base, k) = match &self.relief_channels {
            None => (e0, 1.0),
            Some(r) => {
                let (k, m) = r.at(dir);
                (m + k * (e0 - m), k.max(1.0))
            }
        };
        let estimate = base + crate::erosion_layer::coast_fade(e0, *sea) * change;
        estimate.is_finite().then_some(Probe { estimate, e0, k })
    }

    /// The slope factor the field takes at the centre of the block `(bi, bj)` of `face` (ADR 0098: the bake's gradient over its stencil), from the memo of the halo or made and kept: 1 where the gradient cannot be read.
    fn halo_block_carve(&self, halo: &crate::water_halo::WaterHalo, face: planet_core::Face, n: i64, bi: i64, bj: i64) -> f64 {
        use crate::water_halo::BLOCK_CELLS;
        halo.block_carve(self.key_inputs(), face.0, bi as i32, bj as i32, &mut || {
            let centre = Self::halo_point(face, n, 2 * bi * BLOCK_CELLS + BLOCK_CELLS, 2 * bj * BLOCK_CELLS + BLOCK_CELLS);
            let g = self.gradient_via_c(&self.src, centre, true);
            if g.is_finite() {
                carve(g / self.radius_m)
            } else {
                1.0
            }
        })
    }

    /// Whether cell `(i, j)` of `face` is water for the halo (GEN-205): a lake of the baked mask at its centre (the mask is read at the cell's centre direction, whatever its own grid), or the lowest of the
    /// base and the faded plain change at the centre and the four corners at or under the sea plus the margin ([`HALO_WET_AMPLITUDES`]). `block` holds the blocks' slope factors and the points already read.
    /// `None` when a read fails.
    fn halo_wet(
        &self,
        halo: &crate::water_halo::WaterHalo,
        face: planet_core::Face,
        n: i64,
        i: i64,
        j: i64,
        block: &mut HaloBlock,
    ) -> Option<bool> {
        use crate::water_halo::BLOCK_CELLS;
        let (_, sea) = self.layer.as_ref()?;
        halo.count_wet_read();
        let centre = Self::halo_point(face, n, 2 * i + 1, 2 * j + 1);
        if let Some(lakes) = halo.lakes() {
            let m = lakes.cells() as i64;
            let (lf, s, t) = planet_core::cube::direction_to_face(&TangentWarp, centre);
            let cell = |u: f64| (((u + 1.0) * 0.5 * m as f64) as i64).clamp(0, m - 1);
            let (ci, cj) = (cell(s), cell(t));
            // wet: the cell is lake water, or a cell of a lake's bowl, or the rim of a bowl (a cell with a bowl cell among its 8 neighbours): the baked data the K7 floor of the rim lives in (GEN-206)
            // (the mask and the layer share their grid, `with_water_halo`); a source with no bowl answers the water for the bowl, so the rim is the shore ring
            match block.lake.as_ref().and_then(|w| w.get(lf, ci, cj)) {
                Some(f) => {
                    if f & crate::lake_water::FLAG_WATER != 0 {
                        return Some(true);
                    }
                }
                None => match lakes.lake_at(lf, ci, cj) {
                    Ok(Some(_)) => return Some(true),
                    Ok(None) => {}
                    Err(e) => {
                        self.fail(&e);
                        return None;
                    }
                },
            }
            for dj in -1..=1i64 {
                for di in -1..=1i64 {
                    // a neighbour beyond the edge of the face the cell's centre lies on is the cell of the next face its centre lies on, stepped in the cell's own frame (a rim cell across a cube edge or at a cube corner is wet too)
                    let (nf, ni, nj) = if (0..m).contains(&(ci + di)) && (0..m).contains(&(cj + dj)) {
                        (lf, ci + di, cj + dj)
                    } else {
                        let d = Self::halo_point(lf, m, 2 * (ci + di) + 1, 2 * (cj + dj) + 1);
                        let (f2, s2, t2) = planet_core::cube::direction_to_face(&TangentWarp, d);
                        (f2, cell(s2), cell(t2))
                    };
                    match block.lake.as_ref().and_then(|w| w.get(nf, ni, nj)) {
                        Some(f) => {
                            if f & crate::lake_water::FLAG_BOWL != 0 {
                                return Some(true);
                            }
                        }
                        None => match lakes.bowl_at(nf, ni, nj) {
                            Ok(Some(_)) => return Some(true),
                            Ok(None) => {}
                            Err(e) => {
                                self.fail(&e);
                                return None;
                            }
                        },
                    }
                }
            }
        }
        let own = (i.div_euclid(BLOCK_CELLS), j.div_euclid(BLOCK_CELLS));
        let block_carve = *block.carves.entry(own).or_insert_with(|| self.halo_block_carve(halo, face, n, own.0, own.1));
        let probes = &mut block.probes;
        let mut probe =
            |u2: i64, v2: i64| -> Option<Probe> { probes.get_or_make(u2, v2, &mut || self.halo_probe(Self::halo_point(face, n, u2, v2))) };
        let c = probe(2 * i + 1, 2 * j + 1)?;
        let (mut lo, mut elo, mut ehi) = (c.estimate, c.e0, c.e0);
        for (du, dv) in [(0, 0), (2, 0), (0, 2), (2, 2)] {
            let p = probe(2 * i + du, 2 * j + dv)?;
            lo = lo.min(p.estimate);
            elo = elo.min(p.e0);
            ehi = ehi.max(p.e0);
        }
        let cell_m = self.radius_m * core::f64::consts::FRAC_PI_2 / n as f64;
        let slope_factor = carve((ehi - elo) / cell_m).max(block_carve);
        let lifted = fine_carve(slope_factor, self.landform().at(centre));
        let margin = HALO_WET_AMPLITUDES * c.k * pinned_detail_down_share() * amplitude_m(ehi + (ehi - elo), lifted);
        if lo > *sea + margin {
            return Some(false);
        }
        // the estimate cannot rule the cell out: the second test reads the ground itself (GEN-205): the plain surface at the five points, which is the estimate at the centre (the pinned detail is 0 at a
        // layer cell centre) and the estimate plus the pinned detail at a corner, read only where the corner's estimate lies within the margin
        let slack = HALO_EXACT_SLACK * margin;
        // the surface at the centre is the estimate where the layer reads the cell centre alone; within the cross-fade of a cube edge the pinned detail is not 0 there, and the surface is read
        let centre_surface = if i < 3 || j < 3 || i >= n - 3 || j >= n - 3 {
            *block
                .exact
                .entry((2 * i + 1, 2 * j + 1))
                .or_insert_with(|| self.plain_surface_at(Self::halo_point(face, n, 2 * i + 1, 2 * j + 1)))
        } else {
            c.estimate
        };
        if !centre_surface.is_finite() {
            return None;
        }
        if centre_surface <= *sea + slack {
            return Some(true);
        }
        for (du, dv) in [(0, 0), (2, 0), (0, 2), (2, 2)] {
            let (u2, v2) = (2 * i + du, 2 * j + dv);
            let p = probe(u2, v2)?;
            if p.estimate > *sea + margin {
                continue;
            }
            let surface = *block.exact.entry((u2, v2)).or_insert_with(|| self.plain_surface_at(Self::halo_point(face, n, u2, v2)));
            if !surface.is_finite() {
                return None;
            }
            if surface <= *sea + slack {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Whether the block of cells whose first cell is `(i0, j0)`, with the window the halo searches (and a cell more for the corners the wet test probes), certainly holds no water: the window lies inside
    /// the face, the lake mask has no lake in it, and the lowest the base and the layer's change can be over a cap round it stands above the sea by more than the largest margin of the blocks the window
    /// can have there (at the steepest slope factor). A cold block with this certificate costs one bounds query, not the window's reads; it weighs 1 at every cell (GEN-205).
    fn block_dry(&self, halo: &crate::water_halo::WaterHalo, face: planet_core::Face, n: i64, i0: i64, j0: i64) -> bool {
        use crate::water_halo::{BLOCK_CELLS, HALO_SEARCH_CELLS};
        let Some((layer, sea)) = &self.layer else { return false };
        let reach = HALO_SEARCH_CELLS + 1;
        let (wi0, wj0, wi1, wj1) = (i0 - reach, j0 - reach, i0 + BLOCK_CELLS - 1 + reach, j0 + BLOCK_CELLS - 1 + reach);
        if wi0 < 0 || wj0 < 0 || wi1 >= n || wj1 >= n {
            return false;
        }
        if let Some(lakes) = halo.lakes() {
            // the lake grid is regular in the same face coordinates: the cells that cover the window, one more on each side
            let m = lakes.cells() as i64;
            let cover = |a: i64, b: i64| (a * m / n - 1, (b + 1) * m / n + 1);
            let (li0, li1) = cover(wi0, wi1);
            let (lj0, lj1) = cover(wj0, wj1);
            if !lakes.lake_free_box(face, li0, lj0, li1, lj1) {
                return false;
            }
        }
        let half = 0.5 * BLOCK_CELLS as f64;
        let centre = Self::halo_point(face, n, 2 * i0 + BLOCK_CELLS, 2 * j0 + BLOCK_CELLS);
        // the window's half diagonal, with 1.5 for the cube mapping's stretch of a cell
        let cells = (half + reach as f64 + 1.0) * core::f64::consts::SQRT_2;
        let radius = 1.5 * cells * core::f64::consts::FRAC_PI_2 / n as f64;
        // the base's range over the cap alone (no error is recorded for a read the per-cell path would not make: the block is then made in full)
        let Ok(Some(base)) = scan_base(&self.src, centre, radius, self.c1) else { return false };
        let (blo, bhi) = (base.lo, base.hi);
        let lo = match &self.relief_channels {
            None => blo,
            Some(r) => {
                let [klo, khi, mlo, mhi] = r.range_over_cap(centre, radius);
                let rise = [klo * (blo - mhi), klo * (bhi - mlo), khi * (blo - mhi), khi * (bhi - mlo)];
                mlo + rise.iter().cloned().fold(f64::INFINITY, f64::min)
            }
        };
        let (clo, chi) = match layer.range_over_cap(centre, radius) {
            Ok(Some(r)) => r,
            Ok(None) => layer.global_range(),
            Err(_) => return false,
        };
        let (flo, fhi) = (crate::erosion_layer::coast_fade(blo, *sea), crate::erosion_layer::coast_fade(bhi, *sea));
        let change_lo = [flo * clo, flo * chi, fhi * clo, fhi * chi].iter().cloned().fold(f64::INFINITY, f64::min);
        // the largest margin a cell of the window can have: the amplitude at the highest base a cell and its neighbours' centres can have, at the steepest slope factor
        let k_hi = self.relief_channels.as_ref().map_or(1.0, |r| r.range_over_cap(centre, radius)[1].max(1.0));
        let margin_max = HALO_WET_AMPLITUDES * k_hi * pinned_detail_down_share() * amplitude_m(bhi + (bhi - blo), 1.0);
        lo.is_finite() && change_lo.is_finite() && lo + change_lo > *sea + margin_max
    }
}

/// What the wet tests of one block share: the slope factors of the blocks its window touches and the points already read (a corner is shared by four cells).
struct HaloBlock {
    carves: std::collections::HashMap<(i64, i64), f64>,
    probes: ProbeGrid,
    /// The plain surface at the corners the second wet test read (GEN-205), made once a corner (four cells share it).
    exact: std::collections::HashMap<(i64, i64), f64>,
    /// The baked lakes' flags over the block's window, read once for the block (`None`: no lakes, or the read failed and the cells are read one by one, which fails where they would).
    lake: Option<LakeWindow>,
}

/// The probes of a block's wet tests by their half-cell coordinates: a dense array over the half-cell square the block's window can read (the cells of the block and `reach` round it, their corners), the points
/// beyond it in a map (the two callers' probes all lie inside the square, a block at a face edge included: the keys are the unclamped half-cell coordinates, so the map is a guard for a caller that reads farther).
/// A point is made once; the answer is the same as the map's it replaces.
struct ProbeGrid {
    u0: i64,
    v0: i64,
    side: i64,
    cells: Vec<Option<Option<Probe>>>,
    outside: std::collections::HashMap<(i64, i64), Option<Probe>>,
}

impl ProbeGrid {
    /// The grid for the block whose first cell is `(ci, cj)` and the cells `reach` round it.
    fn new(ci: i64, cj: i64, reach: i64) -> ProbeGrid {
        use crate::water_halo::BLOCK_CELLS;
        let side = 2 * (BLOCK_CELLS + 2 * reach) + 1;
        ProbeGrid {
            u0: 2 * (ci - reach),
            v0: 2 * (cj - reach),
            side,
            cells: vec![None; (side * side) as usize],
            outside: std::collections::HashMap::new(),
        }
    }

    fn get_or_make(&mut self, u2: i64, v2: i64, make: &mut dyn FnMut() -> Option<Probe>) -> Option<Probe> {
        let (a, b) = (u2 - self.u0, v2 - self.v0);
        if (0..self.side).contains(&a) && (0..self.side).contains(&b) {
            let slot = &mut self.cells[(b * self.side + a) as usize];
            return *slot.get_or_insert_with(make);
        }
        *self.outside.entry((u2, v2)).or_insert_with(make)
    }
}

/// The water and bowl flags of a square of cells of one face ([`crate::lake_water::LakeMaskSource::window_flags`]).
struct LakeWindow {
    face: planet_core::Face,
    i0: i64,
    j0: i64,
    side: i64,
    /// The cells of the lake grid on a face edge: a cell outside the face is not in the window.
    cells: i64,
    flags: Vec<u8>,
}

impl LakeWindow {
    /// The flags of cell `(i, j)` of `face`, `None` where the window does not hold it (another face, beyond the face's edge).
    fn get(&self, face: planet_core::Face, i: i64, j: i64) -> Option<u8> {
        let inside = |a: i64, a0: i64| (a0..a0 + self.side).contains(&a) && (0..self.cells).contains(&a);
        (face == self.face && inside(i, self.i0) && inside(j, self.j0))
            .then(|| self.flags[((j - self.j0) * self.side + (i - self.i0)) as usize])
    }
}

/// A point the wet test reads: the base and the faded plain change there, the base elevation and the relief factor.
#[derive(Clone, Copy)]
struct Probe {
    estimate: f64,
    e0: f64,
    k: f64,
}

impl HeightField for ErosionField<'_> {
    fn height(&self, dir: Vec3) -> f64 {
        self.height_via(&self.src, dir)
    }

    /// The lattice cells of the whole batch are read once, grouped by bake block (GEN-020): the same values, in the caller's order.
    fn heights_until(&self, dirs: &[Vec3], stop: &dyn Fn() -> bool) -> Vec<f64> {
        let footprint = |g: &dyn LatticeSource, d: Vec3| self.gather_footprint(g, d);
        crate::global::eval_gathered(&self.src, dirs, stop, &footprint, Some(self.gather_reach()), &|s, d| self.height_via_c(s, d, true))
    }

    /// [`HeightField::heights_until`] with the distinct blocks of the batch read on `threads` threads (GEN-020, LOD-009).
    fn heights_threaded_until(&self, dirs: &[Vec3], stop: &(dyn Fn() -> bool + Sync), par: &dyn planet_core::par::Par) -> Vec<f64> {
        let footprint = |g: &dyn LatticeSource, d: Vec3| self.gather_footprint(g, d);
        crate::global::eval_gathered_threads(&self.src, dirs, stop, par, &footprint, Some(self.gather_reach()), &|s, d| {
            self.height_via_c(s, d, true)
        })
    }

    /// The climate of the tile from the bake with the integer reader, as the terrain field (GEN-021); a failed read is recorded like a
    /// height's and gives the zero texture.
    fn climate(&self, _map: &dyn planet_core::cube::FaceMapping, id: planet_core::TileId) -> crate::climate::ClimateTexture {
        match crate::climate::climate_tile(&self.src, id) {
            Ok(c) => c,
            Err(e) => {
                self.fail(&e);
                crate::climate::ClimateTexture::default()
            }
        }
    }

    fn climate_version_word(&self) -> u64 {
        // The turned lattices of the creases (GEN-140) enter the word only while they are on.
        crate::height::turned_noise_word(match &self.channels {
            Some(c) => planet_core::hash::mix64(crate::climate::climate_version_word() ^ crate::drivers::channel_word(c.identity())),
            None => crate::climate::climate_version_word(),
        })
    }

    fn driver_channels(&self, dirs: &[Vec3]) -> Option<Vec<crate::drivers::ChannelSample>> {
        let src = self.channels.as_ref()?;
        // A failed read is recorded like a height's and leaves the texel without a channel (the neutral value).
        let ok = |r: Result<Option<f32>, String>| match r {
            Ok(v) => v,
            Err(e) => {
                self.fail_text(&e);
                None
            }
        };
        Some(
            dirs.iter()
                .map(|&d| crate::drivers::ChannelSample {
                    soil_m: ok(src.deposited_depth_m(d)),
                    area_log2_cells: ok(src.area_log2_cells(d)),
                    moisture: ok(src.moisture(d)),
                    fill_m: ok(src.fill_depth_m(d)),
                    erosion_m: ok(src.erosion_depth_m(d)),
                })
                .collect(),
        )
    }

    /// The heights and the climate of a tile in one gather: the cells of both are read once, grouped by bake block (GEN-020), so a
    /// tile decodes each block it touches once however small the cache.
    fn heights_and_climate(
        &self,
        _map: &dyn planet_core::cube::FaceMapping,
        id: planet_core::TileId,
        dirs: &[Vec3],
        stop: &dyn Fn() -> bool,
    ) -> (Vec<f64>, crate::climate::ClimateTexture) {
        let footprint = |g: &dyn LatticeSource, d: Vec3| self.gather_footprint(g, d);
        let climate = |s: &dyn LatticeSource| match crate::climate::climate_tile_direct(s, id) {
            Ok(c) => c,
            Err(e) => {
                self.fail(&e);
                crate::climate::ClimateTexture::default()
            }
        };
        crate::global::eval_gathered_with(
            &self.src,
            dirs,
            stop,
            &footprint,
            Some(self.gather_reach()),
            &|s, d| self.height_via_c(s, d, true),
            &climate,
        )
    }

    fn seed(&self) -> u64 {
        self.seed
    }

    fn implementation_id(&self) -> &'static str {
        match (self.relief_channels.is_some(), self.c1) {
            (false, true) if self.layer.is_some() => EROSION_C1_LAYER_ONLY_IMPLEMENTATION_ID,
            (false, false) if self.layer.is_some() => EROSION_LAYER_ONLY_IMPLEMENTATION_ID,
            (false, true) if self.crease_band.is_some() => EROSION_C1_BAND_ONLY_IMPLEMENTATION_ID,
            (false, false) if self.crease_band.is_some() => EROSION_BAND_ONLY_IMPLEMENTATION_ID,
            (true, true) if self.layer.is_some() => EROSION_C1_LAYER_IMPLEMENTATION_ID,
            (true, false) if self.layer.is_some() => EROSION_LAYER_IMPLEMENTATION_ID,
            (true, true) if self.crease_band.is_some() => EROSION_C1_BAND_IMPLEMENTATION_ID,
            (true, false) if self.crease_band.is_some() => EROSION_BAND_IMPLEMENTATION_ID,
            (true, true) => EROSION_C1_RELIEF_IMPLEMENTATION_ID,
            (true, false) => EROSION_RELIEF_IMPLEMENTATION_ID,
            (false, true) => EROSION_C1_IMPLEMENTATION_ID,
            (false, false) => EROSION_IMPLEMENTATION_ID,
        }
    }

    fn version(&self) -> u32 {
        if self.c1 {
            EROSION_C1_VERSION
        } else {
            EROSION_VERSION
        }
    }

    fn max_abs_height_m(&self) -> f64 {
        self.max_abs_height()
    }

    fn inputs_hash(&self) -> u64 {
        self.key_inputs()
    }

    fn read_records(&self) -> Vec<ReadRecord> {
        self.records.clone()
    }

    fn body(&self) -> BodyId {
        self.body
    }

    fn source_key(&self) -> Option<[u8; 16]> {
        Some(self.bake_key)
    }

    /// The bounds of nested caps nest (LOD-012; `tests/bounds_monotone.rs`): the scan range, the slope and amplitude intervals and the noise
    /// bounds are each monotone in the cap, and a cap too wide takes the global range, which contains every other.
    fn bounds_monotone(&self) -> bool {
        true
    }

    /// Bounds over a cap (GEN-017). The bake's range over the cap is the terrain field's. The slope at a cap point differs
    /// from the slope at the centre by at most `delta_g` (below), so the slope factor lies in an interval, the amplitude in
    /// another (it grows with the elevation and the slope factor), the crease sum in a third (from the per-octave noise
    /// bounds), and the detail is the product of the last two. A cap too wide for the scan takes the global range. With the relief channels on, the base is `m + k (e - m) + k detail`
    /// over the intervals of the four terms (the range of the channels over the cap from [`crate::relief_lattice::ReliefLattice::range_over_cap`]).
    fn height_bounds(&self, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        let global = (-self.max_abs_height(), self.max_abs_height());
        let Some(ctx) = self.detail_context(centre, angular_radius) else {
            return global;
        };
        let (blo, bhi) = (ctx.blo, ctx.bhi);
        let (dlo, dhi) = self.detail_over(&ctx, centre, angular_radius);
        // GEN-187: where the layer is read the detail is pinned: the detail at the point minus its interpolant from the layer's cell centres around it, which lie within
        // `PIN_REACH_CELLS` cells of the point; the interpolant is a convex combination of the detail over the cap widened by that reach.
        let (dlo, dhi) = match &self.layer {
            None => (dlo, dhi),
            Some((layer, _)) => {
                let reach = PIN_REACH_CELLS * core::f64::consts::FRAC_PI_2 / layer.cells() as f64;
                let (wlo, whi) = match self.base_and_detail_range(centre, (angular_radius + reach) * (1.0 + 1e-9)) {
                    Some((_, _, wlo, whi)) => (wlo, whi),
                    None => (-DETAIL_DOWN_M, 0.25 * AMPLITUDE_MAX_M),
                };
                // A small cap well inside a face: the interpolant is the bilinear blend of the detail at the cell centres around the cap, so it lies between the values at the centres
                // themselves (their details are read, not bounded over a cap widened by the reach), and within a cell between the blend's values at the corners of the cap's box.
                let (ilo, ihi) =
                    self.pin_interpolant_range(layer, centre, angular_radius).map_or((wlo, whi), |(a, b)| (a.max(wlo), b.min(whi)));
                let (plo, phi) = (dlo - ihi, dhi - ilo);
                // The detail and its interpolant vary together over a cap: bounded one square of a fixed grid at a time (the detail's noise over the square, the interpolant at its corners) the
                // pinned term's range is far narrower than the two ranges over the whole cap; every grid the cap's box is narrow enough for is taken, and the narrowest range wins.
                match self.pinned_range_by_squares(layer, &ctx, centre, angular_radius) {
                    Some((slo, shi)) => (plo.max(slo), phi.min(shi)),
                    None => (plo, phi),
                }
            }
        };
        let pad = |x: f64| 1e-6 + x.abs() * 1.2e-7;
        let (l, h) = match &self.relief_channels {
            None => (blo + dlo, bhi + dhi),
            // `m + k (e - m) + k detail` over the intervals of `e`, `m`, `k` and the detail: the products of intervals (GEN-099, GEN-102).
            Some(r) => {
                let [klo, khi, mlo, mhi] = r.range_over_cap(centre, angular_radius);
                let product = |alo: f64, ahi: f64, blo_: f64, bhi_: f64| {
                    let p = [alo * blo_, alo * bhi_, ahi * blo_, ahi * bhi_];
                    (p.iter().cloned().fold(f64::INFINITY, f64::min), p.iter().cloned().fold(f64::NEG_INFINITY, f64::max))
                };
                let (rise_lo, rise_hi) = product(klo, khi, blo - mhi, bhi - mlo);
                let (det_lo, det_hi) = product(klo, khi, dlo, dhi);
                (mlo + rise_lo + det_lo, mhi + rise_hi + det_hi)
            }
        };
        // GEN-102, GEN-112: the layer's change over the cap (from its pyramid, or the global range for a cap too wide) times the fade over the cap's base interval.
        let (l, h) = match &self.layer {
            None => (l, h),
            Some((layer, sea)) => {
                let (clo, chi) = match layer.range_over_cap(centre, angular_radius) {
                    Ok(Some(r)) => r,
                    Ok(None) => layer.global_range(),
                    Err(e) => {
                        self.fail_text(&e);
                        return global;
                    }
                };
                // A small cap well inside a face: the cells it reads and the read's slope bound the change tighter than the pyramid's nodes (LOD-008 height bounds, TEST-184).
                let (clo, chi) = match layer.tight_range_over_cap(centre, angular_radius) {
                    Ok(Some((a, b))) if a <= b => (a.max(clo), b.min(chi)),
                    Ok(_) => (clo, chi),
                    Err(e) => {
                        self.fail_text(&e);
                        return global;
                    }
                };
                let (flo, fhi) = (crate::erosion_layer::coast_fade(blo, *sea), crate::erosion_layer::coast_fade(bhi, *sea));
                let p = [flo * clo, flo * chi, fhi * clo, fhi * chi];
                (l + p.iter().cloned().fold(f64::INFINITY, f64::min), h + p.iter().cloned().fold(f64::NEG_INFINITY, f64::max))
            }
        };
        ((l - pad(l)).max(global.0), (h + pad(h)).min(global.1))
    }
}

/// The grid spacings, in layer cells, of [`ErosionField::pinned_range_by_squares`].
const PIECE_SPACINGS: [f64; 5] = [1.0 / 8.0, 1.0 / 16.0, 1.0 / 32.0, 1.0 / 64.0, 1.0 / 128.0];

/// The intervals of a cap's detail that every part of the cap shares ([`ErosionField::detail_context`]).
#[derive(Clone, Copy)]
struct DetailContext {
    blo: f64,
    bhi: f64,
    a_lo: f64,
    a_hi: f64,
    fa_lo: f64,
    fa_hi: f64,
}

impl ErosionField<'_> {
    /// The range of the pinned term's interpolant over a cap (GEN-187) from the detail read at the cell centres around it, or `None` where the cap is not small and well inside a face
    /// or a centre's read failed (the caller takes the range over the cap widened by the reach). The interpolant at a point is the bilinear blend of four centres' details: within one cell it takes
    /// its extremes over a box at the box's corners, over a few cells it lies between the least and greatest centre.
    fn pin_interpolant_range(&self, layer: &crate::erosion_layer::ErosionLayer, centre: Vec3, angular_radius: f64) -> Option<(f64, f64)> {
        let st = layer.cap_hull(centre, angular_radius)?;
        let mut vals = Vec::with_capacity(st.centres.len());
        for (cell, dir) in &st.centres {
            let v = self.centre_detail(&self.src, *dir, *cell, true);
            if !v.is_finite() {
                return None;
            }
            vals.push(v);
        }
        let (vmin, vmax) = vals.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
        // The weights of a point within 1e-9 cells of a centre are snapped to it (`CENTRE_SNAP_CELLS`), and the sum and the blend round: a margin of a part in 1e6 of the spread.
        let pad = 1e-9 + 1e-6 * (vmax - vmin);
        let (lo, hi) = match st.corners {
            Some(corners) => corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), w| {
                let i: f64 = w.iter().zip(&vals).map(|(w, v)| w * v).sum();
                (a.min(i), b.max(i))
            }),
            None => (vmin, vmax),
        };
        Some((lo - pad, hi + pad))
    }

    /// The range of the pinned term (the detail minus its interpolant, GEN-187) over a cap whose box meets at most 2 x 2 cells of the interpolant and a few squares of a grid of fixed squares (the
    /// multiples of 1/8, 1/16, 1/32, 1/64 and 1/128 cell, `ErosionLayer::cap_pieces`), or `None`. A square's range is the detail's range over the cap that holds it (the cap's own amplitude intervals, the
    /// noise bounds over the square's cap) less the interpolant's range over the square (its extremes at the corners); the range over the cap is the union over the squares, and the ranges of the
    /// grids the cap is narrow enough for intersect. Each grid's range is monotone in the cap (the squares and the amplitude intervals only grow), so the intersection nests (LOD-012).
    fn pinned_range_by_squares(
        &self,
        layer: &crate::erosion_layer::ErosionLayer,
        ctx: &DetailContext,
        centre: Vec3,
        angular_radius: f64,
    ) -> Option<(f64, f64)> {
        let mut out: Option<(f64, f64)> = None;
        let mut vals: Option<(Vec<f64>, f64)> = None;
        for spacing in PIECE_SPACINGS {
            let Some((pieces, stencil)) = layer.cap_pieces(centre, angular_radius, spacing) else { continue };
            if vals.is_none() {
                let mut v = Vec::with_capacity(stencil.centres.len());
                for (cell, dir) in &stencil.centres {
                    let d = self.centre_detail(&self.src, *dir, *cell, true);
                    if !d.is_finite() {
                        return None;
                    }
                    v.push(d);
                }
                let (vmin, vmax) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
                // The weights snap to a centre within 1e-9 cells and the blend rounds: a margin of a part in 1e6 of the spread, as the interpolant's range over the cap takes.
                vals = Some((v, 1e-9 + 1e-6 * (vmax - vmin)));
            }
            let (v, pad) = vals.as_ref().expect("the centres' details");
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for piece in &pieces {
                let (dlo, dhi) = self.detail_over(ctx, piece.centre, piece.radius);
                // a range that is not a number is no range: `min` and `max` would drop it from the union
                if !(dlo.is_finite() && dhi.is_finite()) {
                    return None;
                }
                let (mut ilo, mut ihi) = (f64::INFINITY, f64::NEG_INFINITY);
                for w in &piece.corners {
                    let i: f64 = w.iter().zip(v).map(|(w, x)| w * x).sum();
                    ilo = ilo.min(i);
                    ihi = ihi.max(i);
                }
                lo = lo.min(dlo - (ihi + pad));
                hi = hi.max(dhi - (ilo - pad));
            }
            out = Some(match out {
                Some((a, b)) => (a.max(lo), b.min(hi)),
                None => (lo, hi),
            });
        }
        out
    }

    /// The base range `(blo, bhi)` over a cap and the range `(dlo, dhi)` of the unpinned detail term over it (the parts of [`HeightField::height_bounds`] before the relief channels and the
    /// layer), or `None` where the cap takes the global range (a cap too wide for the scan, or a read error, recorded).
    fn base_and_detail_range(&self, centre: Vec3, angular_radius: f64) -> Option<(f64, f64, f64, f64)> {
        let ctx = self.detail_context(centre, angular_radius)?;
        let (dlo, dhi) = self.detail_over(&ctx, centre, angular_radius);
        Some((ctx.blo, ctx.bhi, dlo, dhi))
    }

    /// What the detail's range over a cap takes from the cap as a whole: the base interval and the amplitude intervals (the slope's, the landform's), which any part of the cap shares.
    fn detail_context(&self, centre: Vec3, angular_radius: f64) -> Option<DetailContext> {
        let base = match scan_base(&self.src, centre, angular_radius, self.c1) {
            Ok(Some(s)) => s,
            Ok(None) => return None,
            Err(e) => {
                self.fail(&e);
                return None;
            }
        };
        let (blo, bhi) = (base.lo, base.hi);
        let delta = self.delta();
        // The slope interval. A stencil point of a cap point lies within `K r` of the stencil point of the centre (the map
        // `x -> normalise(x + delta t(x))` is `K`-Lipschitz), and both within `r + delta` of the centre, where the bake is
        // `lip`-Lipschitz in metres per radian (`res (du + dv)`: a lattice step per cell, `res / 2` cells per face
        // coordinate, at most 2 face coordinates per radian: ADR 0028 point 3).
        let k = (1.0 + 2.0 * delta) / (1.0 - delta);
        let (carve_lo, carve_hi) = if delta < 0.4 {
            match scan_base(&self.src, centre, (angular_radius + delta) * (1.0 + 1e-9), self.c1) {
                Ok(Some(wide)) => {
                    let lip = f64::from(self.src.res()) * (wide.max_du + wide.max_dv);
                    let g_centre = self.gradient_via_c(&self.src, centre, true);
                    if g_centre.is_nan() {
                        return None;
                    }
                    // The 2.5 (the exact worst case of the sum is 2.45) also absorbs the gap between chord and arc at a very fine
                    // bake: do not tighten it without redoing that argument.
                    // Sum over the three axes of |t| <= 2.5; |t(d) - t(c)| <= 2 |d - c|; one f32 rounding of the bake
                    // (2.4e-7 of the largest elevation) in each of the four values a difference of two stencils spans.
                    let round = 2.0 * 2.4e-7 * MAX_ELEVATION_M.max(-MIN_ELEVATION_M) * self.relief;
                    let spread = (2.5 * lip * k * angular_radius * (1.0 / delta + 2.0) + 5.0 * round / delta) * (1.0 + 1e-9) + 1e-6;
                    let steepest = 2.5 * lip * k + 5.0 * round / delta;
                    let lo = (g_centre - spread).max(0.0);
                    let hi = (g_centre + spread).min(steepest.max(g_centre));
                    (carve(lo / self.radius_m), carve(hi / self.radius_m))
                }
                Ok(None) => (carve(0.0), 1.0),
                Err(e) => {
                    self.fail(&e);
                    return None;
                }
            }
        } else {
            (carve(0.0), 1.0)
        };
        // The landform over the cap: the range of the lattice cells it touches (GEN-062).
        let (l_lo, l_hi) = self.landform().bounds(centre, angular_radius);
        let (f_lo, f_hi) = (fine_carve(carve_lo, l_lo), fine_carve(carve_hi, l_hi));
        let (a_lo, a_hi) = (amplitude_m(blo, carve_lo), amplitude_m(bhi, carve_hi));
        let (fa_lo, fa_hi) = (amplitude_m(blo, f_lo), amplitude_m(bhi, f_hi));
        Some(DetailContext { blo, bhi, a_lo, a_hi, fa_lo, fa_hi })
    }

    /// The range of the unpinned detail over a part of the cap (a cap `(centre, angular_radius)` inside the context's): the context's intervals times the noise bounds over the part.
    fn detail_over(&self, ctx: &DetailContext, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        let DetailContext { blo, bhi, a_lo, a_hi, fa_lo, fa_hi } = *ctx;
        // The two parts of the crease sum, each from its octaves' noise bounds (over the band's octaves and weights when the band applies).
        let turned = turned_noise();
        let crease_bounds = |weights: Option<&[f64; OCTAVES as usize]>| {
            let (mut clo_sum, mut chi_sum, mut flo_sum, mut fhi_sum, mut amp, mut norm, mut freq) =
                (0.0, 0.0, 0.0, 0.0, 1.0, 0.0, BASE_FREQUENCY);
            for o in 0..OCTAVES {
                let w = weights.map_or(1.0, |w| w[o as usize]);
                if w != 0.0 {
                    let (nlo, nhi) = layer_noise_bounds_t(turned, self.seed, LAYER_CREASE, o, centre, angular_radius, freq);
                    let (clo, chi) = crease_range(nlo.max(-1.0), nhi.min(1.0));
                    if o < CREASE_SPLIT {
                        clo_sum += w * amp * clo;
                        chi_sum += w * amp * chi;
                    } else {
                        flo_sum += w * amp * clo;
                        fhi_sum += w * amp * chi;
                    }
                }
                norm += amp;
                amp *= PERSISTENCE;
                freq *= 2.0;
            }
            ((clo_sum / norm - 1e-9, chi_sum / norm + 1e-9), (flo_sum / norm - 1e-9, fhi_sum / norm + 1e-9))
        };
        let part = |amp_lo: f64, amp_hi: f64, lo: f64, hi: f64| {
            (if lo >= 0.0 { amp_lo * lo } else { amp_hi * lo }, if hi >= 0.0 { amp_hi * hi } else { amp_lo * hi })
        };
        let detail_range = |weights: Option<&[f64; OCTAVES as usize]>| {
            let ((clo, chi), (flo, fhi)) = crease_bounds(weights);
            let ((c1, c2), (f1, f2)) = (part(a_lo, a_hi, clo, chi), part(fa_lo, fa_hi, flo, fhi));
            ((c1 + f1).max(-0.75 * AMPLITUDE_MAX_M), (c2 + f2).min(0.25 * AMPLITUDE_MAX_M))
        };
        let (dlo, dhi) = match &self.crease_band {
            // Every point of the cap is below the band's sea level (today's creases), or at or above the level plus the blend (the band's), or the cap reaches the blend zone: the
            // blended detail is a convex combination of the two, so the union holds it.
            Some((band, weights)) => {
                if bhi < band.sea_level_m {
                    detail_range(None)
                } else if blo >= band.sea_level_m + band.blend_m {
                    detail_range(Some(weights))
                } else {
                    // The detail is `(1 - s) a + s b` of the plain detail `a`, the banded one `b` and the share `s` of the elevation (nondecreasing: the base interval gives its
                    // interval): multilinear in `(s, a, b)`, so over their intervals it takes its extremes at the box's corners (a point of a flat coast is not at both ends of the blend).
                    let (a, b) = (detail_range(None), detail_range(Some(weights)));
                    let (s0, s1) = (band.share(blo), band.share(bhi));
                    let mut mixed = (f64::INFINITY, f64::NEG_INFINITY);
                    for s in [s0, s1] {
                        for x in [a.0, a.1] {
                            for y in [b.0, b.1] {
                                let v = (1.0 - s) * x + s * y;
                                mixed = (mixed.0.min(v), mixed.1.max(v));
                            }
                        }
                    }
                    // the sums round: a margin of a part in 1e9 of the intervals' extent
                    let pad = 1e-9 * (a.0.abs().max(a.1.abs()).max(b.0.abs()).max(b.1.abs())) + 1e-9;
                    ((mixed.0 - pad).max(a.0.min(b.0)), (mixed.1 + pad).min(a.1.max(b.1)))
                }
            }
            None => detail_range(None),
        };
        (dlo, dhi)
    }
}

/// Builds the [`ErosionField`] of a body from a definition and a baked grid.
#[derive(Clone, Copy, Debug, Default)]
pub struct ErosionGenerator;

impl ErosionGenerator {
    pub fn implementation_id(&self) -> &'static str {
        EROSION_IMPLEMENTATION_ID
    }

    pub fn version(&self) -> u32 {
        EROSION_VERSION
    }

    /// The field of `body` over `bake`: the seed and the radius (the slope is rise over run) are read through `ctx`, so a
    /// different seed or radius re-keys the field. `bake_key` is the 128-bit stage key of the bake (STRM-011): it enters the
    /// field's `inputs_hash` and is the source of its persistent height key. `ctx` must be fresh.
    pub fn field<'a>(
        &self,
        ctx: &GenContext,
        body: BodyId,
        bake: &'a dyn LatticeSource,
        bake_key: [u8; 16],
    ) -> Result<ErosionField<'a>, MissingNode> {
        self.field_with(ctx, body, bake, bake_key, false)
    }

    /// [`ErosionGenerator::field`] with the bake read by the C1 interpolant (GEN-107): `cpu-erosion-v2`.
    pub fn field_c1<'a>(
        &self,
        ctx: &GenContext,
        body: BodyId,
        bake: &'a dyn LatticeSource,
        bake_key: [u8; 16],
    ) -> Result<ErosionField<'a>, MissingNode> {
        self.field_with(ctx, body, bake, bake_key, true)
    }

    fn field_with<'a>(
        &self,
        ctx: &GenContext,
        body: BodyId,
        bake: &'a dyn LatticeSource,
        bake_key: [u8; 16],
        c1: bool,
    ) -> Result<ErosionField<'a>, MissingNode> {
        assert!(ctx.reads().is_empty(), "a field is built from a fresh context: its key covers the whole read set of the context");
        let seed = ctx.body_seed(body)?;
        let relief = ctx.relief_scale(body)?;
        let radius_m = ctx.body_radius_m(body)?;
        let records = ctx.read_records();
        let half = |b: &[u8]| u64::from_le_bytes(b.try_into().expect("8 bytes"));
        let inputs = if c1 {
            hash_u64s(
                0x6572_6f74,
                &[
                    records_hash64(&records),
                    half(&bake_key[..8]),
                    half(&bake_key[8..]),
                    u64::from(GLOBAL_VERSION),
                    u64::from(EROSION_VERSION),
                    u64::from(EROSION_C1_VERSION),
                    u64::from(READER_C1_VERSION),
                ],
            )
        } else {
            hash_u64s(
                0x6572_6f73,
                &[
                    records_hash64(&records),
                    half(&bake_key[..8]),
                    half(&bake_key[8..]),
                    u64::from(GLOBAL_VERSION),
                    u64::from(EROSION_VERSION),
                ],
            )
        };
        Ok(ErosionField {
            seed,
            body,
            radius_m,
            inputs,
            records,
            bake_key,
            src: crate::global::ScaledLattice::new(bake, relief),
            relief,
            error: Mutex::new(None),
            landform: OnceLock::new(),
            c1,
            id: NEXT_FIELD_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            relief_channels: None,
            crease_band: None,
            layer: None,
            halo: None,
            smooth_read: true,
            halo_key: 0,
            channels: None,
            local_relief: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_core::hash::SplitMix64;

    const EARTH_R: f64 = 6_371_000.0;

    // spec: GEN-109
    #[test]
    fn the_band_weights_are_one_up_to_two_cells_zero_from_four_and_half_at_the_geometric_mean() {
        let b = CreaseBand::of_the_bake(0.0);
        let c = b.layer_cell_m;
        assert_eq!((b.weight(0.5 * c), b.weight(2.0 * c), b.weight(4.0 * c), b.weight(10.0 * c)), (1.0, 1.0, 0.0, 0.0));
        let mid = b.weight(2.0 * core::f64::consts::SQRT_2 * c);
        assert!((mid - 0.5).abs() < 1e-12, "the geometric mean of 2 and 4 cells weighs {mid}");
        // Non-increasing, in [0, 1], and continuous across the two ends.
        let mut prev = 1.0;
        for k in 0..=2000 {
            let lambda = 2.0 * c * libm::pow(2.0, f64::from(k) / 1000.0);
            let w = b.weight(lambda);
            assert!((0.0..=1.0).contains(&w) && w <= prev + 1e-15, "weight {w} after {prev} at {lambda} m");
            prev = w;
        }
        assert!(b.weight(2.0 * c * 1.000_001) > 0.999_999 && b.weight(4.0 * c * 0.999_999) < 1e-6);
        // The octaves of the Earth: 24.9 km, halving; the 194.5 m octave keeps its weight, the 389 m one is nearly gone, the coarser ones are dropped, the finer ones kept.
        let w = b.octave_weights(EARTH_R);
        assert!(w[..6].iter().all(|x| *x == 0.0), "octaves 0 to 5 (780 m and more): {w:?}");
        assert!(w[6] > 0.0 && w[6] < 0.02, "octave 6 (389 m) is nearly gone: {}", w[6]);
        assert!(w[7..].iter().all(|x| *x == 1.0), "octaves 7 to 11 (195 m and less) keep their weight: {w:?}");
    }

    // spec: GEN-109
    #[test]
    fn weights_of_one_are_the_plain_sum_to_the_bit_and_dropped_octaves_are_removed_exactly() {
        let ones = [1.0; OCTAVES as usize];
        let mut rng = SplitMix64(109);
        let mut weights = [0.0; OCTAVES as usize];
        weights[6] = 0.25;
        weights[7] = 1.0;
        weights[8] = 0.5;
        weights[9] = 1.0;
        weights[10] = 1.0;
        weights[11] = 1.0;
        for _ in 0..200 {
            let d = random_dir(&mut rng);
            let (c0, f0) = crease_parts(11, d);
            let (c1, f1) = crease_parts_weighted(11, d, Some(&ones));
            assert_eq!((c0.to_bits(), f0.to_bits()), (c1.to_bits(), f1.to_bits()), "all weights 1 are the plain sum");
            let (c2, f2) = crease_parts_weighted(11, d, None);
            assert_eq!((c0.to_bits(), f0.to_bits()), (c2.to_bits(), f2.to_bits()));
            // The reference: the same octaves summed by hand with their weights over the full normaliser.
            let (mut coarse, mut fine, mut amp, mut norm, mut freq) = (0.0, 0.0, 1.0, 0.0, BASE_FREQUENCY);
            for o in 0..OCTAVES {
                // the same lattice as the band (GEN-140: turned by default)
                let term = weights[o as usize] * amp * crease(layer_noise_t(turned_noise(), 11, LAYER_CREASE, o, d * freq));
                if o < CREASE_SPLIT {
                    coarse += term;
                } else {
                    fine += term;
                }
                norm += amp;
                amp *= PERSISTENCE;
                freq *= 2.0;
            }
            let (cb, fb) = crease_parts_weighted(11, d, Some(&weights));
            assert!(
                (cb - coarse / norm).abs() < 1e-15 && (fb - fine / norm).abs() < 1e-15,
                "the band's sum is the weighted octaves over the full normaliser"
            );
            // The dropped coarse octaves leave nothing in the coarse part, and a kept octave has the amplitude it had.
            assert_eq!(cb, 0.0, "every coarse octave is dropped");
            let kept_octave_10 = {
                let w10 = {
                    let mut w = [0.0; OCTAVES as usize];
                    w[10] = 1.0;
                    w
                };
                crease_parts_weighted(11, d, Some(&w10)).1
            };
            let (mut amp10, mut norm_all) = (1.0, 0.0);
            for o in 0..OCTAVES {
                if o == 10 {
                    amp10 = libm::pow(PERSISTENCE, 10.0);
                }
                norm_all += libm::pow(PERSISTENCE, f64::from(o));
            }
            let want = amp10 * crease(layer_noise_t(turned_noise(), 11, LAYER_CREASE, 10, d * (BASE_FREQUENCY * 1024.0))) / norm_all;
            assert!((kept_octave_10 - want).abs() < 1e-14, "octave 10 alone: {kept_octave_10} against {want}");
        }
    }

    fn random_dir(rng: &mut SplitMix64) -> Vec3 {
        Vec3::new(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0).normalized()
    }

    // spec: GEN-061
    #[test]
    fn without_the_landform_the_detail_is_the_old_one_and_with_it_only_the_fine_creases_are_lifted() {
        let mut rng = SplitMix64(5);
        let (mut lifted, mut full) = (0, 0);
        for _ in 0..400 {
            let dir = random_dir(&mut rng);
            let e = rng.next_f64() * 3000.0 - 200.0;
            let c = carve(rng.next_f64() * 0.3);
            let (coarse, fine) = crease_parts(7, dir);
            // The two parts are the old normalised sum.
            let old = amplitude_m(e, c) * (coarse + fine);
            assert!((detail_m(7, dir, e, c, 0.0) - old).abs() < 1e-9 * (1.0 + old.abs()), "landform 0 is the old detail");
            // Landform 1: the fine creases at the full factor, the coarse ones unchanged.
            let full_fine = amplitude_m(e, c) * coarse + amplitude_m(e, 1.0) * fine;
            assert!((detail_m(7, dir, e, c, 1.0) - full_fine).abs() < 1e-9 * (1.0 + full_fine.abs()));
            if (detail_m(7, dir, e, c, 1.0) - old).abs() > 1.0 {
                lifted += 1;
            }
            if c >= 1.0 - 1e-12 {
                full += 1;
                assert!(
                    (detail_m(7, dir, e, c, 1.0) - old).abs() < 1e-9 * (1.0 + old.abs()),
                    "on the steepest ground the landform adds nothing"
                );
            }
        }
        assert!(lifted > 100, "{lifted} of 400 points change by over a metre");
        assert!(full > 20, "{full} of 400 points stand on the steepest ground");
    }

    // spec: GEN-062
    #[test]
    fn the_landform_lattice_is_continuous_bounded_and_close_to_the_driver() {
        let lat = crate::global::landform_lattice(7);
        let mut rng = SplitMix64(9);
        let (mut worst, mut worst_step, mut inside) = (0.0f64, 0.0f64, 0);
        for _ in 0..20_000 {
            let a = random_dir(&mut rng);
            let la = lat.at(a);
            assert!((0.0..=1.0).contains(&la));
            worst = worst.max((la - crate::global::landform(7, a)).abs());
            // Continuous: a pair 1e-6 apart differs by far less than a lattice step does (cube edges and corners included in the random sample).
            let b = (a + random_dir(&mut rng) * 1e-6).normalized();
            worst_step = worst_step.max((la - lat.at(b)).abs());
            // The bounds of a cap hold its centre and a point on its rim.
            let rho = [1e-6, 1e-4, 1e-3, 3e-3, 1e-2][(rng.next_f64() * 5.0) as usize % 5];
            let rim = (a + random_dir(&mut rng) * rho).normalized();
            let ang = libm::acos(a.dot(rim).clamp(-1.0, 1.0));
            let (lo, hi) = lat.bounds(a, ang * (1.0 + 1e-9));
            let lr = lat.at(rim);
            assert!(lo <= la && la <= hi && lo <= lr && lr <= hi, "cap of {ang} rad: [{lo}, {hi}] misses {la} or {lr}");
            inside += usize::from(hi - lo < 1.0);
        }
        assert!(worst < 0.03, "the lattice differs from the driver by {worst}");
        assert!(worst_step < 1e-3, "a pair 1e-6 apart differs by {worst_step}");
        // The seams: two points 1e-12 either side of a cube edge (x = y) and of a corner agree.
        for k in 0..200 {
            let w = -0.9 + 1.8 * f64::from(k) / 199.0;
            let (a, b) = (Vec3::new(1.0, 1.0 - 1e-12, w).normalized(), Vec3::new(1.0 - 1e-12, 1.0, w).normalized());
            assert!((lat.at(a) - lat.at(b)).abs() < 1e-9, "seam at z {w}");
        }
        let (c1, c2) = (Vec3::new(1.0, 1.0, 1.0 - 1e-12).normalized(), Vec3::new(1.0 - 1e-12, 1.0, 1.0).normalized());
        assert!((lat.at(c1) - lat.at(c2)).abs() < 1e-9, "corner seam");
        assert!(inside > 10_000, "{inside} caps with a range under [0, 1]");
    }

    // spec: GEN-205, TEST-189
    #[test]
    fn the_halo_reads_a_cell_beyond_a_small_face_at_the_clamp_and_never_past_the_poles() {
        use planet_core::cube::face_to_direction;
        let face = planet_core::Face(1);
        // a face of 8 cells: the window's cells -6 and 13 lie at face coordinates -2.5 and 2.25, past the mapping's pole at 2; they are read at the clamp
        let n = 8i64;
        for u2 in [-12i64, -10, 26, 28] {
            let d = ErosionField::halo_point(face, n, u2, 3);
            let want = face_to_direction(
                &TangentWarp,
                face,
                (u2 as f64 / n as f64 - 1.0).clamp(-HALO_FACE_REACH, HALO_FACE_REACH),
                3.0 / n as f64 - 1.0,
            );
            assert_eq!(d.x.to_bits(), want.x.to_bits());
            assert_eq!((d.y.to_bits(), d.z.to_bits()), (want.y.to_bits(), want.z.to_bits()));
            // on the side of the face it is beyond, not the antipodal one
            assert!(d.dot(face.normal()) > 0.0, "u2 {u2}: the point is on the face's own hemisphere");
        }
        // inside the reach the point is the face coordinate's own, as before
        let d = ErosionField::halo_point(face, 98_304, 2 * 5 + 1, 2 * 7 + 1);
        let want = face_to_direction(&TangentWarp, face, 11.0 / 98_304.0 - 1.0, 15.0 / 98_304.0 - 1.0);
        assert_eq!((d.x.to_bits(), d.y.to_bits(), d.z.to_bits()), (want.x.to_bits(), want.y.to_bits(), want.z.to_bits()));
    }

    // spec: GEN-205, TEST-189
    #[test]
    fn the_pinned_detail_share_is_a_tenth_of_the_amplitude_and_the_margin_follows_the_elevation() {
        let share = pinned_detail_down_share();
        assert!((0.08..0.1).contains(&share), "the fine octaves' share is {share}");
        // on flat ground at the coast the margin is a few metres (and one with the slope factor of the steepest ground a few tens), not the old terrain's 60 m over land
        let flat = HALO_WET_AMPLITUDES * share * amplitude_m(0.0, carve(0.0));
        assert!((4.0..9.0).contains(&flat), "{flat} m below flat ground at the coast");
        let steep = HALO_WET_AMPLITUDES * share * amplitude_m(0.0, 1.0);
        assert!(steep > 4.0 * flat && steep < 60.0, "{steep} m at the steepest slope factor");
        assert!(amplitude_m(500.0, 1.0) > amplitude_m(0.0, 1.0) && amplitude_m(-1000.0, 1.0) <= amplitude_m(0.0, 1.0));
    }
}
