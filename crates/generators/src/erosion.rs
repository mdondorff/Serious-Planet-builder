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
}

/// SPIKE-149: the water halo's per-cell memo, shared by the threads in shards by cell (see [`ErosionField::water_weight`]): a weight is a pure function of the cell, so every thread
/// reads the value the first one made, bit for bit, and a cell is computed once.
static WATER: std::sync::LazyLock<Vec<std::sync::Mutex<WaterMemo>>> =
    std::sync::LazyLock::new(|| (0..WATER_SHARDS).map(|_| std::sync::Mutex::new(WaterMemo::default())).collect());
const WATER_SHARDS: usize = 64;

/// Runs `f` on the shard of the water memo that holds the cell `key`.
fn water_with<R>(key: (u8, i32, i32), f: impl FnOnce(&mut WaterMemo) -> R) -> R {
    let h = (u64::from(key.0).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (key.1 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
        ^ (key.2 as u64).wrapping_mul(0x1656_67b1_9e37_79f9))
        >> 20;
    f(&mut WATER[(h as usize) % WATER_SHARDS].lock().expect("the water memo"))
}

/// The water memo: valid for one field id and one lake-mask epoch.
#[derive(Default)]
struct WaterMemo {
    key: (u64, u64),
    weight: std::collections::HashMap<(u8, i32, i32), f32>,
    wet: std::collections::HashMap<(u8, i32, i32), bool>,
    elevation: std::collections::HashMap<(u8, i32, i32), f32>,
    /// Blocks of [`CERT_BLOCK`] cells certified free of water in their neighbourhood (key: face, block column, block row).
    dry: std::collections::HashMap<(u8, i32, i32), bool>,
    /// The gradient of the lever read at a cell centre, metres per cell along the face's axes (f32).
    lgrad: std::collections::HashMap<(u8, i32, i32), (f32, f32)>,
}

thread_local! {
    /// While set on this thread, a failed read is noted in `QUIET_FAILED` and not recorded as the field's error (the certificate's wide bounds call: a failure there only means "not certified").
    static QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static QUIET_FAILED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Cells a side of a block of the water halo's certificate.
const CERT_BLOCK: i64 = 32;

/// The most cells a shard keeps in each water memo before it starts over.
const WATER_MEMO_CAP: usize = 1 << 16;
/// A cell whose ground stands this far above the sea has no ocean within the halo's search (the ocean's wetness is not searched from it).
const OCEAN_SKIP_M: f64 = 2500.0;
/// A cell whose centre stands this far above the sea is dry at its quarter points too (they are not read).
const QUARTER_MARGIN_M: f64 = 80.0;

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
    /// The baked channels the tile's driver block is filled from (GEN-119), off unless [`ErosionField::with_channels`] is called.
    channels: Option<Arc<dyn crate::channels::ChannelSource>>,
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
            ],
        );
        // SPIKE-149: the O3 levers enter the keys while any is on (the field of main is unchanged while they are off).
        if crate::o3::identity() != 0 {
            f.inputs = hash_u64s(0x0300_0149, &[f.inputs, crate::o3::identity()]);
        }
        f.layer = Some((layer, sea_level_m));
        Ok(f)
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
        if QUIET.with(std::cell::Cell::get) {
            QUIET_FAILED.with(|q| q.set(true));
            return;
        }
        let mut slot = self.error.lock().expect("erosion error mutex");
        if slot.is_none() {
            *slot = Some(e.to_string());
        }
    }

    fn fail(&self, e: &crate::global::ReadError) {
        if QUIET.with(std::cell::Cell::get) {
            QUIET_FAILED.with(|q| q.set(true));
            return;
        }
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
            + crate::o3::switches().crease_m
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
        let delta = self.delta();
        let mut g = Vec3::new(0.0, 0.0, 0.0);
        for a in [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)] {
            let t = a - d * a.dot(d);
            let rise =
                self.base_via_c(src, (d + t * delta).normalized(), cached) - self.base_via_c(src, (d - t * delta).normalized(), cached);
            g = g + t * (rise / (2.0 * delta));
        }
        g.length()
    }
}

