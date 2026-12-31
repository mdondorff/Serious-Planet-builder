//! The global-coarse stage: continents, elevation and climate of a whole body (GEN-013, GEN-007, CON-08, ADR 0022).
//!
//! One field with four channels, because under ADR 0022 option 1 a chain of steps is one field: the continent mask feeds
//! the elevation and the elevation feeds the temperature, all inside [`sample`]. It is a pure function of `(seed,
//! unit direction)`: integer hashing, IEEE `+ - * /`, `libm::floor`, `libm::asin`, `libm::exp`, so results
//! are bit-identical across platforms and thread counts (CON-14). The bake evaluates it at the vertices of a cube-face
//! grid (the same directions as the tile samples of the same level), so a shared border sample is one value, and the
//! result does not depend on the order or the number of threads that computed it.
//!
//! This is a new implementation ([`IMPLEMENTATION_ID`]) beside the reference height field: existing goldens, plan
//! snapshots and known answers do not move. Hydrology is not here (SPIKE-03).

use planet_core::cube::{face_to_direction, FaceMapping};
use planet_core::par::Par;
use planet_core::{Face, TileId, Vec3};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::Mutex;

use planet_world_def::{BodyId, GenContext, MissingNode, ReadRecord};

use crate::height::{layer_noise, layer_noise_t};

/// Bump whenever any output of this module changes (ADR 0006). History: 2 = the climate's pole axis moved to COORD's +z (3);
/// 4 = the global stage gains the ocean-connectivity channel (`crate::ocean`, ADR 0041 point 2); the four sample channels are
/// unchanged, but every key under this version is new, so stored blocks of version 3 are unreachable; 5 = the hill band joins the elevation
/// (GEN-064, ADR 0080); 6 = the continent value comes from the continent stage (`crate::continents`, GEN-104); 7 = the precipitation of a class-source world comes from the orographic climate
/// (`crate::orography`, GEN-117, ADR 0104; the legacy field's formula is unchanged), so stored blocks of version 6 are refused; 8 = the ocean floor of the class source gains the continental shelf (`crate::shelf`, GEN-118; the legacy field's formula is unchanged), so stored blocks of version 7 are refused; 9 = the shelf hangs from a lattice of the distance to the coast of the field (`crate::coast`, GEN-136), so stored blocks of version 8 are refused; 10 = the shelf follows the size of its island (`crate::coast_points`, GEN-118), so stored blocks of version 9 are refused.
pub const GLOBAL_VERSION: u32 = 10;
/// Names this implementation in cache keys (CON-07).
pub const IMPLEMENTATION_ID: &str = "cpu-global-coarse-v1";

/// Domain tags so the lattices of different layers never alias for the same seed.
const LAYER_WARP: u64 = 0x474c_0001;
const LAYER_RIDGE: u64 = 0x474c_0003;
const LAYER_RANGE_MASK: u64 = 0x474c_0004;
const LAYER_TEMPERATURE: u64 = 0x474c_0005;
const LAYER_RAIN: u64 = 0x474c_0006;
const LAYER_HILL: u64 = 0x474c_0007;

/// The continentalness value above which a point is land: tuned so about three tenths of a sphere is land.
pub const SEA_LEVEL_F32: f32 = 0.1;
/// [`SEA_LEVEL_F32`] as an `f64`: exactly representable in `f32`, so a reader that compares the stored `f32` continentalness
/// against it in `f32` and one that compares in `f64` agree (ADR 0026 point 3).
pub const SEA_LEVEL_C: f64 = SEA_LEVEL_F32 as f64;
/// Lowest and highest elevation in metres (clamps).
pub const MIN_ELEVATION_M: f64 = -9000.0;
pub const MAX_ELEVATION_M: f64 = 9000.0;

/// The global-coarse field of one body, built through a [`GenContext`] (CON-06, GEN-001): the seed is read from the
/// definition, so the read set (the world seed and the body's derived seed) is recorded and is what a key covers.
/// [`sample`] and [`bake`] are pure functions of that seed and read nothing else.
pub struct GlobalCoarseField {
    seed: u64,
    body: BodyId,
    inputs: u64,
    records: Vec<ReadRecord>,
}

impl GlobalCoarseField {
    /// The seed this field was built from.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn body(&self) -> BodyId {
        self.body
    }

    pub fn implementation_id(&self) -> &'static str {
        IMPLEMENTATION_ID
    }

    pub fn version(&self) -> u32 {
        GLOBAL_VERSION
    }

    /// Hash of the recorded read set (the 64-bit form of the key's definition part).
    pub fn inputs_hash(&self) -> u64 {
        self.inputs
    }

    /// The recorded reads, sorted by path: what a persistent key is built from (ADR 0018, STRM-011).
    pub fn read_records(&self) -> Vec<ReadRecord> {
        self.records.clone()
    }

    pub fn sample(&self, d: Vec3) -> GlobalSample {
        sample(self.seed, d)
    }

    /// Bake this field on the six cube-face grids (see [`bake`]).
    pub fn bake(&self, map: &(dyn FaceMapping + Sync), res: u32, threads: usize) -> Result<GlobalGrid, BakeError> {
        bake(self.seed, map, res, threads)
    }
}

/// Builds the [`GlobalCoarseField`] of a body from a definition.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlobalCoarseGenerator;

impl GlobalCoarseGenerator {
    pub fn implementation_id(&self) -> &'static str {
        IMPLEMENTATION_ID
    }

    pub fn version(&self) -> u32 {
        GLOBAL_VERSION
    }

    /// The field of `body`: reads the body's seed (and with it the world seed) through `ctx`. A missing node is an error
    /// naming it, not a default.
    pub fn field(&self, ctx: &GenContext, body: BodyId) -> Result<GlobalCoarseField, MissingNode> {
        assert!(ctx.reads().is_empty(), "a field is built from a fresh context: its key covers the whole read set of the context");
        let seed = ctx.body_seed(body)?;
        Ok(GlobalCoarseField { seed, body, inputs: ctx.read_set_hash(), records: ctx.read_records() })
    }
}

/// The four channels of the global-coarse field at one point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalSample {
    /// Continentalness (about -2 to 2); above [`SEA_LEVEL_C`] is land.
    pub continent: f32,
    /// Elevation above the reference surface in metres (negative below sea level).
    pub elevation_m: f32,
    /// Mean annual temperature at that elevation in degrees Celsius.
    pub temperature_c: f32,
    /// Mean annual precipitation in millimetres.
    pub precipitation_mm: f32,
}

impl GlobalSample {
    pub fn is_land(&self) -> bool {
        f64::from(self.continent) > SEA_LEVEL_C
    }
}

