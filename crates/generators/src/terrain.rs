//! The terrain field: heights from the global bake plus local detail, a pure function of the direction (GEN-016, ADR 0028).
//!
//! `height(dir)` reads the global-coarse elevation at the direction ([`read_direction`]) and adds detail noise whose
//! amplitude follows the ground (rougher where it is high). There is one path from a direction to a height: tile samples,
//! tile centres, plan origins, camera clearance and cache-verify all call `height`, so the same world point has the same
//! bits whichever tile or consumer asks (COORD-007: shared border samples have identical direction bits). New implementation
//! id: no existing golden, plan snapshot or known answer moves.

use std::sync::Mutex;

use planet_core::cube::TangentWarp;
use planet_core::hash::hash_u64s;
use planet_core::Face;
use planet_core::Vec3;
use planet_world_def::{records_hash64, BodyId, GenContext, MissingNode, ReadRecord};

use crate::global::{blend_cell, read_direction, LatticeSource, GLOBAL_VERSION, MAX_ELEVATION_M};
use crate::height::{layer_noise, layer_noise_bounds, HeightField};

/// Bump whenever any output of this module changes (ADR 0006); it also covers [`GLOBAL_VERSION`] through the bake key.
pub const TERRAIN_VERSION: u32 = 1;
/// Names this implementation in cache keys (CON-07).
pub const TERRAIN_IMPLEMENTATION_ID: &str = "cpu-terrain-v1";

/// Domain tag of the detail lattice.
const LAYER_DETAIL: u64 = 0x5445_0001;
/// Lowest octave frequency of the detail (unit-sphere lattice cells per radius): a wavelength of about 600 km.
const DETAIL_BASE_FREQUENCY: f64 = 64.0;
const DETAIL_OCTAVES: u32 = 14;
/// Amplitude ratio between octaves; below 0.5 the slope contribution of the octaves decays instead of staying constant.
const DETAIL_PERSISTENCE: f64 = 0.45;
/// Largest detail amplitude in metres (high ground); the detail never exceeds it in magnitude.
pub const DETAIL_MAX_M: f64 = 300.0;
/// Detail amplitude over the ocean.
const DETAIL_OCEAN_M: f64 = 10.0;
/// Detail amplitude on lowland.
const DETAIL_LAND_M: f64 = 30.0;

/// Largest height the field takes in magnitude: the bake's elevation clamp plus the detail.
pub const MAX_ABS_HEIGHT_M: f64 = MAX_ELEVATION_M + DETAIL_MAX_M;

/// Face coordinates per radian, at most, over the extended region |u|, |v| <= 1.2 (face coordinates up to 1.14): the gradient
/// of the face coordinate `s = (4 / pi) atan(x / z)` on the unit sphere has magnitude `(4 / pi) / sqrt(1 - y^2)`, and `y^2`
/// is largest at the middle of the edge of the region, `1.44 / 2.44`: 1.99 there; 2 is used (ADR 0028 point 3).
const FACE_LIPSCHITZ: f64 = 2.0;
/// Most lattice cells a bounds query scans before it takes the global range.
const MAX_BOUNDS_CELLS: u64 = 4096;

use planet_core::smoothstep;

/// Detail amplitude in metres at a ground elevation: small over the ocean, growing over land and with height, at most
/// [`DETAIL_MAX_M`].
pub fn detail_amplitude_m(elevation_m: f64) -> f64 {
    if elevation_m <= 0.0 {
        DETAIL_OCEAN_M
    } else {
        DETAIL_LAND_M + (DETAIL_MAX_M - DETAIL_LAND_M) * smoothstep(0.0, 5000.0, elevation_m)
    }
}

/// Normalised detail noise in [-1, 1] at a direction.
fn detail_noise(seed: u64, dir: Vec3) -> f64 {
    let (mut sum, mut amp, mut norm, mut freq) = (0.0, 1.0, 0.0, DETAIL_BASE_FREQUENCY);
    for o in 0..DETAIL_OCTAVES {
        sum += amp * layer_noise(seed, LAYER_DETAIL, o, dir * freq);
        norm += amp;
        amp *= DETAIL_PERSISTENCE;
        freq *= 2.0;
    }
    sum / norm
}