impl ErosionField<'_> {
    /// SPIKE-149: the layer's change at `dir` with the O3 reads (the edge-directed or 4-cell read and the warped lookup of E1 and E3), blended with main's read by the water weight `w`.
    fn layer_change(
        &self,
        layer: &crate::erosion_layer::ErosionLayer,
        sea: f64,
        dir: Vec3,
        e: f64,
        weight: &dyn Fn() -> f64,
        o3: crate::o3::O3,
    ) -> Result<f64, String> {
        if !(o3.icbi || o3.kernel4 || o3.warp || o3.raisr) {
            // no read lever here (the levers are off, or this is main's surface asked for by the water halo): main's read, whatever the process-wide switches say
            return layer.change_main(dir);
        }
        let main = layer.change_main(dir)?;
        // the weight is made only when it can matter: where the lever's read is main's bit for bit (outside the layer's tiles, on ground where the stored change is flat) it does not
        let (w, lever) = if o3.warp {
            // E1: the lookup direction is warped, 0 at the sea and across the water halo
            let w = weight();
            if w <= 0.0 {
                return Ok(main);
            }
            let look = crate::o3::warp_direction(dir, self.radius_m, crate::erosion_layer::coast_fade(e, sea) * w);
            (w, layer.change_at(look)?)
        } else {
            let lever = layer.change_at(dir)?;
            if lever.to_bits() == main.to_bits() {
                return Ok(main);
            }
            (weight(), lever)
        };
        if w <= 0.0 {
            return Ok(main);
        }
        Ok(if w >= 1.0 { lever } else { main + w * (lever - main) })
    }

    /// [`HeightField::height`] reading the lattice through `src`.
    fn height_via(&self, src: &dyn LatticeSource, dir: Vec3) -> f64 {
        self.height_via_c(src, dir, false)
    }

    fn height_via_c(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> f64 {
        self.height_lv(src, dir, cached, true)
    }

    /// The height with the O3 levers (`levers`) or as main reads it (not): the water halo asks for main's surface at the cell centres to find the ocean.
    fn height_lv(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool, levers: bool) -> f64 {
        let (e, detail) = self.detail_via_c(src, dir, cached);
        let o3 = if levers { crate::o3::switches() } else { crate::o3::O3::default() };
        // SPIKE-149 (D1 bar 4): the weight of the levers: 0 within the water halo (main's read), 1 away from water. Made on demand, once: a point where no lever acts never asks for it.
        let w_cell = std::cell::OnceCell::new();
        let w = || *w_cell.get_or_init(|| if o3.is_off() || self.layer.is_none() { 1.0 } else { self.water_weight(src, dir, e, cached) });
        // GEN-187 (ADR 0122 point 1): where the layer is read the detail is pinned to the stored samples: minus its bilinear interpolant from the four
        // surrounding cell centres of the layer, so it is 0 at every centre and the ground there is the stored base plus the change.
        let detail = match &self.layer {
            None => detail,
            // SPIKE-149 (E3): GEN-187's pin off, faded back to the pin across the water halo.
            Some(_) if o3.nopin && w() >= 1.0 => detail,
            Some((layer, _)) => {
                let pinned = self.pinned_detail(src, layer, dir, detail, cached);
                if o3.nopin {
                    pinned + w() * (detail - pinned)
                } else {
                    pinned
                }
            }
        };
        let h = self.compose(dir, e, detail, &w, o3);
        if o3.crease_m > 0.0 {
            // the creases are 0 on flat ground and at the sea: the weight is asked for only where they are not
            let c = self.o3_creases(src, dir, e, cached);
            if c == 0.0 {
                h
            } else {
                let w = w();
                if w > 0.0 {
                    h + w * c
                } else {
                    h
                }
            }
        } else {
            h
        }
    }

    /// The detail pinned to the layer's stored samples (GEN-187): `detail` minus its bilinear interpolant from the four surrounding cell centres, 0 at a centre.
    fn pinned_detail(
        &self,
        src: &dyn LatticeSource,
        layer: &crate::erosion_layer::ErosionLayer,
        dir: Vec3,
        detail: f64,
        cached: bool,
    ) -> f64 {
        let stencil = layer.centres_around(dir);
        if stencil.at_centre {
            return 0.0;
        }
        let mut interpolant = 0.0;
        for ((centre, w), cell) in stencil.centres.iter().zip(&stencil.cells) {
            if *w > 0.0 {
                // The centres' reads are in a gathered batch's footprint (`gather_footprint`). A centre's detail is a pure function of the field and
                // the cell, so this thread keeps it for the points around it (a neighbouring sample reads the same four).
                interpolant += w * self.centre_detail(src, *centre, *cell, cached);
            }
        }
        detail - interpolant
    }

    /// SPIKE-149 (D1 bar 4): the weight of the O3 levers at `dir`: a bilinear read of the per-cell weights of [`crate::o3::cell_weight`] over the four cell centres around the point, so it is 0 at
    /// every point within [`crate::o3::HALO_CELLS`] cells of the ocean (the cell centre's ground at or under the sea level) or of a lake of the registered mask, rises to 1 within about 9.5 cells,
    /// and is continuous. A pure function of the direction (the per-cell memo holds the same values wherever it is filled from). Away from any lake and more than [`OCEAN_SKIP_M`] above the sea it is 1.
    fn water_weight(&self, src: &dyn LatticeSource, dir: Vec3, e: f64, cached: bool) -> f64 {
        let Some((layer, sea)) = &self.layer else { return 1.0 };
        let (lakes, epoch) = crate::o3::lake_mask_and_epoch();
        if lakes.is_none() && e > *sea + OCEAN_SKIP_M {
            return 1.0;
        }
        let n = lakes.as_ref().map_or(layer.cells(), |l| l.cells()) as i64;
        let nf = n as f64;
        // the weights of one face at `dir`, read on the plane of that face (a direction of a neighbouring face at the plane's continuation, clamped to the face's cells, as the layer's own read)
        let on_face = |face: planet_core::Face, this: &Self| -> f64 {
            let w = dir.dot(face.normal());
            let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
            let (s, t) = (plane(dir.dot(face.u_axis()) / w), plane(dir.dot(face.v_axis()) / w));
            let top = nf - 1.0;
            let (x, y) = (((s + 1.0) * 0.5 * nf - 0.5).clamp(0.0, top), ((t + 1.0) * 0.5 * nf - 0.5).clamp(0.0, top));
            let (i0, j0) = ((x as i64).min(n - 2), (y as i64).min(n - 2));
            let (fx, fy) = (x - i0 as f64, y - j0 as f64);
            let mut sum = 0.0;
            for (di, dj, wt) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                if wt > 0.0 {
                    sum += wt * this.cell_water_weight(src, lakes.as_deref(), epoch, *sea, face, n, i0 + di, j0 + dj, cached);
                }
            }
            sum
        };
        // across a cube edge the faces cross-fade as the layer's read does (`ErosionLayer::change_at`): the own face 1, a neighbour `1 - smoothstep` of the distance to the edge in cells
        // (within [`crate::erosion_layer::EDGE_BLEND_CELLS`]), the sum normalised, so the weight meets itself across the edge
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let own = on_face(face, self);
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
            sum += wb * on_face(neighbour(if x < nf - x { -beyond } else { beyond }, t), self);
            total += wb;
        }
        if dy < crate::erosion_layer::EDGE_BLEND_CELLS {
            let wb = blend(dy);
            sum += wb * on_face(neighbour(s, if y < nf - y { -beyond } else { beyond }), self);
            total += wb;
        }
        sum / total
    }

    /// SPIKE-149: whether the block of [`CERT_BLOCK`] cells holding cell `(i, j)`, with the 9 cells around it (the halo's search reaches 7 and a bilinear read 1 more), certainly has no water: no lake
    /// (the lake mask's tiles there are empty) and no ocean (main's surface over a cap round the block, by its bounds, stands above the sea). Memoised by block.
    #[allow(clippy::too_many_arguments)]
    fn block_dry(
        &self,
        lakes: Option<&(dyn crate::lake_water::LakeMaskSource + Send + Sync)>,
        sea: f64,
        face: planet_core::Face,
        n: i64,
        i: i64,
        j: i64,
        memo_key: (u64, u64),
    ) -> bool {
        let (bi, bj) = (i.div_euclid(CERT_BLOCK), j.div_euclid(CERT_BLOCK));
        let k = (face.0, bi as i32, bj as i32);
        if let Some(v) = water_with(k, |m| {
            let m = &*m;
            if m.key == memo_key {
                m.dry.get(&k).copied()
            } else {
                None
            }
        }) {
            return v;
        }
        let (i0, j0) = (bi * CERT_BLOCK, bj * CERT_BLOCK);
        let reach = 9;
        let lake_free =
            lakes.is_none_or(|l| l.lake_free_box(face, i0 - reach, j0 - reach, i0 + CERT_BLOCK - 1 + reach, j0 + CERT_BLOCK - 1 + reach));
        let dry = lake_free && {
            let half = 0.5 * CERT_BLOCK as f64;
            let centre = planet_core::cube::face_to_direction(
                &TangentWarp,
                face,
                2.0 * (i0 as f64 + half) / n as f64 - 1.0,
                2.0 * (j0 as f64 + half) / n as f64 - 1.0,
            );
            // the block's half diagonal, the reach and the cell's own size, with 1.5 for the cube mapping's stretch of a cell
            let cells = half * core::f64::consts::SQRT_2 + f64::from(reach as i32) + 2.0;
            let radius = 1.5 * cells * core::f64::consts::FRAC_PI_2 / n as f64;
            QUIET.with(|q| q.set(true));
            QUIET_FAILED.with(|q| q.set(false));
            let (lo, _) = self.height_bounds_with(centre, radius, crate::o3::O3::default());
            QUIET.with(|q| q.set(false));
            if QUIET_FAILED.with(|q| q.replace(false)) {
                // a read failed inside the wide cap: not certified, nothing stored, no error recorded (the search reads fewer cells and decides for itself)
                return false;
            }
            lo.is_finite() && lo > sea + 1.0
        };
        let counter = if dry { &crate::o3::stats::CERT_YES } else { &crate::o3::stats::CERT_NO };
        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        water_with(k, |m| {
            let m = &mut *m;
            if m.key != memo_key || m.dry.len() >= WATER_MEMO_CAP {
                *m = WaterMemo { key: memo_key, ..WaterMemo::default() };
            }
            m.dry.insert(k, dry);
        });
        dry
    }

    /// SPIKE-149 (E3, speed): the gradient of the smoothed change at `dir` in metres per radian, a tangent vector, from the memo of per-cell gradients ([`ErosionLayer::lever_gradient_cell`], bilinear
    /// between the four cell centres around the point, through the metric of the face's cell grid). `None` within two cells of a cube edge (the layer's read cross-fades faces there) or when a read fails:
    /// the caller then reads the layer eight times as the exact steering does.
    fn lever_gradient(&self, layer: &crate::erosion_layer::ErosionLayer, dir: Vec3) -> Option<(Vec3, f64)> {
        let n = layer.cells() as f64;
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
        let (x, y) = ((s + 1.0) * 0.5 * n - 0.5, (t + 1.0) * 0.5 * n - 0.5);
        // the weight of the memo's gradient: 0 within two cells of a face edge, rising smoothly to 1 at four (the caller blends it with the exact read, so there is no step between the two)
        let edge = x.min(y).min(n - 1.0 - x).min(n - 1.0 - y);
        if edge.is_nan() || edge < 2.0 {
            crate::o3::stats::LG_NONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return None;
        }
        let u = ((edge - 2.0) * 0.5).clamp(0.0, 1.0);
        let blend = u * u * (3.0 - 2.0 * u);
        let memo_key = (self.inputs, crate::o3::lake_epoch());
        let (i0, j0) = (libm::floor(x) as i64, libm::floor(y) as i64);
        let (fx, fy) = (x - i0 as f64, y - j0 as f64);
        let mut g = (0.0, 0.0);
        for (di, dj, w) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
            let k = (face.0, (i0 + di) as i32, (j0 + dj) as i32);
            let hit = water_with(k, |m| {
                let m = &*m;
                if m.key == memo_key {
                    m.lgrad.get(&k).copied()
                } else {
                    None
                }
            });
            let (gx, gy) = match hit {
                Some((a, b)) => {
                    crate::o3::stats::LG_HIT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    (f64::from(a), f64::from(b))
                }
                None => {
                    crate::o3::stats::LG_MISS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let (a, b) = match layer.lever_gradient_cell(face, i0 + di, j0 + dj) {
                        Ok(v) => v,
                        Err(e) => {
                            crate::o3::stats::LG_NONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            self.fail_text(&e);
                            return None;
                        }
                    };
                    let (a, b) = (a as f32, b as f32);
                    if !(a.is_finite() && b.is_finite()) {
                        return None;
                    }
                    water_with(k, |m| {
                        let m = &mut *m;
                        if m.key != memo_key || m.lgrad.len() >= WATER_MEMO_CAP {
                            *m = WaterMemo { key: memo_key, ..WaterMemo::default() };
                        }
                        m.lgrad.insert(k, (a, b));
                    });
                    (f64::from(a), f64::from(b))
                }
            };
            g = (g.0 + w * gx, g.1 + w * gy);
        }
        // metres along the two axes of the cell grid at the point (a cell either side of half a cell), and the gradient in the tangent plane: G = J (J^T J)^-1 g
        let p = |xx: f64, yy: f64| {
            planet_core::cube::face_to_direction(&TangentWarp, face, 2.0 * (xx + 0.5) / n - 1.0, 2.0 * (yy + 0.5) / n - 1.0) * self.radius_m
        };
        let (jx, jy) = (p(x + 0.5, y) - p(x - 0.5, y), p(x, y + 0.5) - p(x, y - 0.5));
        let (a, b, c) = (jx.dot(jx), jx.dot(jy), jy.dot(jy));
        let det = a * c - b * b;
        if det.is_nan() || det <= 0.0 {
            return None;
        }
        let (u, v) = ((c * g.0 - b * g.1) / det, (a * g.1 - b * g.0) / det);
        Some(((jx * u + jy * v) * self.radius_m, blend))
    }

    #[allow(clippy::too_many_arguments)]
    fn cell_water_weight(
        &self,
        src: &dyn LatticeSource,
        lakes: Option<&(dyn crate::lake_water::LakeMaskSource + Send + Sync)>,
        epoch: u64,
        sea: f64,
        face: planet_core::Face,
        n: i64,
        i: i64,
        j: i64,
        cached: bool,
    ) -> f64 {
        let t_weight = crate::o3::stats::on().then(|| {
            crate::o3::stats::start();
            std::time::Instant::now()
        });
        let key = (face.0, i as i32, j as i32);
        // keyed by the field's content (its inputs hash: the layer, the sea, the versions and the levers), not by the instance: the viewer builds a field per tile job, and the weights are a pure function of both
        let memo_key = (self.inputs, epoch);
        // a failed read (a NaN height, a lake mask error) stores nothing: the weight is NaN and the field's error is set, so a later read is never given a value made from a failure
        let failed = std::cell::Cell::new(false);
        let hit = water_with(key, |m| {
            let m = &*m;
            if m.key == memo_key {
                m.weight.get(&key).copied()
            } else {
                None
            }
        });
        if let Some(v) = hit {
            return f64::from(v);
        }
        // a block whose neighbourhood certainly holds no water has the weight 1 at every cell: no search (a pure function of the block, so the same bits as the search gives)
        if !crate::o3::cert_off() && self.block_dry(lakes, sea, face, n, i, j, memo_key) {
            water_with(key, |m| {
                let m = &mut *m;
                if m.key != memo_key || m.weight.len() >= WATER_MEMO_CAP {
                    *m = WaterMemo { key: memo_key, ..WaterMemo::default() };
                }
                m.weight.insert(key, 1.0);
            });
            return 1.0;
        }
        // the elevation of a cell's centre (memoised), and the wetness of a cell: lake of the mask, or ground at or under the sea at its centre
        let centre_elevation = |a: i64, b: i64, this: &Self| -> f64 {
            let k = (face.0, a as i32, b as i32);
            if let Some(v) = water_with(k, |m| {
                let m = &*m;
                if m.key == memo_key {
                    m.elevation.get(&k).copied()
                } else {
                    None
                }
            }) {
                return f64::from(v);
            }
            // the memo keeps f32: the value is rounded on a miss too, so a read is the same whether the memo held it or not.
            // The ocean is where main's surface (the stored change and the detail included) stands at or under the sea: the viewer's water is the final ground's. A cell is wet when its centre or
            // any of the four points at a quarter cell from it (the half-cell sample grid of the bars) is: the lowest of the five is kept.
            let mut v = f64::INFINITY;
            // a cell whose base and stored change stand well above the sea (more than the detail of the ground there, twice over, and a margin for the base's variation across the cell) is dry
            // at all five points: its elevation is that cheap estimate (a pure function of the cell), and the five full reads are made for the cells near the sea only
            {
                let d = planet_core::cube::face_to_direction(
                    &TangentWarp,
                    face,
                    2.0 * (a as f64 + 0.5) / n as f64 - 1.0,
                    2.0 * (b as f64 + 0.5) / n as f64 - 1.0,
                );
                if let Some((layer, _)) = &this.layer {
                    let e0 = this.base_via_c(src, d, cached);
                    if let Ok(ch) = layer.change_main(d) {
                        let est = e0 + crate::erosion_layer::coast_fade(e0, sea) * ch;
                        let margin = 3.0 * crate::terrain::detail_amplitude_m(e0.max(est)) + 60.0;
                        if est > sea + margin {
                            let est = f64::from(est as f32);
                            water_with(k, |m| {
                                let m = &mut *m;
                                if m.key != memo_key || m.elevation.len() >= WATER_MEMO_CAP {
                                    crate::o3::stats::RESETS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                    *m = WaterMemo { key: memo_key, ..WaterMemo::default() };
                                }
                                m.elevation.insert(k, est as f32);
                            });
                            return est;
                        }
                    }
                }
            }
            for (qa, qb) in [(0.0, 0.0), (-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                let d = planet_core::cube::face_to_direction(
                    &TangentWarp,
                    face,
                    2.0 * (a as f64 + 0.5 + qa) / n as f64 - 1.0,
                    2.0 * (b as f64 + 0.5 + qb) / n as f64 - 1.0,
                );
                let t = crate::o3::stats::on().then(std::time::Instant::now);
                let hh = f64::from(this.height_lv(src, d, cached, false) as f32);
                if !hh.is_finite() {
                    failed.set(true);
                    return f64::NAN;
                }
                if let Some(t) = t {
                    crate::o3::stats::ELEV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    crate::o3::stats::ELEV_NS.fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
                }
                v = v.min(hh);
                // a centre that stands well above the sea has no quarter point under it (the ground changes by its slope over a quarter cell, 25 m, and the detail's variation there): a pure function of the cell
                if v > sea + QUARTER_MARGIN_M {
                    break;
                }
            }
            water_with(k, |m| {
                let m = &mut *m;
                if m.key != memo_key || m.elevation.len() >= WATER_MEMO_CAP {
                    crate::o3::stats::RESETS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    *m = WaterMemo { key: memo_key, ..WaterMemo::default() };
                }
                m.elevation.insert(k, v as f32);
            });
            v
        };
        let mut wet = |a: i64, b: i64| -> bool {
            if a < 0 || b < 0 || a >= n || b >= n {
                return false;
            }
            let k = (face.0, a as i32, b as i32);
            if let Some(v) = water_with(k, |m| {
                let m = &*m;
                if m.key == memo_key {
                    m.wet.get(&k).copied()
                } else {
                    None
                }
            }) {
                return v;
            }
            let t = crate::o3::stats::on().then(std::time::Instant::now);
            let lake = match lakes {
                Some(l) => match l.lake_at(face, a, b) {
                    Ok(cell) => cell.is_some(),
                    Err(_) => {
                        failed.set(true);
                        return false;
                    }
                },
                None => false,
            };
            if let Some(t) = t {
                crate::o3::stats::LAKE_AT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                crate::o3::stats::LAKE_NS.fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
            }
            // a cell whose centre stands high above the sea is not searched for ocean (a pure function of the cell)
            let ocean = !lake && {
                let el = centre_elevation(a, b, self);
                if !el.is_finite() {
                    failed.set(true);
                    return false;
                }
                el <= sea
            };
            let v = lake || ocean;
            water_with(k, |m| {
                let m = &mut *m;
                if m.key != memo_key || m.wet.len() >= WATER_MEMO_CAP {
                    crate::o3::stats::RESETS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    *m = WaterMemo { key: memo_key, ..WaterMemo::default() };
                }
                m.wet.insert(k, v);
            });
            v
        };
        // a cell high above the sea has no ocean near it: its weight comes from the lakes alone (cells of such a neighbourhood are never read for the ocean)
        let skip_ocean = centre_elevation(i, j, self) > sea + OCEAN_SKIP_M;
        let w = if skip_ocean {
            crate::o3::cell_weight(
                &mut |a, b| {
                    a >= 0
                        && b >= 0
                        && a < n
                        && b < n
                        && lakes.is_some_and(|l| match l.lake_at(face, a, b) {
                            Ok(cell) => cell.is_some(),
                            Err(_) => {
                                failed.set(true);
                                false
                            }
                        })
                },
                i,
                j,
            )
        } else {
            crate::o3::cell_weight(&mut wet, i, j)
        };
        if failed.get() || !w.is_finite() {
            self.fail_text("the water halo of the O3 levers: a read of the surface or of the lake mask failed");
            return f64::NAN;
        }
        water_with(key, |m| {
            let m = &mut *m;
            if m.key != memo_key || m.weight.len() >= WATER_MEMO_CAP {
                crate::o3::stats::RESETS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                *m = WaterMemo { key: memo_key, ..WaterMemo::default() };
            }
            m.weight.insert(key, w as f32);
        });
        if let Some(t) = t_weight {
            crate::o3::stats::WEIGHTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            crate::o3::stats::WEIGHT_NS.fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
            crate::o3::stats::tick();
        }
        f64::from(w as f32)
    }

    /// SPIKE-149 (E3): GEN-109's band up to 450 m as slope- and curvature-conditioned downhill creases (see [`crate::o3`]): 0 on flat floors and at the sea.
    fn o3_creases(&self, src: &dyn LatticeSource, dir: Vec3, e: f64, cached: bool) -> f64 {
        let o3 = crate::o3::switches();
        let Some((layer, sea)) = &self.layer else { return 0.0 };
        let fade = crate::erosion_layer::coast_fade(e, *sea);
        if fade <= 0.0 {
            return 0.0;
        }
        let delta = self.delta();
        // round 2: the grooves are steered by the surface the viewer shows (the base and the smoothed stored change), not the base alone
        let fast_mode = o3.steer_l && o3.steer_fast;
        let change_at = |d: Vec3| -> f64 {
            match layer.change_at(d) {
                Ok(v) => v,
                Err(e) => {
                    self.fail_text(&e);
                    0.0
                }
            }
        };
        // the fast steering: the base's gradient by its own reads and the curvature weight from the base alone; the smoothed change's gradient from the per-cell memo inside the face and by the
        // layer's own reads near a cube edge, the two blended over a band so that nothing steps
        let surf = |d: Vec3| -> f64 {
            let b = self.base_via_c(src, d, cached);
            if o3.steer_l && !fast_mode {
                b + crate::erosion_layer::coast_fade(b, *sea) * change_at(d)
            } else {
                b
            }
        };
        let e = if o3.steer_l && !fast_mode { surf(dir) } else { e };
        let axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)];
        let mut g = Vec3::new(0.0, 0.0, 0.0);
        for a in axes {
            let t = a - dir * a.dot(dir);
            let rise = surf((dir + t * delta).normalized()) - surf((dir - t * delta).normalized());
            g = g + t * (rise / (2.0 * delta));
        }
        if fast_mode {
            let fast = self.lever_gradient(layer, dir);
            let weight = fast.map_or(0.0, |f| f.1);
            let mut gl = Vec3::new(0.0, 0.0, 0.0);
            if let Some((v, w)) = fast {
                gl = gl + v * w;
            }
            if weight < 1.0 {
                let mut ge = Vec3::new(0.0, 0.0, 0.0);
                for a in axes {
                    let t = a - dir * a.dot(dir);
                    let rise = change_at((dir + t * delta).normalized()) - change_at((dir - t * delta).normalized());
                    ge = ge + t * (rise / (2.0 * delta));
                }
                gl = gl + ge * (1.0 - weight);
            }
            g = g + gl * crate::erosion_layer::coast_fade(e, *sea);
        }
        let norm = g.length();
        let slope = norm / self.radius_m;
        let sw = crate::o3::crease_slope_weight(slope);
        if sw <= 0.0 || !norm.is_finite() {
            return 0.0;
        }
        let up = g * (1.0 / norm);
        let across = dir.cross(up).normalized();
        let (ep, em) = (surf((dir + across * delta).normalized()), surf((dir - across * delta).normalized()));
        let cn = (ep + em - 2.0 * e) / (2.0 * delta * self.radius_m * slope);
        let w = crate::o3::crease_curvature_weight(cn);
        -o3.crease_m * sw * w * fade * crate::o3::crease_pattern(dir, self.radius_m, up)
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
        let e = self.base_via(g, dir);
        self.gradient_via(g, dir);
        // SPIKE-149: the crease lever reads the base at `across` (any direction of the tangent plane), and the water halo reads the ground at the centres of cells within about 1.1 km:
        // both are in the footprint (the recording source keeps no memo of its own, and the creases and the halo's weights are not evaluated here).
        let o3 = crate::o3::switches();
        if o3.crease_m > 0.0 {
            let delta = self.delta();
            let (t1, t2) = dir.tangent_basis();
            // 32 azimuths: the 4 x 4 stencils of two reads 11 degrees apart at this radius overlap, so every direction of `across` is covered
            for k in 0..32 {
                let a = core::f64::consts::TAU * f64::from(k) / 32.0;
                let v = t1 * libm::cos(a) + t2 * libm::sin(a);
                self.base_via(g, (dir + v * delta).normalized());
            }
        }
        if let (false, Some((layer, _))) = (o3.is_off(), &self.layer) {
            // the halo's weights of a point are those of the four layer cells around it: the reads are made once per layer cell (the anchor, the middle of the four centres) with a reach
            // that holds every point of the cell; a point near a cube edge (a stencil of more cells) is taken on its own
            let stencil = layer.centres_around(dir);
            let (anchor_dir, anchor_key, slack_cells) = if stencil.cells.len() == 4 {
                let (f, i, j) = stencil.cells[0];
                (
                    (stencil.centres[0].0 + stencil.centres[3].0).normalized(),
                    Some(u64::from(f) << 40 | u64::from(i) << 20 | u64::from(j)),
                    1.0,
                )
            } else {
                (dir, None, 0.0)
            };
            if anchor_key.is_none_or(|k| g.first_anchor(k)) {
                let (t1, t2) = anchor_dir.tangent_basis();
                // the halo's search reaches `HALO_SEARCH_CELLS + 1.5` layer cells from the point
                // the halo reads main's surface at cell centres (the base, its gradient stencil of SLOPE_CELLS and the pin's centres): 10 lattice cells beyond the search disc
                let lattice_m = self.radius_m * core::f64::consts::FRAC_PI_2 / f64::from(self.src.res().max(1));
                let layer_m = self.radius_m * core::f64::consts::FRAC_PI_2 / layer.cells() as f64;
                let reach_m = 1.5 * (crate::o3::HALO_SEARCH_CELLS as f64 + 1.5 + slack_cells) * layer_m + 8.0 * lattice_m;
                // a grid of reads over the disc, spaced at 0.7 of a lattice cell, so that every lattice cell the halo's cell-centre reads touch has a stencil in the footprint
                // (a C1 read has a 4 x 4 stencil: reads 2.5 lattice cells apart leave no lattice cell uncovered; a bilinear read has 2 x 2: 0.7)
                let step_m = if self.c1 { 1.5 } else { 0.7 } * lattice_m;
                let n = ((reach_m / step_m).ceil() as i64).clamp(1, 64);
                for a in -n..=n {
                    for b in -n..=n {
                        let (x, y) = (a as f64 * step_m, b as f64 * step_m);
                        if x * x + y * y <= reach_m * reach_m {
                            self.base_via(g, (anchor_dir + (t1 * x + t2 * y) * (1.0 / self.radius_m)).normalized());
                        }
                    }
                }
            }
        }
        let _ = e;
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
                // SPIKE-149: the water halo's cell-centre surfaces reach further (see `gather_footprint`)
                let base = GRADIENT_REACH_CELLS + pin + if crate::o3::switches().is_off() { 0 } else { 6 };
                if crate::o3::switches().is_off() {
                    base
                } else {
                    // the halo reaches about 9.6 layer cells and 5.5 lattice cells (the search, a quarter point, the pin's centres, the slope and the cubic stencils): more than the fixed 6 once the lattice is finer than the layer
                    let r = f64::from(self.src.res()) / layer.cells() as f64;
                    base.max(libm::ceil(9.6 * r + 6.0) as u32)
                }
            }
        }
    }

    /// The base elevation at `dir` and the fine-detail term there as ADR 0098 sets it (the crease octaves, banded where the band is on).
    fn detail_via_c(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> (f64, f64) {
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

    /// The height from the base elevation `e` and the detail term: the relief base, then the layer's change.
    fn compose(&self, dir: Vec3, e: f64, detail: f64, w: &dyn Fn() -> f64, o3: crate::o3::O3) -> f64 {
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
            // GEN-112: the layer's change, faded at the coast, added after the relief base (not scaled by `k`).
            Some((layer, sea)) => match self.layer_change(layer, *sea, dir, e, w, o3) {
                Ok(change) => base + crate::erosion_layer::coast_fade(e, *sea) * change,
                Err(e) => {
                    self.fail_text(&e);
                    f64::NAN
                }
            },
        }
    }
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
        self.inputs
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
        self.height_bounds_with(centre, angular_radius, crate::o3::switches())
    }
}