pub(crate) fn fbm(seed: u64, layer: u64, p: Vec3, base_frequency: f64, octaves: u32) -> f64 {
    let (mut sum, mut amp, mut norm, mut freq) = (0.0, 1.0, 0.0, base_frequency);
    for o in 0..octaves {
        sum += amp * layer_noise(seed, layer, o, p * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

use planet_core::smoothstep;

fn gauss(x: f64, mean: f64, width: f64) -> f64 {
    let z = (x - mean) / width;
    libm::exp(-z * z)
}

/// Sine of the latitude of the unit direction `d` in COORD's axes: +z is the north pole, so it is `d.z` (the equator is the
/// plane through +x, longitude 0, and +y, longitude 90 degrees east). GLOBAL_VERSION 2 took it from `d.y`, which put the poles at
/// +-y and disagreed with every other consumer of the axes (the sun, the camera); version 3 is this one.
pub fn sin_latitude(d: Vec3) -> f64 {
    d.z.clamp(-1.0, 1.0)
}

/// The terms of the elevation that the landform driver and the hill band share: the warped direction, the continent value and the range zone.
pub(crate) struct Terrain {
    pub(crate) warped: Vec3,
    pub(crate) continent: f64,
    pub(crate) land_depth: f64,
    pub(crate) zone: f64,
    pub(crate) inland: f64,
    /// The landform driver `zone * smoothstep(0.02, 0.35, depth)` of the coarse continent value (GEN-104): the full value's coast is rough at the scale of one lattice cell, so a
    /// driver that rose with it could not be held by the lattice. It is 0 at the coarse coast, not exactly at the full value's.
    pub(crate) driver: f64,
}

pub(crate) fn terrain(seed: u64, d: Vec3) -> Terrain {
    // The warped direction for the range zone and the ridges; the continent value has its own stage (GEN-104).
    let warp = Vec3::new(
        fbm(seed, LAYER_WARP, d + Vec3::new(0.0, 0.0, 0.0), 1.3, 3),
        fbm(seed, LAYER_WARP, d + Vec3::new(17.0, 0.0, 0.0), 1.3, 3),
        fbm(seed, LAYER_WARP, d + Vec3::new(0.0, 31.0, 0.0), 1.3, 3),
    );
    let warped = d + warp * 0.45;
    // Rounded to the stored f32 first, so land and the sign of the elevation are decided from the same number.
    let continent = f64::from(crate::continents::continent(seed, d) as f32);
    let land_depth = continent - SEA_LEVEL_C;
    let zone = smoothstep(0.1, 0.6, fbm(seed, LAYER_RANGE_MASK, warped, 1.7, 3) + 0.2);
    let inland = smoothstep(0.02, 0.35, land_depth);
    let coarse_depth = f64::from(crate::continents::continent_coarse(seed, d) as f32) - SEA_LEVEL_C;
    let driver = zone * smoothstep(0.02, 0.35, coarse_depth);
    Terrain { warped, continent, land_depth, zone, inland, driver }
}

/// The land depth (continent value minus the sea level) at `d`: the continent stage alone, without the rest of [`terrain`].
pub fn continent_land_depth(seed: u64, d: Vec3) -> f64 {
    f64::from(crate::continents::continent(seed, d) as f32) - SEA_LEVEL_C
}

/// The ridge term of the mountain ranges at the warped direction, in `[0, 1]`.
pub(crate) fn ridge_at(seed: u64, warped: Vec3) -> f64 {
    let n = fbm(seed, LAYER_RIDGE, warped, 3.0, 5);
    let r = 1.0 - libm::fabs(n) * 2.0;
    r.max(0.0) * r.max(0.0)
}

/// The landform driver in `[0, 1]` at the unit direction `d` (GEN-064, ADR 0080 point 3): the range-zone strength times the distance from the
/// coast, 0 over the sea, on the plains and at the coast, 1 deep inland in the middle of a range zone. A pure function of `(seed, d)` that does
/// not read the hill band, so the band's amplitude does not feed back into the driver that sets it, and the same bits at any bake resolution.
pub fn landform(seed: u64, d: Vec3) -> f64 {
    let t = terrain(seed, d);
    t.driver
}

/// Cells per face edge of the [`LandformLattice`]: 256 cells of 2/256 in the face coordinate, about 39 km at the face centre.
const LANDFORM_LATTICE_N: usize = 256;

/// The landform driver on a fixed lattice over the cube faces, read by bilinear interpolation (GEN-062): the field of the erosion creases reads the landform
/// at every height, and the 17 noise evaluations of [`landform`] cost 58 % of the height; the lattice costs a few multiplications. The lattice is a pure
/// function of the seed: `N + 1` points per face edge at the face coordinates `2 i / N - 1` of the tangent warp, the value there [`landform`] rounded to
/// f32, so a tile of any size and any bake reads the same bits. The interpolant is continuous across face edges (the edge points of two faces are the same
/// directions) and, being a convex combination of the samples, stays in `[0, 1]`.
pub struct LandformLattice {
    faces: Vec<Vec<f32>>,
}

impl LandformLattice {
    fn build(seed: u64) -> LandformLattice {
        let n = LANDFORM_LATTICE_N;
        let map = planet_core::cube::TangentWarp;
        // One thread per face: every value is independent of the others, so the lattice does not depend on the thread count (CON-14).
        let faces = planet_core::par::map(&6usize, 6, &|f| {
            let mut values = Vec::with_capacity((n + 1) * (n + 1));
            for j in 0..=n {
                for i in 0..=n {
                    let (s, t) = (2.0 * i as f64 / n as f64 - 1.0, 2.0 * j as f64 / n as f64 - 1.0);
                    values.push(landform(seed, face_to_direction(&map, Face(f as u8), s, t)) as f32);
                }
            }
            values
        });
        LandformLattice { faces }
    }

    fn sample(&self, face: Face, i: usize, j: usize) -> f64 {
        f64::from(self.faces[face.0 as usize][j * (LANDFORM_LATTICE_N + 1) + i])
    }

    /// The lattice position of a face coordinate in `[-1, 1]`: the cell index and the fraction within it.
    fn locate(s: f64) -> (usize, f64) {
        let x = ((s + 1.0) * 0.5 * LANDFORM_LATTICE_N as f64).clamp(0.0, LANDFORM_LATTICE_N as f64);
        let i = (x as usize).min(LANDFORM_LATTICE_N - 1);
        (i, x - i as f64)
    }

    /// The landform at the unit direction `d`: the bilinear interpolant of the samples, in `[0, 1]`.
    pub fn at(&self, d: Vec3) -> f64 {
        let (face, s, t) = planet_core::cube::direction_to_face(&planet_core::cube::TangentWarp, d);
        let ((i, fx), (j, fy)) = (Self::locate(s), Self::locate(t));
        let (v00, v10) = (self.sample(face, i, j), self.sample(face, i + 1, j));
        let (v01, v11) = (self.sample(face, i, j + 1), self.sample(face, i + 1, j + 1));
        let (a, b) = (v00 + (v10 - v00) * fx, v01 + (v11 - v01) * fx);
        (a + (b - a) * fy).clamp(0.0, 1.0)
    }

    /// The range of [`LandformLattice::at`] over the cap of angular radius `angular_radius` (radians) round the unit direction `centre` (GEN-062): the
    /// least and the greatest sample of the cells the cap touches, which the interpolant of a cell cannot leave. A cap that may leave its face (it reaches
    /// the edge, or is over 0.05 rad) or touches over 16 cells an axis gets `[0, 1]`. On a face a cap point is within `(4 / pi) sqrt(2) = 1.80` face units of the centre
    /// per radian (the plane coordinate `u = a / w` moves by at most `sqrt(1 + u^2) / w` per radian, the face coordinate `s` by that over the tangent warp's
    /// stretch of at least `pi / 4`, which comes to `(4 / pi) sqrt((1 + u^2 + v^2) / (1 + u^2))`); the code takes 2.0, and a cap whose box stays inside the face has
    /// every point on it.
    pub fn bounds(&self, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        if !(0.0..=0.05).contains(&angular_radius) {
            return (0.0, 1.0);
        }
        let (face, s, t) = planet_core::cube::direction_to_face(&planet_core::cube::TangentWarp, centre);
        let reach = 2.0 * angular_radius + 1e-9;
        if s - reach <= -1.0 || s + reach >= 1.0 || t - reach <= -1.0 || t + reach >= 1.0 {
            return (0.0, 1.0);
        }
        let (i0, _) = Self::locate(s - reach);
        let (i1, _) = Self::locate(s + reach);
        let (j0, _) = Self::locate(t - reach);
        let (j1, _) = Self::locate(t + reach);
        let (i1, j1) = (i1 + 1, j1 + 1);
        if i1 - i0 > 16 || j1 - j0 > 16 {
            return (0.0, 1.0);
        }
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let v = self.sample(face, i, j);
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        ((lo - 1e-12).max(0.0), (hi + 1e-12).min(1.0))
    }
}

/// The landform lattice of `seed`, built once and shared. The static below is a memo of a pure function of the seed, not state a result depends on: the
/// lattice is the same bits whether it was built here or read from the memo (planner's reading of CON-06, 2026-10-25), and the memo holds at most four seeds.
/// A field is made per plan and per tile call, so a lattice per field costs 0.5 s a call; moving its ownership to the bake's owner is tracked in `docs/status.md`.
pub fn landform_lattice(seed: u64) -> Arc<LandformLattice> {
    static CACHE: Mutex<Vec<(u64, Arc<LandformLattice>)>> = Mutex::new(Vec::new());
    let mut cache = CACHE.lock().expect("landform lattice cache");
    if let Some((_, lattice)) = cache.iter().find(|(k, _)| *k == seed) {
        return Arc::clone(lattice);
    }
    let lattice = Arc::new(LandformLattice::build(seed));
    if cache.len() >= 4 {
        cache.remove(0);
    }
    cache.push((seed, Arc::clone(&lattice)));
    lattice
}

/// The largest amplitude of the hill band in metres (GEN-064); the elevation clamp has room for it above the highest base and range
/// (`1000 + 5200` m), so the clamp is not raised.
pub const HILL_BAND_MAX_M: f64 = 1000.0;

/// Frequencies of the three octaves of the hill band in units of the unit direction: wavelengths of 8, 4 and 2 km on a body of Earth's radius
/// (they scale with the radius of the body).
const HILL_BAND_FREQ: f64 = 796.0;
const HILL_BAND_OCTAVES: u32 = 3;

/// The amplitude of the hill band in metres for the mountain strength `m` in `[0, 1]`: plains 30 m, hills up to 175 m by `m` 0.25, then up to
/// the mountains' 1000 m.
fn hill_amplitude_m(m: f64) -> f64 {
    30.0 + 145.0 * smoothstep(0.0, 0.25, m) + (HILL_BAND_MAX_M - 175.0) * smoothstep(0.25, 0.7, m)
}

/// The hill band at a point of land: a ridged multifractal of three octaves (wavelengths 8, 4 and 2 km) on the warped direction, in `[0, 1]`,
/// times the amplitude of the landform and a ramp from the coast (so the band is 0 at the coast and over the sea, and only lifts).
fn hill_band(seed: u64, t: &Terrain, ridge: f64) -> f64 {
    if t.land_depth <= 0.0 {
        return 0.0;
    }
    let m = t.driver * (0.25 + 0.75 * ridge);
    hill_amplitude_m(m) * hill_octaves(seed, t) * smoothstep(0.0, 0.1, t.land_depth)
}

/// The three octaves of the hill band, in `[0, 1]` (the shape of GEN-064's band before its amplitude and the coast ramp; GEN-098 gives it another amplitude).
pub(crate) fn hill_octaves(seed: u64, t: &Terrain) -> f64 {
    hill_octaves_with(seed, t, false)
}

/// [`hill_octaves`] on the lattices turned per octave when `turned` (GEN-140).
pub(crate) fn hill_octaves_with(seed: u64, t: &Terrain, turned: bool) -> f64 {
    let (mut sum, mut amp, mut norm, mut freq) = (0.0, 1.0, 0.0, HILL_BAND_FREQ);
    for o in 0..HILL_BAND_OCTAVES {
        let n = layer_noise_t(turned, seed, LAYER_HILL, o, t.warped * freq);
        let r = 1.0 - libm::fabs(n);
        sum += amp * r * r;
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

/// The signal `(1 - |n|)^2` of each of the hill band's three octaves (8, 4 and 2 km), the terms [`hill_octaves_with`] sums with the amplitudes 1, 1/2, 1/4 over their sum (the band rules of GEN-179 cap and weight them one by one).
pub(crate) fn hill_octave_signals(seed: u64, t: &Terrain, turned: bool) -> [f64; HILL_BAND_OCTAVES as usize] {
    let mut out = [0.0; HILL_BAND_OCTAVES as usize];
    let mut freq = HILL_BAND_FREQ;
    for (o, s) in out.iter_mut().enumerate() {
        let n = layer_noise_t(turned, seed, LAYER_HILL, o as u32, t.warped * freq);
        let r = 1.0 - libm::fabs(n);
        *s = r * r;
        freq *= 2.0;
    }
    out
}

/// The hill band's noise in `[0, 1]` at the unit direction `d`, on the lattices turned per octave when `turned` (GEN-140).
pub fn hill_octaves_at(seed: u64, d: Vec3, turned: bool) -> f64 {
    hill_octaves_with(seed, &terrain(seed, d), turned)
}

/// The hill band in metres at the unit direction `d` (GEN-064): what the bake adds to the elevation for wavelengths of 2 to 8 km.
pub fn hill_band_m(seed: u64, d: Vec3) -> f64 {
    let t = terrain(seed, d);
    hill_band(seed, &t, ridge_at(seed, t.warped))
}

/// The global-coarse field at the unit direction `d`. Pure: the same `(seed, d)` gives the same bits everywhere.
pub fn sample(seed: u64, d: Vec3) -> GlobalSample {
    let t = terrain(seed, d);
    let (inland, zone) = (t.inland, t.zone);

    // Elevation: ocean basins and shelves from the continent value, mountain ranges from ridged noise inside range
    // zones, rising inland.
    let land_depth = t.land_depth;
    let base = if land_depth < 0.0 {
        // Sea level at the coast, down to -4500 m far from it (the field is continuous across the coast).
        -4500.0 * smoothstep(0.0, 0.9, -land_depth)
    } else {
        // Sea level at the coast, rising slowly to plateaus.
        1000.0 * smoothstep(0.0, 0.9, land_depth)
    };
    let ridge = ridge_at(seed, t.warped);
    let elevation = (base + 5200.0 * ridge * zone * inland + hill_band(seed, &t, ridge)).clamp(MIN_ELEVATION_M, MAX_ELEVATION_M);
    finish_sample(seed, d, &t, elevation, None)
}

/// The sample at `d` whose elevation is the class source's ([`crate::bake::inputs::BakeInputs::base`], GEN-115): the same continent, coast and climate formula as [`sample`], over the
/// class source's surface. The shore is the same as the legacy field's (both are 0 where the land depth is 0 and the band only lifts), so the ocean and coast channels keep their shape.
pub fn class_sample(seed: u64, d: Vec3, inputs: &crate::bake::inputs::BakeInputs) -> GlobalSample {
    let t = terrain(seed, d);
    finish_sample(seed, d, &t, inputs.base(d).clamp(MIN_ELEVATION_M, MAX_ELEVATION_M), Some(inputs.orography().precipitation_mm(d)))
}

/// The sample of a point with terrain `t` and `elevation` in metres: the continent value, the elevation and the climate that follows the elevation.
fn finish_sample(seed: u64, d: Vec3, t: &Terrain, elevation: f64, orographic_mm: Option<f64>) -> GlobalSample {
    let (temperature_c, precipitation_mm) = climate_from_elevation(seed, d, elevation, if t.land_depth > 0.0 { t.inland } else { 0.0 });
    // A class-source world takes its rain from the orographic climate (GEN-117), in the legacy channel's range.
    let precipitation_mm = orographic_mm.map_or(precipitation_mm, |p| p.clamp(0.0, 4500.0) as f32);
    GlobalSample {
        continent: t.continent as f32, // exact: already rounded above
        elevation_m: elevation as f32,
        temperature_c,
        precipitation_mm,
    }
}

/// The climate formula of the global-coarse field (latitude from COORD's +z pole, see [`sin_latitude`]) for a given `elevation` in metres and `interior` (the land's
/// inland measure in `[0, 1]`, 0 over the sea): temperature falls with latitude and, over land, with height; rain follows the latitude bands and dries towards the interior.
/// [`sample`] calls it with the generator's elevation; a test field calls it with its own heights (GEN-021), so the climate follows the field it colours.
pub fn climate_from_elevation(seed: u64, d: Vec3, elevation: f64, interior: f64) -> (f32, f32) {
    let temperature = temperature_c(seed, d, elevation);
    let bands = rain_bands_mm(libm::asin(sin_latitude(d)) * (180.0 / core::f64::consts::PI));
    let wetness = 1.0 + 0.45 * fbm(seed, LAYER_RAIN, d, 2.5, 3) - 0.25 * interior;
    let precipitation = (bands * wetness).clamp(0.0, 4500.0);
    (temperature as f32, precipitation as f32)
}

/// The climate's lapse rate in degrees C per kilometre of height above the datum, the reference surface where the bake's sea level is 0 (GEN-220): [`temperature_c`], the CPU query of a tile's climate (`ClimateTexture::sample_at`) and
/// the terrain shader (its copy is formed from this constant, CON-28) all use this one number.
/// 6.5 is the Earth value (the standard atmosphere's environmental lapse rate), the one this generator always used; it is not a world-definition parameter yet (ADR 0108).
pub const LAPSE_C_PER_KM: f64 = 6.5;

/// The fall of the temperature at `height_m` above the datum, in degrees C (zero at and below it): `LAPSE_C_PER_KM * max(height_m, 0) / 1000`.
pub fn lapse_c(height_m: f64) -> f64 {
    LAPSE_C_PER_KM * (height_m.max(0.0) / 1000.0)
}

/// The annual mean temperature in degrees C at `d` and `elevation` in metres: falls with latitude and, over land, with height (the temperature of [`climate_from_elevation`]).
/// At `elevation` 0 it is the temperature at sea level T0 that a tile's climate block stores (GEN-220).
pub fn temperature_c(seed: u64, d: Vec3, elevation: f64) -> f64 {
    let sin_lat = sin_latitude(d);
    30.0 - 55.0 * sin_lat * sin_lat - lapse_c(elevation) + 4.0 * fbm(seed, LAYER_TEMPERATURE, d, 2.0, 3)
}

/// The zonal rain bands in mm a year at latitude `lat_deg` (the equatorial belt, the mid-latitude storm tracks, the subtropical dry belts): the frontal rain of the orographic climate ([`crate::orography`]).
pub fn rain_bands_mm(lat_deg: f64) -> f64 {
    let abs_lat = libm::fabs(lat_deg);
    700.0 + 1900.0 * gauss(lat_deg, 0.0, 12.0) + 900.0 * gauss(abs_lat, 52.0, 14.0) - 650.0 * gauss(abs_lat, 27.0, 8.0)
}

/// The baked field of one body: `(res + 1)^2` samples per face (`res` cells per face edge), vertices included, so the
/// samples on a shared face edge appear on both faces with equal bits. Row-major per face, `k` (the s direction) fastest.
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalGrid {
    pub seed: u64,
    pub res: u32,
    pub faces: [Vec<GlobalSample>; 6],
}

impl GlobalGrid {
    /// Samples per face edge.
    pub fn n(&self) -> u32 {
        self.res + 1
    }

    pub fn at(&self, face: Face, k: u32, l: u32) -> GlobalSample {
        self.faces[face.0 as usize][(l * self.n() + k) as usize]
    }

    /// Number of samples of all faces.
    pub fn len(&self) -> usize {
        self.faces.iter().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Why a bake was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BakeError {
    /// `res` must be a power of two from 1 to [`MAX_BAKE_RES`].
    BadResolution(u32),
    /// A block of a tiled bake needs a power-of-two number of cells from 1 to [`MAX_BLOCK_CELLS`].
    BadBlock(u32),
    /// A tiled bake goes down to [`MAX_TILED_LEVEL`].
    BadLevel(u8),
}

impl std::fmt::Display for BakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BakeError::BadResolution(r) => {
                write!(f, "a global bake needs a power-of-two resolution from 1 to {MAX_BAKE_RES} cells per face edge (a tiled bake up to {MAX_TILED_RES}), got {r}")
            }
            BakeError::BadBlock(c) => {
                write!(f, "a block of a tiled bake needs a power-of-two number of cells from 1 to {MAX_BLOCK_CELLS}, got {c}")
            }
            BakeError::BadLevel(l) => {
                write!(f, "a tiled bake goes down to level {MAX_TILED_LEVEL} (6 x 4^{MAX_TILED_LEVEL} blocks), got {l}")
            }
        }
    }
}

impl std::error::Error for BakeError {}

/// The largest in-memory bake: 2048 cells per face edge is about 5 km at Earth's radius (6 x 2049^2 samples of 16 bytes
/// is about 400 MB). A global grid of about 1 km needs 16384 cells per face edge (8192 is 1.2 km) and is baked as tiles,
/// never held whole ([`bake_blocks`]).
pub const MAX_BAKE_RES: u32 = 2048;

/// Sample position of vertex `(k, l)` of an `res`-cell face grid in face coordinates `[-1, 1]`.
fn face_coord(i: u32, res: u32) -> f64 {
    // Exact for powers of two: 2i/res - 1 has no rounding when res is a power of two.
    f64::from(2 * i) / f64::from(res) - 1.0
}

/// Bake the global-coarse field on the six faces with `threads` worker threads. Every sample is independent and each
/// thread writes its own rows, so the result does not depend on the thread count (CON-14).
pub fn bake(seed: u64, map: &(dyn FaceMapping + Sync), res: u32, threads: usize) -> Result<GlobalGrid, BakeError> {
    if res == 0 || !res.is_power_of_two() || res > MAX_BAKE_RES {
        return Err(BakeError::BadResolution(res));
    }
    let n = res + 1;
    let faces: [Vec<GlobalSample>; 6] = std::array::from_fn(|f| {
        let face = Face(f as u8);
        // Rows are the unit of work; chunks of consecutive rows go to threads and are joined in order.
        let rows: Vec<u32> = (0..n).collect();
        let threads = threads.max(1).min(rows.len());
        let chunk = rows.len().div_ceil(threads);
        let mut out = Vec::with_capacity((n * n) as usize);
        let chunks: Vec<&[u32]> = rows.chunks(chunk).collect();
        for part in planet_core::par::map(&threads, chunks.len(), &|c| {
            let mut v = Vec::with_capacity(chunks[c].len() * n as usize);
            for &l in chunks[c] {
                let t = face_coord(l, res);
                for k in 0..n {
                    let s = face_coord(k, res);
                    v.push(sample(seed, face_to_direction(map, face, s, t)));
                }
            }
            v
        }) {
            out.extend(part);
        }
        out
    });
    Ok(GlobalGrid { seed, res, faces })
}

/// The largest block of a tiled bake: 1024 cells per tile edge is 1025^2 samples of 16 bytes, 16 MB.
pub const MAX_BLOCK_CELLS: u32 = 1024;
/// The finest global grid a tiled bake accepts: 65536 cells per face edge (about 150 m at Earth's radius).
pub const MAX_TILED_RES: u64 = 1 << 16;
/// The deepest level of a tiled bake: 6 * 4^12 = 100 million blocks at most.
pub const MAX_TILED_LEVEL: u8 = 12;

/// The samples of one block: tile `tile` on a grid of `cells` cells per edge, `(cells + 1)^2` row-major (`k`, the s
/// direction, fastest). They are the samples of the level-0 lattice of `cells << level` cells per face edge at the tile's
/// position, bit for bit: both come from `TileId::sample_direction`, whose lattice index is exact (GEN-013).
pub fn bake_block(seed: u64, map: &dyn FaceMapping, tile: TileId, cells: u32) -> Vec<GlobalSample> {
    bake_block_sampled(&|d| sample(seed, d), map, tile, cells)
}

/// [`bake_block`] of any pointwise field `field` (the class source's [`class_sample`], GEN-115).
pub fn bake_block_sampled(
    field: &(dyn Fn(Vec3) -> GlobalSample + Sync),
    map: &dyn FaceMapping,
    tile: TileId,
    cells: u32,
) -> Vec<GlobalSample> {
    let n = cells + 1;
    let mut v = Vec::with_capacity((n * n) as usize);
    for l in 0..n {
        for k in 0..n {
            v.push(field(tile.sample_direction(map, cells, k, l)));
        }
    }
    v
}

/// The most bytes of baked blocks a tiled bake keeps alive at once: 1 GiB, about 64 blocks of 1024 cells. The batch is
/// `min(threads, MAX_BATCH_BYTES / block bytes)` blocks, so a large thread count cannot exhaust memory (CON-21).
pub const MAX_BATCH_BYTES: u64 = 1 << 30;

/// How many blocks of `cells` cells a tiled bake bakes at once with `threads` threads: the thread count, at most
/// [`MAX_BATCH_BYTES`] of blocks, and at least one.
pub fn batch_blocks(cells: u32, threads: usize) -> usize {
    let block_bytes = 16 * (u64::from(cells) + 1) * (u64::from(cells) + 1);
    threads.max(1).min(usize::try_from((MAX_BATCH_BYTES / block_bytes).max(1)).unwrap_or(usize::MAX))
}

/// Check the shape of a tiled bake before anything is allocated, opened or written: `cells` a power of two up to
/// [`MAX_BLOCK_CELLS`], `level` at most [`MAX_TILED_LEVEL`] (checked before any shift), and at most [`MAX_TILED_RES`] cells per
/// face edge. Returns the cells per face edge.
pub fn check_tiled(level: u8, cells: u32) -> Result<u32, BakeError> {
    if cells == 0 || !cells.is_power_of_two() || cells > MAX_BLOCK_CELLS {
        return Err(BakeError::BadBlock(cells));
    }
    if level > MAX_TILED_LEVEL {
        return Err(BakeError::BadLevel(level));
    }
    let res = u64::from(cells) << level;
    if res > MAX_TILED_RES {
        return Err(BakeError::BadResolution(u32::try_from(res).unwrap_or(u32::MAX)));
    }
    Ok(res as u32)
}

/// What a tiled bake did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TiledBakeStats {
    pub blocks: usize,
    /// The most blocks alive at once between their creation and their delivery to the sink (counted, batches of at most `threads` blocks, delivered in order and
    /// dropped before the next batch): the memory clause of GEN-014 is this number times the block size.
    pub peak_resident_blocks: usize,
}

/// Bake the global grid of `cells << level` cells per face edge as tile-aligned blocks of `cells` cells (the tiles of
/// `level`), handing each to `sink` in order (face, then row, then column) and never holding more than `threads` of them
/// (ADR 0026 points 2 and 4). Every sample is the pointwise field at its lattice direction, so the result does not depend
/// on the thread count or the block size (CON-14).
pub fn bake_blocks(
    seed: u64,
    map: &(dyn FaceMapping + Sync),
    level: u8,
    cells: u32,
    threads: usize,
    sink: &mut dyn FnMut(TileId, Vec<GlobalSample>),
) -> Result<TiledBakeStats, BakeError> {
    bake_blocks_where(seed, map, level, cells, threads, &|_| true, sink)
}

/// [`bake_blocks`] for the blocks `want` accepts only: a rebuild that finds a block already stored does not compute it. The
/// accepted blocks come in the same order, in batches of at most `threads`.
pub fn bake_blocks_where(
    seed: u64,
    map: &(dyn FaceMapping + Sync),
    level: u8,
    cells: u32,
    threads: usize,
    want: &(dyn Fn(TileId) -> bool + Sync),
    sink: &mut dyn FnMut(TileId, Vec<GlobalSample>),
) -> Result<TiledBakeStats, BakeError> {
    bake_blocks_with(seed, map, level, cells, threads, want, &|_, _| (), &mut |t, b, ()| sink(t, b))
}

/// [`bake_blocks_where`] with `analyse`, a pure function of a block that runs on the worker thread that baked it while the block
/// is in memory (the ocean-connectivity pass of ADR 0041 point 2 labels its components here); the sink receives the block and what
/// `analyse` returned for it. `analyse` runs once per accepted block and its result is part of what a batch holds, so a large
/// result counts against the caller's memory, not the block budget.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn bake_blocks_with<A: Send>(
    seed: u64,
    map: &(dyn FaceMapping + Sync),
    level: u8,
    cells: u32,
    threads: usize,
    want: &(dyn Fn(TileId) -> bool + Sync),
    analyse: &(dyn Fn(TileId, &[GlobalSample]) -> A + Sync),
    sink: &mut dyn FnMut(TileId, Vec<GlobalSample>, A),
) -> Result<TiledBakeStats, BakeError> {
    bake_blocks_sampled(&|d| sample(seed, d), map, level, cells, threads, want, analyse, sink)
}

/// [`bake_blocks_with`] of any pointwise field `field` (the class source's [`class_sample`], GEN-115): every sample is the field at its lattice direction, so the result does not depend on
/// the thread count or the block size (CON-14).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn bake_blocks_sampled<A: Send>(
    field: &(dyn Fn(Vec3) -> GlobalSample + Sync),
    map: &(dyn FaceMapping + Sync),
    level: u8,
    cells: u32,
    threads: usize,
    want: &(dyn Fn(TileId) -> bool + Sync),
    analyse: &(dyn Fn(TileId, &[GlobalSample]) -> A + Sync),
    sink: &mut dyn FnMut(TileId, Vec<GlobalSample>, A),
) -> Result<TiledBakeStats, BakeError> {
    check_tiled(level, cells)?;
    let side = 1u64 << level;
    let total = 6 * side * side;
    // A batch is bounded by a memory budget, not by the caller's thread count: at most MAX_BATCH_BYTES of blocks (and at
    // least one) are alive at once (CON-21).
    let threads = batch_blocks(cells, threads);
    // Blocks alive between their creation and their delivery to the sink: measured, not derived from the batch size.
    let live = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let mut stats = TiledBakeStats { blocks: 0, peak_resident_blocks: 0 };
    let mut next = 0u64;
    while next < total {
        // The tiles of this batch come from a running index (face, row, column): no list of all tiles is ever built.
        let mut batch: Vec<TileId> = Vec::with_capacity(threads.min(1024));
        let mut end = next;
        while end < total && batch.len() < threads {
            let (face, rest) = (end / (side * side), end % (side * side));
            let tile = TileId::new(Face(face as u8), level, (rest % side) as u32, (rest / side) as u32).expect("in range");
            if want(tile) {
                batch.push(tile);
            }
            end += 1;
        }
        if batch.is_empty() {
            next = end;
            continue;
        }
        let blocks: Vec<(Vec<GlobalSample>, A)> = planet_core::par::map(&batch.len(), batch.len(), &|i| {
            let block = bake_block_sampled(field, map, batch[i], cells);
            peak.fetch_max(live.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            let a = analyse(batch[i], &block);
            (block, a)
        });
        for (t, (b, a)) in batch.iter().zip(blocks) {
            sink(*t, b, a);
            live.fetch_sub(1, Ordering::SeqCst);
            stats.blocks += 1;
        }
        next = end;
    }
    stats.peak_resident_blocks = peak.load(Ordering::SeqCst);
    Ok(stats)
}

/// Version of the reader (ADR 0027): the position arithmetic, the interpolation formula and the halo rule. A reader field
/// folds it into its own version; changing any of them bumps it.
pub const READER_VERSION: u32 = 1;

/// Why a read failed: the lattice sample could not be had from the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// A block or sample the source should hold is missing or unreadable; the message names it.
    Source(String),
    /// A tile sample grid the reader does not accept (`cells` not a power of two, or the level too deep).
    Shape(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Source(s) => write!(f, "the global bake cannot be read: {s}"),
            ReadError::Shape(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for ReadError {}

/// Where a reader gets the baked lattice samples: vertex `(i, j)` of face `face` of a grid of [`LatticeSource::res`] cells per
/// face edge, `0 <= i, j <= res`. Implemented by an in-memory grid and by the tile store (`planet_cache::global_store`).
pub trait LatticeSource: Sync {
    fn res(&self) -> u32;
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError>;
    /// Elevation channel at `(face, i, j)`. Defaults to `self.at(face, i, j)?.elevation_m`; a source that stores
    /// exact elevations separately from coarse climate channels (such as `FixtureLattice`) can return the exact
    /// elevation directly without blending temperature or precipitation (bit-for-bit identical to `at(..).elevation_m`).
    fn elevation_at(&self, face: Face, i: u32, j: u32) -> Result<f32, ReadError> {
        Ok(self.at(face, i, j)?.elevation_m)
    }
    /// Cells per block edge of the source's storage (the unit it fetches and decodes at once), or 0 when it has no block
    /// structure (an in-memory grid). Only a hint for the order of batch reads (GEN-020); it never changes a value.
    fn block_cells(&self) -> u32 {
        0
    }
    /// The factor the source's elevations carry over the bake's own (WDEF-017): 1 for a bake, the body's relief scale for a [`ScaledLattice`].
    /// A stored result made from the source (the coupled run) names it in its key, so a scaled source never reads an unscaled run.
    fn relief_scale(&self) -> f64 {
        1.0
    }
    /// Whether the source only records which cells are asked for and answers placeholders (the footprint pass of a gathered batch): nothing read from it may be kept.
    fn records_reads(&self) -> bool {
        false
    }
    /// The class source the bake behind this source sampled (GEN-115), or none for the legacy generator's bake. A stored result made from the source (the coupled run, the coarse horizon)
    /// is keyed through a world that carries it, so a result of one field source is never read as another's (STRM-073).
    fn class_source(&self) -> Option<Arc<crate::bake::inputs::BakeInputs>> {
        None
    }
}

pub(crate) enum LatticeRef<'a> {
    Borrowed(&'a dyn LatticeSource),
    Owned(Arc<dyn LatticeSource + Send>),
}

impl LatticeRef<'_> {
    fn as_ref(&self) -> &dyn LatticeSource {
        match self {
            LatticeRef::Borrowed(r) => *r,
            LatticeRef::Owned(a) => a.as_ref(),
        }
    }
}

/// A lattice source with the elevation of every sample multiplied by the body's relief scale (WDEF-017): the exaggeration is part of the
/// generator's input, so heights, bounds, slopes, collision and picking all read one world. The other channels (climate, continent) are
/// the bake's own, so biomes and coasts stay where they are. The product is rounded to `f32` once; a scale of 1 passes the sample through.
pub struct ScaledLattice<'a> {
    inner: LatticeRef<'a>,
    scale: f64,
}

impl<'a> ScaledLattice<'a> {
    pub fn new(inner: &'a dyn LatticeSource, scale: f64) -> Self {
        Self { inner: LatticeRef::Borrowed(inner), scale }
    }
}

impl ScaledLattice<'static> {
    /// Owns an `Arc<dyn LatticeSource + Send>` so a built height field can live `'static` and be shared across threads (`Arc<dyn HeightField>`).
    pub fn new_owned(inner: Arc<dyn LatticeSource + Send>, scale: f64) -> Self {
        Self { inner: LatticeRef::Owned(inner), scale }
    }
}

impl LatticeSource for ScaledLattice<'_> {
    fn res(&self) -> u32 {
        self.inner.as_ref().res()
    }

    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let mut s = self.inner.as_ref().at(face, i, j)?;
        if self.scale != 1.0 {
            s.elevation_m = (f64::from(s.elevation_m) * self.scale) as f32;
        }
        Ok(s)
    }

    fn elevation_at(&self, face: Face, i: u32, j: u32) -> Result<f32, ReadError> {
        let mut e = self.inner.as_ref().elevation_at(face, i, j)?;
        if self.scale != 1.0 {
            e = (f64::from(e) * self.scale) as f32;
        }
        Ok(e)
    }

    fn block_cells(&self) -> u32 {
        self.inner.as_ref().block_cells()
    }

    fn relief_scale(&self) -> f64 {
        self.scale * self.inner.as_ref().relief_scale()
    }

    fn records_reads(&self) -> bool {
        self.inner.as_ref().records_reads()
    }
}