/// The terrain field of one body over a baked global-coarse grid.
pub struct TerrainField<'a> {
    seed: u64,
    body: BodyId,
    inputs: u64,
    records: Vec<ReadRecord>,
    bake_key: [u8; 16],
    src: crate::global::ScaledLattice<'a>,
    /// The relief scale of the body (WDEF-017): the factor on the bake's elevation, which the bounds follow.
    relief: f64,
    /// The first read error of the bake, if any: `height` cannot return a `Result`, so a failed read gives NaN (never a
    /// plausible number) and the caller checks [`TerrainField::error`] after generating (a tile build or a verify does).
    error: Mutex<Option<String>>,
}

impl TerrainField<'_> {
    /// The first error reading the bake since the field was built, if any.
    pub fn error(&self) -> Option<String> {
        self.error.lock().expect("terrain error mutex").clone()
    }

    fn fail(&self, e: &crate::global::ReadError) {
        let mut slot = self.error.lock().expect("terrain error mutex");
        if slot.is_none() {
            *slot = Some(e.to_string());
        }
    }

    /// The largest height the field takes in magnitude at its relief scale (WDEF-017): the elevation clamp times the scale plus the largest detail.
    fn max_abs_height(&self) -> f64 {
        MAX_ELEVATION_M * self.relief + DETAIL_MAX_M
    }

    /// The ground elevation of the bake at a direction, without detail.
    pub fn base_elevation(&self, dir: Vec3) -> f64 {
        self.base_via(&self.src, dir)
    }

    fn base_via(&self, src: &dyn LatticeSource, dir: Vec3) -> f64 {
        match read_direction(src, &TangentWarp, dir) {
            Ok(s) => f64::from(s.elevation_m),
            Err(e) => {
                self.fail(&e);
                f64::NAN
            }
        }
    }
}

impl TerrainField<'_> {
    /// [`HeightField::height`] reading the lattice through `src`.
    fn height_via(&self, src: &dyn LatticeSource, dir: Vec3) -> f64 {
        let base = self.base_via(src, dir);
        base + detail_amplitude_m(base) * detail_noise(self.seed, dir)
    }
}