impl ErosionField<'_> {
    /// [`HeightField::height_bounds`] for the levers `o3` (the field's own are the process's: the water certificate asks for main's, the levers off).
    fn height_bounds_with(&self, centre: Vec3, angular_radius: f64, o3: crate::o3::O3) -> (f64, f64) {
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
                let (plo, phi) = match self.pinned_range_by_squares(layer, &ctx, centre, angular_radius) {
                    Some((slo, shi)) => (plo.max(slo), phi.min(shi)),
                    None => (plo, phi),
                };
                // SPIKE-149: with the pin off the detail is the unpinned one, so the interval is the union of the two (the pinned alone need not contain it).
                if o3.nopin {
                    (plo.min(dlo), phi.max(dhi))
                } else {
                    (plo, phi)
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
                // SPIKE-149 (E1, LOD-008): the lookup is warped by up to the warp radius, so the layer is read over the cap widened by it.
                let warp_rad = if o3.warp { o3.warp_amp_m / self.radius_m } else { 0.0 };
                // SPIKE-149 (E2): the learned read's patches reach 4 cells and a node 3 nodes either side of it: 2 cells more than the pyramid's own margin; round 2's edge-directed read
                // on a 6 x 6 stencil reaches 2 cells beyond the 4 x 4 of GEN-188 too.
                let raisr = o3.raisr;
                let wide_read = raisr || o3.icbi2;
                let raisr_rad = if wide_read { 2.0 * core::f64::consts::FRAC_PI_2 / layer.cells() as f64 } else { 0.0 };
                let widened =
                    if warp_rad > 0.0 || wide_read { (angular_radius + warp_rad + raisr_rad) * (1.0 + 1e-9) } else { angular_radius };
                let (clo, chi) = match layer.range_over_cap(centre, widened) {
                    Ok(Some(r)) => r,
                    Ok(None) => layer.global_range(),
                    Err(e) => {
                        self.fail_text(&e);
                        return global;
                    }
                };
                // A small cap well inside a face: the cells it reads and the read's slope bound the change tighter than the pyramid's nodes (LOD-008 height bounds, TEST-184).
                // SPIKE-149: the tight range is for the stored cubic read at the point; a read that widens it (the edge-directed reads, the 4-cell kernel, the learned read, the warped lookup) takes
                // the pyramid's range over the widened cap, which holds every cell the read touches and is monotone in the cap (LOD-012).
                let (clo, chi) = if o3.icbi || o3.icbi2 || o3.kernel4 || o3.warp || raisr {
                    (clo, chi)
                } else {
                    match layer.tight_range_over_cap(centre, angular_radius) {
                        Ok(Some((a, b))) if a <= b => (a.max(clo), b.min(chi)),
                        Ok(_) => (clo, chi),
                        Err(e) => {
                            self.fail_text(&e);
                            return global;
                        }
                    }
                };
                // SPIKE-149 (E2, D1 bar 3): a node is its plain upsample plus a filter's response to the patch, so it lies within the filters' largest L1 norm times the patch's range (itself within the
                // cells' range) of the range of the cells; the cubic over the nodes stays between them.
                let (clo, chi) = if raisr {
                    let m = crate::o3_raisr::tables().max_l1() * (chi - clo);
                    (clo - m, chi + m)
                } else {
                    (clo, chi)
                };
                let (flo, fhi) = (crate::erosion_layer::coast_fade(blo, *sea), crate::erosion_layer::coast_fade(bhi, *sea));
                let p = [flo * clo, flo * chi, fhi * clo, fhi * chi];
                (l + p.iter().cloned().fold(f64::INFINITY, f64::min), h + p.iter().cloned().fold(f64::NEG_INFINITY, f64::max))
            }
        };
        // SPIKE-149 (E3): the creases add at most their amplitude either way.
        let amp = o3.crease_m;
        let (l, h) = (l - amp, h + amp);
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
        let st = layer.cap_stencil(centre, angular_radius)?;
        let mut vals = Vec::with_capacity(st.centres.len());
        for (cell, dir) in &st.centres {
            let v = self.centre_detail(&self.src, *dir, *cell, false);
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
                    let d = self.centre_detail(&self.src, *dir, *cell, false);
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
                    let g_centre = self.gradient(centre);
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
            channels: None,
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
}