/// A [`GlobalGrid`] as a lattice source.
pub struct GridSource<'a>(pub &'a GlobalGrid);

impl LatticeSource for GridSource<'_> {
    fn res(&self) -> u32 {
        self.0.res
    }

    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        if i > self.0.res || j > self.0.res {
            return Err(ReadError::Source(format!("vertex ({i}, {j}) of a {}-cell grid", self.0.res)));
        }
        Ok(self.0.at(face, i, j))
    }
}

/// `a (1 - w) + b w` for exact dyadic `w`: the edge-symmetric form of ADR 0027 point 3 (the same two products added in
/// either order when a face edge is read from the other face, where the neighbours swap and `w` becomes `1 - w`).
fn blend(a: f64, b: f64, w: f64) -> f64 {
    a * (1.0 - w) + b * w
}

fn blend_samples(a: &GlobalSample, b: &GlobalSample, w: f64) -> [f64; 4] {
    [
        blend(f64::from(a.continent), f64::from(b.continent), w),
        blend(f64::from(a.elevation_m), f64::from(b.elevation_m), w),
        blend(f64::from(a.temperature_c), f64::from(b.temperature_c), w),
        blend(f64::from(a.precipitation_mm), f64::from(b.precipitation_mm), w),
    ]
}

/// Read the global field at integer position `(u, v)` of the lattice of `2^n_log2` cells per face edge (the sample index of
/// a tile: `x m + k`), by bilinear interpolation of the bake's own lattice (ADR 0027 points 2 to 5). The position is clamped
/// into `[0, 2^n_log2]` on both axes first (a halo beyond a face edge holds the edge value, point 4). Both lattices are
/// powers of two, so cell and weight come from the integer: with `s = n_log2 - log2 res`, `s >= 0` gives cell `u >> s` and weight
/// `(u mod 2^s) / 2^s`, and `s < 0` a lattice point (weight 0). Channels are blended in `f64` from the stored `f32` and
/// rounded to `f32` once.
pub fn read_lattice(src: &dyn LatticeSource, face: Face, u: i64, v: i64, n_log2: u32) -> Result<GlobalSample, ReadError> {
    let res = src.res();
    if res == 0 || !res.is_power_of_two() || n_log2 > 52 {
        return Err(ReadError::Shape(format!(
            "a reader needs a power-of-two bake resolution and at most 2^52 cells per face edge (res {res}, 2^{n_log2})"
        )));
    }
    let res_log2 = res.trailing_zeros();
    let n = 1i64 << n_log2;
    // A halo is at most one tile edge (ADR 0022), so at most one face edge of the lattice; a position farther out is a
    // caller that used the wrong lattice (a level or cell count off by one), not a halo.
    if !(-n..=2 * n).contains(&u) || !(-n..=2 * n).contains(&v) {
        return Err(ReadError::Shape(format!(
            "position ({u}, {v}) is more than one lattice edge outside a face lattice of 2^{n_log2} cells"
        )));
    }
    let (u, v) = (u.clamp(0, n), v.clamp(0, n));
    // Cell index and weight of one axis.
    let axis = |p: i64| -> (u32, f64) {
        if n_log2 >= res_log2 {
            let s = n_log2 - res_log2;
            let cell = (p >> s) as u32;
            let frac = (p & ((1i64 << s) - 1)) as f64 / (1u64 << s) as f64;
            (cell.min(res), if cell >= res { 0.0 } else { frac })
        } else {
            ((p << (res_log2 - n_log2)) as u32, 0.0)
        }
    };
    let ((i, wu), (j, wv)) = (axis(u), axis(v));
    blend_cell(src, face, i, j, wu, wv)
}