impl HeightField for TerrainField<'_> {
    fn height(&self, dir: Vec3) -> f64 {
        self.height_via(&self.src, dir)
    }

    /// The lattice cells of the whole batch are read once, grouped by bake block (GEN-020): the same values, in the caller's order.
    fn heights_until(&self, dirs: &[Vec3], stop: &dyn Fn() -> bool) -> Vec<f64> {
        let footprint = |g: &dyn LatticeSource, d: Vec3| {
            self.base_via(g, d);
        };
        crate::global::eval_gathered(&self.src, dirs, stop, &footprint, None, &|s, d| self.height_via(s, d))
    }

    /// [`HeightField::heights_until`] with the distinct blocks of the batch read on `threads` threads (GEN-020, LOD-009).
    fn heights_threaded_until(&self, dirs: &[Vec3], stop: &(dyn Fn() -> bool + Sync), par: &dyn planet_core::par::Par) -> Vec<f64> {
        let footprint = |g: &dyn LatticeSource, d: Vec3| {
            self.base_via(g, d);
        };
        crate::global::eval_gathered_threads(&self.src, dirs, stop, par, &footprint, None, &|s, d| self.height_via(s, d))
    }

    fn seed(&self) -> u64 {
        self.seed
    }

    /// The climate of the tile from the bake with the integer reader (ADR 0027, ADR 0039 point 2); a failed read is recorded like a
    /// height's (see [`TerrainField::error`]) and gives the zero texture.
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
        crate::climate::climate_version_word()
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
        let footprint = |g: &dyn LatticeSource, d: Vec3| {
            self.base_via(g, d);
        };
        let climate = |s: &dyn LatticeSource| match crate::climate::climate_tile_direct(s, id) {
            Ok(c) => c,
            Err(e) => {
                self.fail(&e);
                crate::climate::ClimateTexture::default()
            }
        };
        crate::global::eval_gathered_with(&self.src, dirs, stop, &footprint, None, &|s, d| self.height_via(s, d), &climate)
    }

    fn implementation_id(&self) -> &'static str {
        TERRAIN_IMPLEMENTATION_ID
    }

    fn version(&self) -> u32 {
        TERRAIN_VERSION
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

    /// The bounds of nested caps nest (LOD-012; `tests/bounds_monotone.rs`): the scan range and the noise bounds are monotone in the cap, and
    /// a cap that leaves its face or covers too many cells takes the global range, which contains every other.
    fn bounds_monotone(&self) -> bool {
        true
    }

    /// Bounds over a cap (ADR 0028 point 3): the minimum and maximum bake elevation over the lattice cells the cap can read,
    /// widened by one cell, plus and minus the largest detail. A cap that leaves its face, or covers more than
    /// [`MAX_BOUNDS_CELLS`] cells, takes the global range.
    fn height_bounds(&self, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        let global = (-self.max_abs_height(), self.max_abs_height());
        let scan = match scan_base(&self.src, centre, angular_radius, false) {
            Ok(Some(scan)) => scan,
            Ok(None) => return global,
            Err(err) => {
                self.fail(&err);
                return global;
            }
        };
        let (blo, bhi) = (scan.lo, scan.hi);
        // Detail: the amplitude is a nondecreasing function of the base elevation; the normalised noise has the bounds of
        // its octaves, summed with their weights.
        let (mut nlo, mut nhi, mut amp, mut norm, mut freq) = (0.0, 0.0, 1.0, 0.0, DETAIL_BASE_FREQUENCY);
        for o in 0..DETAIL_OCTAVES {
            let (l, h) = layer_noise_bounds(self.seed, LAYER_DETAIL, o, centre, angular_radius, freq);
            nlo += amp * l;
            nhi += amp * h;
            norm += amp;
            amp *= DETAIL_PERSISTENCE;
            freq *= 2.0;
        }
        let (nlo, nhi) = ((nlo / norm - 1e-9).max(-1.0), (nhi / norm + 1e-9).min(1.0));
        let (a_min, a_max) = (detail_amplitude_m(blo), detail_amplitude_m(bhi));
        let dlo = if nlo >= 0.0 { a_min * nlo } else { a_max * nlo };
        let dhi = if nhi >= 0.0 { a_max * nhi } else { a_min * nhi };
        // Margin for rounding in the blend and the sums (1e-6 m) and for the rounding of heights to f32 (twice the half-ulp,
        // 2^-23 of the magnitude, since meshes store f32): the bounds hold the f32-rounded heights too.
        let pad = |x: f64| 1e-6 + x.abs() * 1.2e-7;
        let (l, h) = (blo + dlo, bhi + dhi);
        ((l - pad(l)).max(global.0), (h + pad(h)).min(global.1))
    }
}

/// Cells added around the scanned window when the field reads the bake C1: the 4 x 4 stencil reaches one cell below and two above its cell, and a ghost beyond a
/// face edge (only ever one cell beyond it) is read in the neighbour face from the cell it falls in and one more.
const C1_PAD_CELLS: f64 = 3.0;

/// The range of the bake's elevation over a cap and the steepest lattice step on the way (see [`scan_base`]).
pub(crate) struct BaseScan {
    pub lo: f64,
    pub hi: f64,
    /// Largest difference of adjacent lattice samples along the two lattice axes, over every cell scanned (metres per cell).
    pub max_du: f64,
    pub max_dv: f64,
}