/// The bilinear blend of cell `(i, j)` of `face` with weights `(wu, wv)` (ADR 0027 point 3): the shared core of every read.
pub(crate) fn blend_cell(src: &dyn LatticeSource, face: Face, i: u32, j: u32, wu: f64, wv: f64) -> Result<GlobalSample, ReadError> {
    let res = src.res();
    // The far neighbour is read only when its weight is not zero: a lattice point is its own sample (a stored -0.0 stays -0.0,
    // an infinite or missing neighbour cannot change it) and reads touch no block they do not need.
    let i1 = if wu == 0.0 { i } else { (i + 1).min(res) };
    let j1 = if wv == 0.0 { j } else { (j + 1).min(res) };
    let a = src.at(face, i, j)?;
    let b = if i1 == i { a } else { src.at(face, i1, j)? };
    let c = if j1 == j { a } else { src.at(face, i, j1)? };
    let d = match (i1 == i, j1 == j) {
        (true, true) => a,
        (false, true) => b,
        (true, false) => c,
        (false, false) => src.at(face, i1, j1)?,
    };
    let (r0, r1) = (blend_samples(&a, &b, wu), blend_samples(&c, &d, wu));
    let ch = |k: usize| blend(r0[k], r1[k], wv) as f32;
    Ok(GlobalSample { continent: ch(0), elevation_m: ch(1), temperature_c: ch(2), precipitation_mm: ch(3) })
}

/// Read the global field at sample `(k, l)` of tile `tile` on a grid of `cells` cells per tile edge (`-cells..=2 cells`, a halo of
/// at most one tile edge, ADR 0022), by [`read_lattice`]: the tile's lattice index is `x cells + k` on a face lattice of `cells << level` cells.
pub fn read_tile_sample(src: &dyn LatticeSource, tile: TileId, cells: u32, k: i64, l: i64) -> Result<GlobalSample, ReadError> {
    if cells == 0 || !cells.is_power_of_two() {
        return Err(ReadError::Shape(format!("a tile grid needs a power-of-two number of cells, got {cells}")));
    }
    // The halo of a regional field is a fraction of the tile edge, at most one edge (ADR 0022): `-cells..=2 cells`.
    let m = i64::from(cells);
    if !(-m..=2 * m).contains(&k) || !(-m..=2 * m).contains(&l) {
        return Err(ReadError::Shape(format!("sample ({k}, {l}) is more than one tile edge outside a {cells}-cell tile")));
    }
    let n_log2 = u32::from(tile.level()) + cells.trailing_zeros();
    let (x, y) = (i64::from(tile.x()) * i64::from(cells), i64::from(tile.y()) * i64::from(cells));
    read_lattice(src, tile.face(), x + k, y + l, n_log2)
}

/// Read the global field at the unit direction `dir`: the face and face coordinates come from `direction_to_face`, the
/// position in the bake's lattice from the face coordinates in floating point, and the blend is [`read_lattice`]'s. A pure
/// function of `dir` (the same direction bits, the same value), which is what a direction-based height field needs: shared
/// border samples of tiles, also across faces, have identical direction bits (COORD-007) and so identical heights. Unlike
/// [`read_tile_sample`] its weights are not exact dyadic fractions and it is not bit-equal to a lattice read of the same
/// sample; a field uses one or the other, never both (ADR 0028).
pub fn read_direction(src: &dyn LatticeSource, map: &dyn FaceMapping, dir: Vec3) -> Result<GlobalSample, ReadError> {
    let at = locate_direction(src.res(), map, dir)?;
    blend_cell(src, at.face, at.i, at.j, at.wu, at.wv)
}

/// Version of the C1 elevation reader ([`read_elevation_c1`], GEN-107): the interpolant, the stencil and the rule beyond a face edge. The field
/// that reads with it folds it into its own key; changing any of them bumps it.
pub const READER_C1_VERSION: u32 = 2;

/// The most a [`read_elevation_c1`] value can leave the range of its sixteen lattice samples, as a share of that range, on each side: the
/// positive weights of the separable Catmull-Rom blend sum to at most 1.28125 (1 + 0.28125), and the weights sum to 1.
pub const C1_OVERSHOOT: f64 = 0.28125;

/// The factor on the largest difference of adjacent lattice samples (metres per cell) that bounds the slope of [`read_elevation_c1`]: 1.875 within a face
/// (the Catmull-Rom derivative is at most `0.125 + 1.25 + 0.125 = 1.5` times the largest of the three differences it spans, times 1.25 for the four rows),
/// rounded up to 2.25 for the stencil nodes beyond a face edge (interpolated in the neighbour face: the ghost lies one cell inside the neighbour and at most one cell
/// along the edge from the edge node, so its step is bounded by the neighbour's perpendicular plus parallel steps, 2.125 at an edge and 2.157 in a corner cell in the
/// sum form `du + dv` the bounds use). This needs the copies of an edge node on the two faces to be equal (the bake guarantees it): the bound takes the largest
/// step over every scanned face, the neighbour's included.
pub const C1_SLOPE_FACTOR: f64 = 2.25;

/// [`C1_SLOPE_FACTOR`] within a face, away from the ghosts of a face edge: 1.875 = 1.5 x 1.25, the derivative of the separable Catmull-Rom blend, per axis, in units of the largest difference of
/// adjacent samples along that axis in its stencil. Along the rows the derivative is `c1 d(-1) + c2 d(0) + c3 d(1)` with `c1 = (3 t^2 - 4 t + 1) / 2`, `c2 = (-6 t^2 + 6 t + 1) / 2`,
/// `c3 = (3 t^2 - 2 t) / 2`: the sum of their absolute values is at most 1.5 (at `t = 1/2`); the four rows' weights sum to 1 and their absolute values to at most `1 + t (1 - t)`, 1.25.
/// That is the derivation for the linear blend; with the capped tangents of GEN-215 the column pass is not linear in the rows, so the bound is not proven for the capped blend: the bounds tests (a capped
/// lattice, the fade zone) check it, and a randomized search found no read outside the slack.
pub const C1_SLOPE_IN_FACE: f64 = 1.875;

/// The four Catmull-Rom weights at `t` in `[0, 1]` for the samples at `-1, 0, 1, 2`. They sum to 1; at `t = 0` they are exactly `(0, 1, 0, 0)` and at
/// `t = 1` exactly `(0, 0, 1, 0)`, so a lattice point is its own sample.
pub(crate) fn catmull_rom(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [0.5 * (-t3 + 2.0 * t2 - t), 0.5 * (3.0 * t3 - 5.0 * t2 + 2.0), 0.5 * (-3.0 * t3 + 4.0 * t2 + t), 0.5 * (t3 - t2)]
}

/// The elevation of lattice node `(i, j)` of `face`, where the node may lie one cell beyond a face edge (a ghost: the far nodes of a stencil are skipped at weight zero): there it is the bilinear read
/// ([`read_direction`]) of the direction of the extended face coordinates, that is the neighbour face's own samples (at a cube corner the
/// third face's, on the diagonal beyond both edges).
pub(crate) fn c1_node(src: &dyn LatticeSource, map: &dyn FaceMapping, face: Face, i: i64, j: i64) -> Result<f64, ReadError> {
    let res = i64::from(src.res());
    if (0..=res).contains(&i) && (0..=res).contains(&j) {
        return Ok(f64::from(src.elevation_at(face, i as u32, j as u32)?));
    }
    let half = f64::from(src.res()) * 0.5;
    let d = face_to_direction(map, face, i as f64 / half - 1.0, j as f64 / half - 1.0);
    Ok(f64::from(read_direction(src, map, d)?.elevation_m))
}

/// The elevation at a unit direction by a C1 interpolant of the bake's lattice (GEN-107, GEN-215): the separable Catmull-Rom blend (with the capped tangents of GEN-215 beside a step near the datum) of the 4 x 4 samples around
/// the position (the interpolant passes through every sample, and its slope is continuous across every cell edge, which the bilinear [`read_direction`]'s
/// is not). Samples beyond a face edge come from the neighbour face ([`c1_node`]); the two faces' lattices are warped differently, so the ghost does not sit
/// on a vertex of the neighbour and the slope break across a face edge is reduced (about threefold in the tests), not removed. A node whose weight is exactly
/// zero is not read, so a lattice point is its own sample and reads touch no block they do not need. The value is rounded to `f32` once (a ghost node is the
/// neighbour's `f32` read, so it was rounded before). A pure function of
/// `dir`: a point on a face edge or a cube corner reads the same bits whichever face's coordinates it was given in.
pub fn read_elevation_c1(src: &dyn LatticeSource, map: &dyn FaceMapping, dir: Vec3) -> Result<f32, ReadError> {
    c1_blend(src, map, dir, None)
}

/// [`read_elevation_c1`] keeping the 4 x 4 stencils it loads in `cache` (owned by one field, `owner`; one thread): the samples of a tile and the six
/// stencil points of each sample fall in a few lattice cells, so the nodes and the ghosts are loaded once. The same values in the same arithmetic order:
/// the bits equal the plain read's. A source that only records reads (a footprint pass) bypasses the cache, so its footprint is never short.
pub fn read_elevation_c1_cached(
    src: &dyn LatticeSource,
    map: &dyn FaceMapping,
    dir: Vec3,
    cache: &mut StencilCache,
    owner: u64,
) -> Result<f32, ReadError> {
    if src.records_reads() {
        return c1_blend(src, map, dir, None);
    }
    c1_blend(src, map, dir, Some((cache, owner)))
}

/// Stencils of the C1 read kept for reuse: `(owner, face, i0, j0)` with the nodes loaded (a bit each of the sixteen) and their values.
pub struct StencilCache {
    entries: Vec<(u64, u8, i64, i64, u16, [f64; 16])>,
    next: usize,
}

const STENCIL_CACHE_ENTRIES: usize = 48;

impl StencilCache {
    pub fn new() -> StencilCache {
        StencilCache { entries: Vec::with_capacity(STENCIL_CACHE_ENTRIES), next: 0 }
    }
}

impl Default for StencilCache {
    fn default() -> Self {
        Self::new()
    }
}

fn c1_blend(
    src: &dyn LatticeSource,
    map: &dyn FaceMapping,
    dir: Vec3,
    mut cache: Option<(&mut StencilCache, u64)>,
) -> Result<f32, ReadError> {
    if src.res() < 2 {
        return Err(ReadError::Shape(format!("the C1 reader needs a bake of at least 2 cells per face edge (res {})", src.res())));
    }
    let at = locate_direction(src.res(), map, dir)?;
    let (wu, wv) = (catmull_rom(at.wu), catmull_rom(at.wv));
    let (i0, j0) = (i64::from(at.i) - 1, i64::from(at.j) - 1);
    // The nodes this position needs (a node of weight zero is not read).
    let mut need = 0u16;
    for (r, &w_row) in wv.iter().enumerate() {
        for (c, &w_col) in wu.iter().enumerate() {
            if w_row != 0.0 && w_col != 0.0 {
                need |= 1 << (r * 4 + c);
            }
        }
    }
    let slot = cache.as_mut().map(|(cache, owner)| {
        let key = (*owner, at.face.0, i0, j0);
        match cache.entries.iter().position(|e| (e.0, e.1, e.2, e.3) == key) {
            Some(k) => k,
            None => {
                let e = (key.0, key.1, key.2, key.3, 0u16, [0.0; 16]);
                if cache.entries.len() < STENCIL_CACHE_ENTRIES {
                    cache.entries.push(e);
                    cache.entries.len() - 1
                } else {
                    let k = cache.next;
                    cache.next = (cache.next + 1) % STENCIL_CACHE_ENTRIES;
                    cache.entries[k] = e;
                    k
                }
            }
        }
    });
    // The nodes of the stencil (a node of weight zero is not read).
    let mut node = [[0.0f64; 4]; 4];
    for (r, &w_row) in wv.iter().enumerate() {
        if w_row == 0.0 {
            continue;
        }
        for (c, &w_col) in wu.iter().enumerate() {
            if w_col == 0.0 {
                continue;
            }
            let bit = 1u16 << (r * 4 + c);
            node[r][c] = match (&mut cache, slot) {
                (Some((cache, _)), Some(k)) => {
                    if cache.entries[k].4 & bit == 0 {
                        let v = c1_node(src, map, at.face, i0 + c as i64, j0 + r as i64)?;
                        cache.entries[k].5[r * 4 + c] = v;
                        cache.entries[k].4 |= bit;
                    }
                    cache.entries[k].5[r * 4 + c]
                }
                _ => c1_node(src, map, at.face, i0 + c as i64, j0 + r as i64)?,
            };
        }
    }
    let value = blend_stencil(&node, at.wu, at.wv);
    debug_assert!(need != 0);
    Ok(value as f32)
}