/// Bounds of the bake's elevation over the cap of `angular_radius` about `centre`, and the largest lattice steps of the
/// cells it reads (ADR 0028 point 3). `None`: the cap is too wide or leaves the scanned region, take the global range.
///
/// With `c1` the field reads the bake by [`crate::global::read_elevation_c1`] (GEN-107): the window grows by [`C1_PAD_CELLS`] cells (the 4 x 4 stencil
/// and the neighbour-face ghosts), and the range and the steps are taken over every scanned face together (a ghost is a value of the neighbour), the range
/// widened by [`crate::global::C1_OVERSHOOT`] of itself on each side and the steps scaled by [`crate::global::C1_SLOPE_FACTOR`].
pub(crate) fn scan_base(
    src: &dyn LatticeSource,
    centre: Vec3,
    angular_radius: f64,
    c1: bool,
) -> Result<Option<BaseScan>, crate::global::ReadError> {
    let res = src.res();
    if res == 0 || !angular_radius.is_finite() || angular_radius < 0.0 {
        return Ok(None);
    }
    // At res 2 a ghost sits two cells beyond the edge, in a face the scan does not visit: no C1 bounds below res 4 (the global range then).
    if c1 && res < 4 {
        return Ok(None);
    }
    // Face coordinates are Lipschitz (FACE_LIPSCHITZ) in the angle while they stay within 1.14 (u within 1.2). With a
    // reach `rw` of at most 0.1, every direction of the cap that lies in the cone of a face F is within `rw` of the
    // centre in F's (extended) coordinates, so the faces to scan are those whose extended coordinates of the centre
    // are within 1 + rw, and in each the rectangle centre +- rw clipped to the face holds every cap direction of F.
    let rw = FACE_LIPSCHITZ * angular_radius;
    if rw > 0.1 {
        return Ok(None);
    }
    let half = f64::from(res) * 0.5;
    let reach = rw * half + 1e-9;
    let pad = if c1 { C1_PAD_CELLS } else { 0.0 };
    // Per scanned face: its sample range, its largest steps, the anchor and the clamped anchor's lattice position.
    let mut scanned: Vec<(f64, f64, f64, f64, f64)> = Vec::new();
    // The face and lattice position of the one face a C1 cap lies well inside, for the tight range.
    let mut interior: Option<(Face, f64, f64)> = None;
    let mut cells = 0u64;
    for f in 0..6u8 {
        let face = Face(f);
        let w = centre.dot(face.normal());
        if w <= 0.0 {
            continue;
        }
        // The extended coordinate (`plane_to_face` clamps beyond the face): `(4 / pi) atan(u)`.
        let coord = |axis: Vec3| libm::atan(centre.dot(axis) / w) / core::f64::consts::FRAC_PI_4;
        let (s, t) = (coord(face.u_axis()), coord(face.v_axis()));
        if s.abs() > 1.0 + rw + pad / half + 1e-9 || t.abs() > 1.0 + rw + pad / half + 1e-9 {
            continue;
        }
        let (pu, pv) = ((s + 1.0) * half, (t + 1.0) * half);
        let clamp = |x: f64| x.clamp(0.0, f64::from(res));
        // C1: the window is the stencil's own span (one cell below the cap's first cell, two above its last) in the interior of a face; within the stencil's reach
        // of a face edge (ghosts of the neighbour) it takes the wide pad.
        let near_edge = c1
            && (pu - reach < C1_PAD_CELLS
                || pu + reach > f64::from(res) - C1_PAD_CELLS
                || pv - reach < C1_PAD_CELLS
                || pv + reach > f64::from(res) - C1_PAD_CELLS);
        let pad = if near_edge { pad } else { 0.0 };
        let (u0, u1, v0, v1) = (clamp(pu - reach - pad), clamp(pu + reach + pad), clamp(pv - reach - pad), clamp(pv + reach + pad));
        // Cells read: floor(u0) ..= floor(u1) and one more for the far neighbour of the blend, clamped to the lattice.
        let (lo_pad, hi_pad) = if c1 && !near_edge { (1u32, 2u32) } else { (0, 1) };
        let (i0, i1) = ((libm::floor(u0) as u32).saturating_sub(lo_pad), (libm::floor(u1) as u32 + hi_pad).min(res));
        let (j0, j1) = ((libm::floor(v0) as u32).saturating_sub(lo_pad), (libm::floor(v1) as u32 + hi_pad).min(res));
        let (w, h) = ((i1 - i0 + 1) as usize, (j1 - j0 + 1) as usize);
        cells += (w * h) as u64;
        if cells > MAX_BOUNDS_CELLS {
            return Ok(None);
        }
        let mut e = Vec::with_capacity(w * h);
        for j in j0..=j1 {
            for i in i0..=i1 {
                e.push(f64::from(src.elevation_at(face, i, j)?));
            }
        }
        let (flo, fhi) = (e.iter().copied().fold(f64::INFINITY, f64::min), e.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        // The blend is bilinear (C1: scaled by C1_SLOPE_FACTOR below) in the lattice position, so its slope along an axis is at most the largest difference of
        // adjacent samples along that axis. Every cap point of this face is within the rectangle's half-width (per
        // axis, in lattice units) of the anchor, the centre clamped to the face; the base elevation there is the
        // blend at the anchor (read from this face's own samples) plus or minus the slope times that half-width.
        let (mut du, mut dv) = (0.0f64, 0.0f64);
        for j in 0..h {
            for i in 0..w {
                if i + 1 < w {
                    du = du.max((e[j * w + i + 1] - e[j * w + i]).abs());
                }
                if j + 1 < h {
                    dv = dv.max((e[(j + 1) * w + i] - e[j * w + i]).abs());
                }
            }
        }
        let (au, av) = (clamp(pu), clamp(pv));
        let (ci, cj) = (libm::floor(au).min(f64::from(res)) as u32, libm::floor(av).min(f64::from(res)) as u32);
        let anchor = if c1 {
            // The anchor is the C1 read at the anchor position: its direction from the face coordinates.
            let d = planet_core::cube::face_to_direction(&planet_core::cube::TangentWarp, face, au / half - 1.0, av / half - 1.0);
            f64::from(crate::global::read_elevation_c1(src, &planet_core::cube::TangentWarp, d)?)
        } else {
            f64::from(blend_cell(src, face, ci, cj, au - f64::from(ci), av - f64::from(cj))?.elevation_m)
        };
        scanned.push((flo, fhi, du, dv, anchor));
        if c1 && !near_edge {
            interior = Some((face, pu, pv));
        }
    }
    // Bilinear: each face's interval from its own samples. C1: a stencil beside a face edge reads ghost nodes of the neighbour face, so the range and the
    // steps are taken over every scanned face together (the neighbour's window covers the ghosts' cells) and widened for the blend's overshoot and slope.
    let (mut g_lo, mut g_hi, mut g_du, mut g_dv) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64, 0.0f64);
    for &(flo, fhi, du, dv, _) in &scanned {
        g_lo = g_lo.min(flo);
        g_hi = g_hi.max(fhi);
        g_du = g_du.max(du);
        g_dv = g_dv.max(dv);
    }
    if c1 {
        // The C1 value is a combination of sixteen samples whose weights sum to 1 and whose negative weights sum to at most C1_OVERSHOOT.
        let range = g_hi - g_lo;
        // And the margin for the rounding of the value to f32 (the anchor side has its own below).
        let round = 1e-6 + 1.2e-7 * g_lo.abs().max(g_hi.abs());
        (g_lo, g_hi) = (g_lo - crate::global::C1_OVERSHOOT * range - round, g_hi + crate::global::C1_OVERSHOOT * range + round);
        (g_du, g_dv) = (g_du * crate::global::C1_SLOPE_FACTOR, g_dv * crate::global::C1_SLOPE_FACTOR);
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut max_du, mut max_dv) = (0.0f64, 0.0f64);
    for &(flo, fhi, du, dv, anchor) in &scanned {
        let (flo, fhi, du, dv) = if c1 { (g_lo, g_hi, g_du, g_dv) } else { (flo, fhi, du, dv) };
        // The anchor and the base at a cap point are both rounded to f32 by the blend: one ulp (2^-23 relative) apart at most
        // beyond the slope term.
        let spread = (du + dv) * reach * (1.0 + 1e-9) + 1e-6 + anchor.abs() * 2.4e-7;
        max_du = max_du.max(du);
        max_dv = max_dv.max(dv);
        lo = lo.min(flo.max(anchor - spread));
        hi = hi.max(fhi.min(anchor + spread));
    }
    // A cap well inside one face, small beside the lattice's cells: the read taken at fixed grids over its box, plus and minus the read's slope times the spacing (the intersection with the
    // range above: each is sound, and each nests with the cap, LOD-012).
    if let (true, [_], Some((face, pu, pv))) = (c1, scanned.as_slice(), interior) {
        if let Some((tlo, thi)) = tight_c1_range(src, face, pu, pv, reach)? {
            lo = lo.max(tlo);
            hi = hi.min(thi);
        }
    }
    if lo > hi {
        return Ok(None);
    }
    Ok(Some(BaseScan { lo, hi, max_du, max_dv }))
}