/// The blend of a 4 x 4 stencil of samples (`node[row][column]`, rows along v, columns along u; a node of weight zero is not read and may hold anything) at the lattice position `(tu, tv)` inside
/// its cell: along u in each row, then along v through the four row values (the separable blend of GEN-107; GEN-215: a step-like interval takes the capped tangents; it is C1 across lattice lines,
/// and inside a cell its slope can jump where the cap changes regime, because the column pass takes its tangents from the row values). The reader and the
/// field's bounds ([`crate::terrain`]) use this one function, so a bound is over the value the read gives.
pub(crate) fn blend_stencil(node: &[[f64; 4]; 4], tu: f64, tv: f64) -> f64 {
    let (wu, wv) = (catmull_rom(tu), catmull_rom(tv));
    let mut rows = [0.0f64; 4];
    for (r, &w_row) in wv.iter().enumerate() {
        if w_row != 0.0 {
            rows[r] = blend_axis(&node[r], &wu, tu);
        }
    }
    blend_axis(&rows, &wv, tv)
}

/// The Catmull-Rom blend of four values by their weights, in the order and the arithmetic the reader has always had (a weight of zero is skipped; -0.0 is the identity of the sum, so a stored -0.0
/// at a lattice point reads back as -0.0).
fn cr_sum(v: &[f64; 4], w: &[f64; 4]) -> f64 {
    let mut s = -0.0;
    for (value, &weight) in v.iter().zip(w) {
        if weight != 0.0 {
            s += weight * value;
        }
    }
    s
}

/// The tangent knee and asymptote of [`capped_tangent`] where the node lies on a monotone passage (both adjacent differences have one sign), in multiples of the smaller difference: a Catmull-Rom
/// tangent up to `TANGENT_KNEE` times it is kept as it is (every smooth stretch of terrain), one beyond it is bent smoothly towards `TANGENT_LIMIT` times it, so that the Hermite interval beside a
/// step (a drop of hundreds of metres to a flat floor) cannot overshoot its end value by the Catmull-Rom's few percent of the step (GEN-215: the base read at the foot of a step undershot the floor
/// by up to 17 m).
pub const TANGENT_KNEE: f64 = 2.0;
/// See [`TANGENT_KNEE`].
pub const TANGENT_LIMIT: f64 = 3.0;
/// The same where the node is a local extremum or lies beside a flat one (the differences have opposite signs, or one is zero): the tangent points out of one of the intervals, so it is kept
/// small against the smaller difference or the interval overshoots its extremum node (the bottom of a valley on the floor undershot it by up to 0.4 m with the monotone limits alone).
pub const EXTREMUM_KNEE: f64 = 0.25;
/// See [`EXTREMUM_KNEE`].
pub const EXTREMUM_LIMIT: f64 = 0.5;
/// The height above the datum (the sea level of the lattice's elevations, 0) up to which the cap acts in full, and the height from which it does not act: the damage of an overshoot is a pit
/// beside the sea, where a floor is a floor (GEN-215); in the mountains the blend's ringing is part of the base and stays as it was. In between the cap fades by a smoothstep of the lowest of
/// the three nodes a tangent is made from, so the read stays C1 (both intervals of a node use the same tangent).
/// Earth-preset values (ADR 0108 point 1), like `EARTH_HEIGHT_BOUNDS`: they belong in the world definition (a relief-scale parameter), which has no holder for them yet.
pub const EARTH_C1_CAP_FULL_BELOW_M: f64 = 100.0;
/// See [`EARTH_C1_CAP_FULL_BELOW_M`].
pub const EARTH_C1_CAP_NONE_ABOVE_M: f64 = 400.0;

/// The tangent at `here` between `prev` and `next` (unit spacing): the Catmull-Rom tangent `(next - prev) / 2` when it is within the knee (`TANGENT_KNEE` or `EXTREMUM_KNEE` times the smaller adjacent
/// difference) or the nodes lie high above the datum, else the smooth cap `knee + (limit - knee) tanh(excess / (limit - knee))` (C1 in the tangent: the knee joins with slope 1) faded in by height, and
/// whether it was changed. A flat neighbour (difference 0) gives tangent 0.
fn capped_tangent(prev: f64, here: f64, next: f64) -> (f64, bool) {
    let m = 0.5 * (next - prev);
    let low = prev.min(here).min(next);
    let weight = 1.0 - planet_core::smoothstep(EARTH_C1_CAP_FULL_BELOW_M, EARTH_C1_CAP_NONE_ABOVE_M, low);
    if weight <= 0.0 {
        return (m, false);
    }
    let (dp, dn) = (here - prev, next - here);
    let s = dp.abs().min(dn.abs());
    let (k, l) = if dp * dn > 0.0 { (TANGENT_KNEE, TANGENT_LIMIT) } else { (EXTREMUM_KNEE, EXTREMUM_LIMIT) };
    let knee = k * s;
    let am = m.abs();
    if am <= knee {
        return (m, false);
    }
    let capped = if s == 0.0 {
        0.0
    } else {
        let width = (l - k) * s;
        m.signum() * (knee + width * libm::tanh((am - knee) / width))
    };
    (m + weight * (capped - m), true)
}

/// The blend of four values `v` (samples at -1, 0, 1, 2) at `t` in `[0, 1]` with the Catmull-Rom weights `w`: the Catmull-Rom value (the same bits as ever) unless one of the two tangents of the
/// interval is capped, then the cubic Hermite value with the capped tangents. A lattice point (`t` 0: the weights `(0, 1, 0, 0)`) is its own sample.
fn blend_axis(v: &[f64; 4], w: &[f64; 4], t: f64) -> f64 {
    // At a lattice point, or where a weight rounds to zero beside one (the node is not read): the weights' own sum.
    if w[0] == 0.0 || w[3] == 0.0 {
        return cr_sum(v, w);
    }
    let (m1, c1) = capped_tangent(v[0], v[1], v[2]);
    let (m2, c2) = capped_tangent(v[1], v[2], v[3]);
    if !c1 && !c2 {
        return cr_sum(v, w);
    }
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * v[1] + (t3 - 2.0 * t2 + t) * m1 + (-2.0 * t3 + 3.0 * t2) * v[2] + (t3 - t2) * m2
}

/// Where a direction falls in the bake's lattice: the face, the cell `(i, j)` (the lower corner vertex) and the exact weights of
/// the next vertex along each axis (ADR 0027 point 2; a weight of 0 means the far vertex is not read).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatticePos {
    /// The lattice's cells per face edge.
    pub res: u32,
    pub face: Face,
    pub i: u32,
    pub j: u32,
    pub wu: f64,
    pub wv: f64,
}

impl LatticePos {
    /// The vertices that carry a non-zero weight (ADR 0041 point 1): the lower corner always (its weight `(1 - wu)(1 - wv)` is
    /// positive), the others only when their axis weight is not zero. At most four, in the order `(i, j)`, `(i + 1, j)`,
    /// `(i, j + 1)`, `(i + 1, j + 1)`; `res` is the lattice resolution (a vertex never lies beyond it).
    pub fn weighted_vertices(&self, res: u32) -> ([(u32, u32); 4], usize) {
        let mut out = [(self.i, self.j); 4];
        let mut n = 1;
        let i1 = (self.i + 1).min(res);
        let j1 = (self.j + 1).min(res);
        if self.wu != 0.0 {
            out[n] = (i1, self.j);
            n += 1;
        }
        if self.wv != 0.0 {
            out[n] = (self.i, j1);
            n += 1;
        }
        if self.wu != 0.0 && self.wv != 0.0 {
            out[n] = (i1, j1);
            n += 1;
        }
        (out, n)
    }
}

/// The position of `dir` in the lattice of `res` cells per face edge: the face and face coordinates come from `direction_to_face`,
/// the lattice position from the face coordinates in floating point. [`read_direction`] reads at this position.
pub fn locate_direction(res: u32, map: &dyn FaceMapping, dir: Vec3) -> Result<LatticePos, ReadError> {
    if res == 0 || !res.is_power_of_two() {
        return Err(ReadError::Shape(format!("a reader needs a power-of-two bake resolution (res {res})")));
    }
    let (face, s, t) = planet_core::cube::direction_to_face(map, dir);
    // Face coordinates run over [-1, 1]; the bake's lattice has `res` cells over that range.
    let pos = |c: f64| ((c + 1.0) * 0.5 * f64::from(res)).clamp(0.0, f64::from(res));
    let axis = |p: f64| -> (u32, f64) {
        let cell = libm::floor(p) as u32;
        if cell >= res {
            (res, 0.0)
        } else {
            (cell, p - f64::from(cell))
        }
    };
    let ((i, wu), (j, wv)) = (axis(pos(s)), axis(pos(t)));
    Ok(LatticePos { res, face, i, j, wu, wv })
}

/// Interleave the bits of two block indices (Z order): blocks that are neighbours on the face are close in this order, so a
/// small cache holds the neighbours a border sample reads while a sweep moves on.
fn morton(x: u32, y: u32) -> u64 {
    let spread = |v: u32| {
        let mut v = u64::from(v);
        v = (v | v << 16) & 0x0000_ffff_0000_ffff;
        v = (v | v << 8) & 0x00ff_00ff_00ff_00ff;
        v = (v | v << 4) & 0x0f0f_0f0f_0f0f_0f0f;
        v = (v | v << 2) & 0x3333_3333_3333_3333;
        (v | v << 1) & 0x5555_5555_5555_5555
    };
    spread(x) | spread(y) << 1
}

fn cell_key(face: u8, i: u32, j: u32) -> u64 {
    u64::from(face) << 40 | u64::from(i) << 20 | u64::from(j)
}

/// Records the cells a footprint pass asks for and answers a placeholder (a footprint depends on the direction, never on a value).
struct Gather {
    res: u32,
    seen: Mutex<Vec<u64>>,
}

impl LatticeSource for Gather {
    fn res(&self) -> u32 {
        self.res
    }
    fn records_reads(&self) -> bool {
        true
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        self.seen.lock().expect("gather mutex").push(cell_key(face.0, i, j));
        Ok(GlobalSample { continent: 0.0, elevation_m: 0.0, temperature_c: 0.0, precipitation_mm: 0.0 })
    }
}

/// The samples (or the errors) of the cells a batch needs, fetched once from the real source in block order.
struct CellTable {
    res: u32,
    cells: Vec<(u64, Result<GlobalSample, ReadError>)>,
}

impl LatticeSource for CellTable {
    fn res(&self) -> u32 {
        self.res
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let key = cell_key(face.0, i, j);
        match self.cells.binary_search_by_key(&key, |c| c.0) {
            Ok(at) => self.cells[at].1.clone(),
            Err(_) => Err(ReadError::Source(format!("cell ({i}, {j}) of face {} was not in the batch's footprint", face.0))),
        }
    }
}

/// Whether `src` has the block structure a gathered batch uses and a batch is worth gathering (`min_dirs` directions at least).
fn gatherable(src: &dyn LatticeSource, n: usize, min_dirs: usize) -> bool {
    let (res, bc) = (src.res(), src.block_cells());
    // (`cell_key` packs a cell index into 20 bits; a small batch is not worth a gather.)
    !(bc == 0 || res == 0 || bc > res || !res.is_power_of_two() || res >= 1 << 20 || n < min_dirs)
}

/// The footprint pass: the distinct cells `footprint` reads for `dirs`, as (face, Z-order block, cell key) sorted by block;
/// `None` when `stop` was set meanwhile.
fn footprint_by_block(
    src: &dyn LatticeSource,
    dirs: &[Vec3],
    stop: &dyn Fn() -> bool,
    footprint: &dyn Fn(&dyn LatticeSource, Vec3),
    reach: Option<u32>,
    extra: Option<&ExtraReads>,
) -> Option<Vec<(u8, u64, u64)>> {
    if let Some(r) = reach {
        match footprint_hinted(src, dirs, stop, r) {
            Hinted::Done(mut keys) => {
                // The reads of `extra` (a tile's climate) join the hinted ones, taken exactly.
                if let Some(extra) = extra {
                    let gather = Gather { res: src.res(), seen: Mutex::new(Vec::new()) };
                    extra(&gather);
                    keys.extend(gather.seen.into_inner().expect("gather mutex"));
                }
                return Some(blocks_of(keys, src.res(), src.block_cells()));
            }
            Hinted::Stopped => return None,
            Hinted::Declined => {}
        }
    }
    let (res, bc) = (src.res(), src.block_cells());
    let gather = Gather { res, seen: Mutex::new(Vec::new()) };
    for (k, &d) in dirs.iter().enumerate() {
        if k % 64 == 0 && stop() {
            return None;
        }
        footprint(&gather, d);
    }
    let keys = gather.seen.into_inner().expect("gather mutex");
    Some(blocks_of(keys, res, bc))
}

/// The distinct cells `keys` as (face, Z-order block, cell key) sorted by block.
fn blocks_of(mut keys: Vec<u64>, res: u32, bc: u32) -> Vec<(u8, u64, u64)> {
    keys.sort_unstable();
    keys.dedup();
    // The block that holds a cell: the last block of a row holds the far edge as its own last sample.
    let last = res / bc - 1;
    let mut by_block: Vec<(u8, u64, u64)> = keys
        .iter()
        .map(|&k| {
            let (face, i, j) = ((k >> 40) as u8, ((k >> 20) & 0xf_ffff) as u32, (k & 0xf_ffff) as u32);
            (face, morton((i / bc).min(last), (j / bc).min(last)), k)
        })
        .collect();
    by_block.sort_unstable();
    by_block
}

/// The reads of a computation that joins the footprint of a batch (a tile's climate).
type ExtraReads<'a> = dyn Fn(&dyn LatticeSource) + 'a;

/// What [`footprint_hinted`] made of a batch.
enum Hinted {
    Done(Vec<u64>),
    Stopped,
    Declined,
}

/// The largest bounding box, in cells, of a batch whose footprint is taken from a hint.
const HINT_MAX_CELLS: u64 = 1 << 22;

/// The most cells a hinted footprint may hold per direction of the batch (plus 4,096): a batch with fewer directions than that is gathered exactly.
const HINT_CELLS_PER_DIRECTION: u64 = 4;

/// The footprint of a batch that is compact on one face, without running the reads of every direction: a superset made of the box of `reach` cells round
/// the cell each direction falls in (one more on the far side, for the vertex a bilinear read adds). The caller's reads (a gradient stencil) stay within
/// `reach` cells of the direction's own cell, so the box holds every cell they touch; the extra cells are the source's own samples and nobody reads them.
/// A batch that touches two faces, comes within `reach + 2` cells of a face edge (a read may cross it), is wider than [`HINT_MAX_CELLS`] or has a direction
/// the lattice cannot locate is declined: the exact footprint is taken then.
fn footprint_hinted(src: &dyn LatticeSource, dirs: &[Vec3], stop: &dyn Fn() -> bool, reach: u32) -> Hinted {
    let res = src.res();
    let margin = reach + 2;
    let mut face: Option<u8> = None;
    let (mut i0, mut i1, mut j0, mut j1) = (u32::MAX, 0u32, u32::MAX, 0u32);
    let mut cells: Vec<(u32, u32)> = Vec::new();
    for (k, &d) in dirs.iter().enumerate() {
        if k % 64 == 0 && stop() {
            return Hinted::Stopped;
        }
        // (A direction that is not a unit vector moves the stencil's reach: the exact footprint is taken.)
        if (d.dot(d) - 1.0).abs() > 1.0e-9 {
            return Hinted::Declined;
        }
        let Ok(at) = locate_direction(res, &planet_core::cube::TangentWarp, d) else { return Hinted::Declined };
        if face.is_some_and(|f| f != at.face.0) || at.i < margin || at.j < margin || at.i + margin > res || at.j + margin > res {
            return Hinted::Declined;
        }
        face = Some(at.face.0);
        if cells.last() != Some(&(at.i, at.j)) {
            cells.push((at.i, at.j));
        }
        (i0, i1, j0, j1) = (i0.min(at.i), i1.max(at.i), j0.min(at.j), j1.max(at.j));
    }
    let Some(face) = face else { return Hinted::Declined };
    // The bounding box of the boxes: `reach` before a cell and `reach + 1` after it.
    let side = 2 * u64::from(reach) + 2;
    let (w, h) = (u64::from(i1 - i0) + side, u64::from(j1 - j0) + side);
    if w * h > HINT_MAX_CELLS {
        return Hinted::Declined;
    }
    let mut mark = vec![false; (w * h) as usize];
    for &(i, j) in &cells {
        let (x, y) = (u64::from(i - i0), u64::from(j - j0));
        for dy in 0..side {
            let row = ((y + dy) * w + x) as usize;
            for m in &mut mark[row..row + side as usize] {
                *m = true;
            }
        }
    }
    // A sparse batch (a coarse tile: a few dozen cells apart) would gather far more cells than it reads: the exact footprint is cheaper then.
    let marked = mark.iter().filter(|&&m| m).count() as u64;
    if marked > HINT_CELLS_PER_DIRECTION * dirs.len() as u64 + 4096 {
        return Hinted::Declined;
    }
    let mut keys: Vec<u64> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if mark[(y * w + x) as usize] {
                // The box of a cell starts `reach` before it.
                keys.push(cell_key(face, (i0 + x as u32) - reach, (j0 + y as u32) - reach));
            }
        }
    }
    Hinted::Done(keys)
}

fn read_cell(src: &dyn LatticeSource, face: u8, k: u64) -> (u64, Result<GlobalSample, ReadError>) {
    (k, src.at(Face(face), ((k >> 20) & 0xf_ffff) as u32, (k & 0xf_ffff) as u32))
}

/// Evaluate `eval` on every direction of `dirs` and return the results in the caller's order (GEN-020). `eval(src, d)` is a
/// pure function of `d` that reads the lattice only through `src`; `footprint(src, d)` makes the same lattice reads as
/// `eval(src, d)` (it may skip the arithmetic that follows them).
///
/// When `src` has blocks (`block_cells() > 0`) the batch runs in two passes: the footprint of every direction is collected,
/// the distinct cells are read from `src` grouped by block (each block is touched by one run of reads, so it is decoded once
/// however small the source's cache), and `eval` then reads those cells from memory, in the caller's order. A cell is the
/// source's own sample, so every result is bit for bit what `eval(src, d)` returns. Without blocks (an in-memory grid) it is
/// the plain loop. `stop` is polled before each block, every 64 cells and every 64 samples; after it answers true nothing more
/// is read and the unfinished results are 0.0.
pub fn eval_gathered(
    src: &dyn LatticeSource,
    dirs: &[Vec3],
    stop: &dyn Fn() -> bool,
    footprint: &dyn Fn(&dyn LatticeSource, Vec3),
    reach: Option<u32>,
    eval: &dyn Fn(&dyn LatticeSource, Vec3) -> f64,
) -> Vec<f64> {
    eval_gathered_from(src, dirs, stop, footprint, reach, eval, 64)
}

/// [`eval_gathered`] together with `extra`, a computation that reads further lattice cells (a tile's climate, GEN-021): the cells
/// of `extra` join the footprint of the batch, so one gather reads the union grouped by block and every block of a tile is decoded
/// once however small the source's cache (GEN-020). `extra` is run once against a recording source and once against the table (or
/// against `src` when the batch is not gathered); its result is the one from the table. `stop` as in [`eval_gathered`]; when it
/// answers true the results are as there (0.0) and `extra` is run against what was read, so its result is then meaningless.
pub fn eval_gathered_with<R>(
    src: &dyn LatticeSource,
    dirs: &[Vec3],
    stop: &dyn Fn() -> bool,
    footprint: &dyn Fn(&dyn LatticeSource, Vec3),
    reach: Option<u32>,
    eval: &dyn Fn(&dyn LatticeSource, Vec3) -> f64,
    extra: &dyn Fn(&dyn LatticeSource) -> R,
) -> (Vec<f64>, R) {
    eval_gathered_indexed(src, dirs, stop, footprint, reach, &|s, _, d| eval(s, d), extra)
}

/// [`eval_gathered_with`] generalized to a per-index evaluator `eval(src, k, dirs[k]) -> T` (GEN-020, GEN-236): gathers every block touched
/// by `dirs` and `extra` once, then evaluates each direction once with its index so mixed-mode batches share one block-grouped gather.
pub(crate) fn eval_gathered_indexed<T: Clone + Default, R>(
    src: &dyn LatticeSource,
    dirs: &[Vec3],
    stop: &dyn Fn() -> bool,
    footprint: &dyn Fn(&dyn LatticeSource, Vec3),
    reach: Option<u32>,
    eval: &dyn Fn(&dyn LatticeSource, usize, Vec3) -> T,
    extra: &dyn Fn(&dyn LatticeSource) -> R,
) -> (Vec<T>, R) {
    let mut out = vec![T::default(); dirs.len()];
    if !gatherable(src, dirs.len(), 64) {
        for (k, &d) in dirs.iter().enumerate() {
            if k % 64 == 0 && stop() {
                break;
            }
            out[k] = eval(src, k, d);
        }
        return (out, extra(src));
    }
    let first = std::cell::Cell::new(true);
    let both = |g: &dyn LatticeSource, d: Vec3| {
        if first.replace(false) {
            let _ = extra(g);
        }
        footprint(g, d);
    };
    let Some(by_block) = footprint_by_block(
        src,
        dirs,
        stop,
        &both,
        reach,
        Some(&|g| {
            let _ = extra(g);
        }),
    ) else {
        return (out, extra(src));
    };
    let mut cells = Vec::with_capacity(by_block.len());
    for (n, &(face, block, k)) in by_block.iter().enumerate() {
        if (n == 0 || (by_block[n - 1].0, by_block[n - 1].1) != (face, block) || n % 64 == 0) && stop() {
            return (out, extra(src));
        }
        cells.push(read_cell(src, face, k));
    }
    cells.sort_unstable_by_key(|c| c.0);
    let table = CellTable { res: src.res(), cells };
    for (k, &d) in dirs.iter().enumerate() {
        if k % 64 == 0 && stop() {
            break;
        }
        out[k] = eval(&table, k, d);
    }
    (out, extra(&table))
}

/// [`eval_gathered`] gathering a batch of `min_dirs` directions or more (a smaller one is the plain loop).
fn eval_gathered_from(
    src: &dyn LatticeSource,
    dirs: &[Vec3],
    stop: &dyn Fn() -> bool,
    footprint: &dyn Fn(&dyn LatticeSource, Vec3),
    reach: Option<u32>,
    eval: &dyn Fn(&dyn LatticeSource, Vec3) -> f64,
    min_dirs: usize,
) -> Vec<f64> {
    let mut out = vec![0.0; dirs.len()];
    if !gatherable(src, dirs.len(), min_dirs) {
        for (k, &d) in dirs.iter().enumerate() {
            if k % 64 == 0 && stop() {
                break;
            }
            out[k] = eval(src, d);
        }
        return out;
    }
    let Some(by_block) = footprint_by_block(src, dirs, stop, footprint, reach, None) else { return out };
    let mut cells = Vec::with_capacity(by_block.len());
    for (n, &(face, block, k)) in by_block.iter().enumerate() {
        if (n == 0 || (by_block[n - 1].0, by_block[n - 1].1) != (face, block) || n % 64 == 0) && stop() {
            return out;
        }
        cells.push(read_cell(src, face, k));
    }
    cells.sort_unstable_by_key(|c| c.0);
    let table = CellTable { res: src.res(), cells };
    for (k, &d) in dirs.iter().enumerate() {
        if k % 64 == 0 && stop() {
            break;
        }
        out[k] = eval(&table, d);
    }
    out
}