/// The grid spacings, in lattice cells, of [`tight_c1_range`]: a box of at most [`TIGHT_GRID_POINTS`] spacings takes the grid of that spacing.
const TIGHT_SPACINGS: [f64; 5] = [1.0 / 4.0, 1.0 / 8.0, 1.0 / 32.0, 1.0 / 128.0, 1.0 / 512.0];
/// The widest box, in spacings, a grid takes.
const TIGHT_GRID_POINTS: f64 = 24.0;

/// The range of the C1 read ([`crate::global::read_elevation_c1`]) over the box `[pu - reach, pu + reach] x [pv - reach, pv + reach]` of lattice positions of `face` (the cap's: `reach` as
/// [`scan_base`] has it), from the read at the points of fixed grids, plus and minus the read's slope times the spacing: the blend's slope along an axis is at most
/// [`crate::global::C1_SLOPE_IN_FACE`] times the largest difference of adjacent samples along it in the window of samples its stencils read, and a point of the box is within half a spacing of a
/// grid point along each axis. The grids are the multiples of each spacing (not grids of the cap), so the points of a cap are points of a cap that holds it, and every spacing whose grid the
/// cap's box is narrow enough for is taken (the intersection of nesting ranges nests). `None` where the box is too wide for the coarsest grid, or lies within the stencil's reach of a face's border.
fn tight_c1_range(
    src: &dyn LatticeSource,
    face: Face,
    pu: f64,
    pv: f64,
    reach: f64,
) -> Result<Option<(f64, f64)>, crate::global::ReadError> {
    let res = f64::from(src.res());
    let (u_lo, u_hi, v_lo, v_hi) = (pu - reach, pu + reach, pv - reach, pv + reach);
    let width = 2.0 * reach;
    if !(width.is_finite()) || u_lo < 3.0 || v_lo < 3.0 || u_hi > res - 4.0 || v_hi > res - 4.0 {
        return Ok(None);
    }
    let spacings: Vec<f64> = TIGHT_SPACINGS.iter().copied().filter(|h| width <= TIGHT_GRID_POINTS * h).collect();
    if spacings.is_empty() {
        return Ok(None);
    }
    // The samples the stencils of the points of the grids read: one below a point's cell and two above, and a grid point just outside the box can lie one cell beyond it.
    let (i0, j0, i1, j1) =
        (libm::floor(u_lo) as i64 - 2, libm::floor(v_lo) as i64 - 2, libm::floor(u_hi) as i64 + 3, libm::floor(v_hi) as i64 + 3);
    let w = (i1 - i0 + 1) as usize;
    let mut e = Vec::with_capacity(w * (j1 - j0 + 1) as usize);
    for j in j0..=j1 {
        for i in i0..=i1 {
            e.push(f64::from(src.elevation_at(face, i as u32, j as u32)?));
        }
    }
    let at = |i: i64, j: i64| e[(j - j0) as usize * w + (i - i0) as usize];
    let (mut dx, mut dy) = (0.0f64, 0.0f64);
    for j in j0..=j1 {
        for i in i0..=i1 {
            if i < i1 {
                dx = dx.max((at(i + 1, j) - at(i, j)).abs());
            }
            if j < j1 {
                dy = dy.max((at(i, j + 1) - at(i, j)).abs());
            }
        }
    }
    let scale = e.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    // The value is rounded to f32 (once, at the end of the blend), and the sums round: a margin as [`scan_base`]'s.
    let pad = 1e-6 + 2.4e-7 * scale;
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for h in spacings {
        let (ku0, ku1, kv0, kv1) =
            (libm::floor(u_lo / h) as i64, libm::ceil(u_hi / h) as i64, libm::floor(v_lo / h) as i64, libm::ceil(v_hi / h) as i64);
        let (mut g_lo, mut g_hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for kv in kv0..=kv1 {
            let y = kv as f64 * h;
            let j = libm::floor(y) as i64;
            for ku in ku0..=ku1 {
                let x = ku as f64 * h;
                let i = libm::floor(x) as i64;
                // The value the read gives (GEN-215's capped tangents included): the same blend of the same sixteen samples.
                let mut node = [[0.0f64; 4]; 4];
                for (r, row) in node.iter_mut().enumerate() {
                    for (c, v) in row.iter_mut().enumerate() {
                        *v = at(i - 1 + c as i64, j - 1 + r as i64);
                    }
                }
                let rows = crate::global::blend_stencil(&node, x - i as f64, y - j as f64);
                g_lo = g_lo.min(rows);
                g_hi = g_hi.max(rows);
            }
        }
        let slack = crate::global::C1_SLOPE_IN_FACE * (dx + dy) * 0.5 * h * (1.0 + 1e-9);
        lo = lo.max(g_lo - slack - pad);
        hi = hi.min(g_hi + slack + pad);
    }
    Ok(Some((lo, hi)))
}

/// Builds the [`TerrainField`] of a body from a definition and a baked grid.
#[derive(Clone, Copy, Debug, Default)]
pub struct TerrainGenerator;

impl TerrainGenerator {
    pub fn implementation_id(&self) -> &'static str {
        TERRAIN_IMPLEMENTATION_ID
    }

    pub fn version(&self) -> u32 {
        TERRAIN_VERSION
    }

    /// The field of `body` over `bake`: the seed is read through `ctx` (the world seed and the body's derived seed are
    /// recorded). `bake_key` is the 128-bit stage key of the bake (STRM-011): it enters the field's `inputs_hash` and is the
    /// source of its persistent height key, so a different bake re-keys every tile made from it. `ctx` must be fresh.
    pub fn field<'a>(
        &self,
        ctx: &GenContext,
        body: BodyId,
        bake: &'a dyn LatticeSource,
        bake_key: [u8; 16],
    ) -> Result<TerrainField<'a>, MissingNode> {
        self.field_scaled(ctx, body, crate::global::LatticeRef::Borrowed(bake), bake_key)
    }

    /// [`TerrainGenerator::field`] owning an `Arc<dyn LatticeSource + Send>` so the field lives `'static` and can be shared across threads.
    pub fn field_owned(
        &self,
        ctx: &GenContext,
        body: BodyId,
        bake: std::sync::Arc<dyn LatticeSource + Send>,
        bake_key: [u8; 16],
    ) -> Result<TerrainField<'static>, MissingNode> {
        self.field_scaled(ctx, body, crate::global::LatticeRef::Owned(bake), bake_key)
    }

    fn field_scaled<'a>(
        &self,
        ctx: &GenContext,
        body: BodyId,
        bake: crate::global::LatticeRef<'a>,
        bake_key: [u8; 16],
    ) -> Result<TerrainField<'a>, MissingNode> {
        assert!(ctx.reads().is_empty(), "a field is built from a fresh context: its key covers the whole read set of the context");
        let relief = ctx.relief_scale(body)?;
        let src = match bake {
            crate::global::LatticeRef::Borrowed(b) => crate::global::ScaledLattice::new(b, relief),
            crate::global::LatticeRef::Owned(b) => crate::global::ScaledLattice::new_owned(b, relief),
        };
        let seed = ctx.body_seed(body)?;
        let records = ctx.read_records();
        let half = |b: &[u8]| u64::from_le_bytes(b.try_into().expect("8 bytes"));
        let inputs = hash_u64s(
            0x7465_7272,
            &[records_hash64(&records), half(&bake_key[..8]), half(&bake_key[8..]), u64::from(GLOBAL_VERSION), u64::from(TERRAIN_VERSION)],
        );
        Ok(TerrainField { seed, body, inputs, records, bake_key, src, relief, error: Mutex::new(None) })
    }
}