/// [`eval_gathered`] on up to `threads` scoped threads (the plan builder's origin heights): the same results for every `threads`
/// (CON-14). The distinct blocks of the batch are dealt to the threads, each of which reads the cells of one block at a time
/// (so a block is still decoded once, however small the source's cache, and `threads` blocks are in flight at once); the
/// evaluation from the table is split over the threads in contiguous chunks. A batch of a few directions is gathered too (a
/// cold plan at altitude has tens of nodes whose footprints are hundreds of blocks). `threads` of 0 or 1 gathers on the calling thread.
pub fn eval_gathered_threads(
    src: &dyn LatticeSource,
    dirs: &[Vec3],
    stop: &(dyn Fn() -> bool + Sync),
    par: &dyn Par,
    footprint: &(dyn Fn(&dyn LatticeSource, Vec3) + Sync),
    reach: Option<u32>,
    eval: &(dyn Fn(&dyn LatticeSource, Vec3) -> f64 + Sync),
) -> Vec<f64> {
    let threads = par.threads();
    if threads <= 1 {
        return eval_gathered_from(src, dirs, stop, footprint, reach, eval, 2);
    }
    if !gatherable(src, dirs.len(), 2) {
        return crate::height::eval_chunked(dirs, stop, par, &|d| eval(src, d));
    }
    let out = vec![0.0; dirs.len()];
    let Some(by_block) = footprint_by_block(src, dirs, stop, footprint, reach, None) else { return out };
    // Contiguous runs of one (face, block).
    let mut groups: Vec<std::ops::Range<usize>> = Vec::new();
    for (n, b) in by_block.iter().enumerate() {
        match groups.last_mut() {
            Some(g) if (by_block[g.start].0, by_block[g.start].1) == (b.0, b.1) => g.end = n + 1,
            _ => groups.push(n..n + 1),
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let stopped = std::sync::atomic::AtomicBool::new(false);
    type Cells = Vec<(u64, Result<GlobalSample, ReadError>)>;
    let readers = threads.min(groups.len());
    let slots: Vec<std::sync::Mutex<Cells>> = (0..readers).map(|_| std::sync::Mutex::new(Vec::new())).collect();
    par.run(readers, &|slot| {
        let mut mine = Vec::new();
        'groups: loop {
            let g = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if g >= groups.len() {
                break;
            }
            if stop() {
                stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                break;
            }
            for (n, &(face, _, k)) in by_block[groups[g].clone()].iter().enumerate() {
                if n % 64 == 63 && stop() {
                    stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                    break 'groups;
                }
                mine.push(read_cell(src, face, k));
            }
        }
        *slots[slot].lock().expect("block read slot") = mine;
    });
    let parts: Vec<Cells> = slots.into_iter().map(|m| m.into_inner().expect("block read slot")).collect();
    // (A thread that saw the flag recorded it: the table may be partial, whatever the flag says now.)
    if stopped.load(std::sync::atomic::Ordering::Relaxed) || stop() {
        return out;
    }
    let mut cells: Vec<_> = parts.into_iter().flatten().collect();
    cells.sort_unstable_by_key(|c| c.0);
    let table = CellTable { res: src.res(), cells };
    crate::height::eval_chunked(dirs, stop, par, &|d| eval(&table, d))
}

/// The cells a set of reads needs, fetched once from a block-structured source in block order (GEN-020): a source of its own that
/// answers exactly those cells from memory.
pub struct GatheredCells(CellTable);

impl LatticeSource for GatheredCells {
    fn res(&self) -> u32 {
        self.0.res
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        self.0.at(face, i, j)
    }
}

/// Gather the cells `reads` takes from `src`: `reads(g)` is run once against a recording source (its results are ignored), the
/// distinct cells it touched are read from `src` grouped by block, so each block is decoded once however small the source's cache, and
/// the returned source answers them. `None` when `src` has no block structure (an in-memory grid): read it directly. Every cell is
/// the source's own sample, so a read through the table is bit for bit the read from `src`.
pub fn gather_cells(src: &dyn LatticeSource, reads: &dyn Fn(&dyn LatticeSource)) -> Option<GatheredCells> {
    if !gatherable(src, 1, 1) {
        return None;
    }
    let by_block = footprint_by_block(src, &[Vec3::new(0.0, 0.0, 0.0)], &|| false, &|g, _| reads(g), None, None)?;
    let mut cells: Vec<_> = by_block.iter().map(|&(face, _, k)| read_cell(src, face, k)).collect();
    cells.sort_unstable_by_key(|c| c.0);
    Some(GatheredCells(CellTable { res: src.res(), cells }))
}

/// A 64-bit hash of every bit of every channel of a grid, in face and row-major order, with the resolution and
/// [`GLOBAL_VERSION`]: the quick equality check of tests and the pinned known answer of a small bake.
pub fn grid_hash(g: &GlobalGrid) -> u64 {
    let mut words = Vec::with_capacity(g.len() * 2 + 2);
    words.push(u64::from(g.res));
    words.push(u64::from(GLOBAL_VERSION));
    for face in &g.faces {
        for s in face {
            words.push(u64::from(s.continent.to_bits()) << 32 | u64::from(s.elevation_m.to_bits()));
            words.push(u64::from(s.temperature_c.to_bits()) << 32 | u64::from(s.precipitation_mm.to_bits()));
        }
    }
    planet_core::hash::hash_u64s(g.seed, &words)
}

/// A channel of the global field as an image: the data products of the bake (report §16), one cube net per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Land in green, sea in blue, by continentalness.
    Continent,
    /// A hypsometric tint: deep blue to light blue below sea level, green, brown, white above.
    Elevation,
    /// Blue (cold) to red (hot), -40 to +35 degrees.
    Temperature,
    /// Tan (dry) to blue (wet), 0 to 3000 mm.
    Precipitation,
}

impl Channel {
    pub const ALL: [Channel; 4] = [Channel::Continent, Channel::Elevation, Channel::Temperature, Channel::Precipitation];

    pub fn name(self) -> &'static str {
        match self {
            Channel::Continent => "continent",
            Channel::Elevation => "elevation",
            Channel::Temperature => "temperature",
            Channel::Precipitation => "precipitation",
        }
    }
}

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn rgba(c: [f64; 3]) -> [u8; 4] {
    let q = |v: f64| libm::floor(v.clamp(0.0, 255.0) + 0.5) as u8;
    [q(c[0]), q(c[1]), q(c[2]), 255]
}

/// The colour of one sample in a channel's image.
pub fn colour(s: &GlobalSample, channel: Channel) -> [u8; 4] {
    match channel {
        Channel::Continent => {
            if s.is_land() {
                rgba(mix([90.0, 150.0, 70.0], [230.0, 230.0, 200.0], (f64::from(s.continent) - SEA_LEVEL_C) / 0.8))
            } else {
                rgba(mix([10.0, 40.0, 110.0], [70.0, 130.0, 200.0], (f64::from(s.continent) - SEA_LEVEL_C + 0.8) / 0.8))
            }
        }
        Channel::Elevation => {
            let e = f64::from(s.elevation_m);
            if e < 0.0 {
                rgba(mix([10.0, 30.0, 100.0], [110.0, 170.0, 220.0], (e + 5000.0) / 5000.0))
            } else if e < 1500.0 {
                rgba(mix([70.0, 140.0, 60.0], [170.0, 150.0, 90.0], e / 1500.0))
            } else {
                rgba(mix([170.0, 150.0, 90.0], [250.0, 250.0, 250.0], (e - 1500.0) / 4000.0))
            }
        }
        Channel::Temperature => rgba(mix([40.0, 70.0, 220.0], [230.0, 60.0, 40.0], (f64::from(s.temperature_c) + 40.0) / 75.0)),
        Channel::Precipitation => rgba(mix([200.0, 180.0, 120.0], [30.0, 80.0, 200.0], f64::from(s.precipitation_mm) / 3000.0)),
    }
}

/// The unfolded six-face cube net of one channel (4 by 3 faces of `res` pixels, the vertex at each cell's lower corner),
/// in the layout of [`crate::dump::face_net`]; pixels outside the six faces are `NET_BACKGROUND`.
pub fn product(grid: &GlobalGrid, channel: Channel) -> crate::dump::Rgba {
    use crate::dump::{NET_BACKGROUND, NET_CELLS};
    let cell = grid.res;
    let (w, h) = (cell * 4, cell * 3);
    let mut data = NET_BACKGROUND.repeat((w * h) as usize);
    for (f, &(cx, cy)) in NET_CELLS.iter().enumerate() {
        for py in 0..cell {
            for px in 0..cell {
                // Image rows run downwards, the t direction upwards.
                let c = colour(&grid.at(Face(f as u8), px, cell - 1 - py), channel);
                let i = (((cy * cell + py) * w + cx * cell + px) * 4) as usize;
                data[i..i + 4].copy_from_slice(&c);
            }
        }
    }
    crate::dump::Rgba { width: w, height: h, data }
}

/// An equirectangular map (longitude along x, latitude up; COORD's axes, so the poles are +-z) of one channel straight from [`sample`], `width` by `width / 2`
/// pixels: the picture people expect of a planet, and independent of the face grid.
pub fn equirect_product(seed: u64, width: u32, channel: Channel) -> crate::dump::Rgba {
    let height = (width / 2).max(1);
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for py in 0..height {
        let lat = (0.5 - (f64::from(py) + 0.5) / f64::from(height)) * core::f64::consts::PI;
        let (sl, cl) = (libm::sin(lat), libm::cos(lat));
        for px in 0..width {
            let lon = ((f64::from(px) + 0.5) / f64::from(width) - 0.5) * 2.0 * core::f64::consts::PI;
            // COORD's axes: +z the north pole, longitude 0 at +x, 90 degrees east at +y.
            let d = Vec3::new(cl * libm::cos(lon), cl * libm::sin(lon), sl);
            data.extend(colour(&sample(seed, d), channel));
        }
    }
    crate::dump::Rgba { width, height, data }
}

#[cfg(test)]
mod c1_slope_tests {
    use super::{catmull_rom, C1_SLOPE_IN_FACE};
    use planet_core::hash::SplitMix64;

    /// The separable Catmull-Rom blend of a 4 x 4 stencil, as `c1_blend` takes it (rows by `wv`, columns by `wu`).
    fn blend(p: &[[f64; 4]; 4], tu: f64, tv: f64) -> f64 {
        let (wu, wv) = (catmull_rom(tu), catmull_rom(tv));
        (0..4).map(|r| wv[r] * (0..4).map(|c| wu[c] * p[r][c]).sum::<f64>()).sum()
    }

    // spec: GEN-203
    #[test]
    fn the_c1_blend_slopes_stay_within_the_in_face_factor_of_the_adjacent_differences() {
        let mut rng = SplitMix64(203);
        let mut worst = 0.0f64;
        for round in 0..6000 {
            let mut p = [[0.0; 4]; 4];
            for (r, row) in p.iter_mut().enumerate() {
                for (c, v) in row.iter_mut().enumerate() {
                    *v = match round % 4 {
                        0 => 100.0 * rng.next_f64(),
                        1 => {
                            if (r + c) % 2 == 0 {
                                100.0
                            } else {
                                0.0
                            }
                        }
                        2 => {
                            if c >= 2 {
                                100.0
                            } else {
                                0.0
                            }
                        }
                        _ => {
                            if r == 1 && c == 1 {
                                100.0
                            } else {
                                0.0
                            }
                        }
                    };
                }
            }
            // the largest difference of adjacent samples along each axis of the stencil
            let (mut du, mut dv) = (0.0f64, 0.0f64);
            for r in 0..4 {
                for c in 0..4 {
                    if c < 3 {
                        du = du.max((p[r][c + 1] - p[r][c]).abs());
                    }
                    if r < 3 {
                        dv = dv.max((p[r + 1][c] - p[r][c]).abs());
                    }
                }
            }
            let (tu, tv, h) = (rng.next_f64(), rng.next_f64(), 1e-6);
            let sx = (blend(&p, (tu + h).min(1.0), tv) - blend(&p, (tu - h).max(0.0), tv)).abs() / (2.0 * h);
            let sy = (blend(&p, tu, (tv + h).min(1.0)) - blend(&p, tu, (tv - h).max(0.0))).abs() / (2.0 * h);
            if du > 0.0 {
                worst = worst.max(sx / du);
            }
            if dv > 0.0 {
                worst = worst.max(sy / dv);
            }
        }
        assert!(
            worst <= C1_SLOPE_IN_FACE,
            "the blend's slope reaches {worst} times the largest adjacent difference along its axis, the constant says {C1_SLOPE_IN_FACE}"
        );
        assert!(worst > 1.0, "the sweep reaches steep stencils ({worst})");
    }
}
