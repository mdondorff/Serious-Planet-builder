//! SPIKE-149 (S-Erosion-6 E1 and E3; branch `spike/o3-upscale`, never merged as it is): the runtime decode of the erosion layer's stored `L` (102 m) with the O3 levers, each on its own switch,
//! default off and then main's bits (the field's keys carry [`identity`], 0 while everything is off).
//!
//! The environment switches (the runtime's, read once):
//! - `PLANET_SPIKE_O3_ICBI` (1): an edge-directed read in place of GEN-188's monotone cubic: the monotone cubic plus a correction that is the same read averaged along the isophote (the contour of the
//!   stored change through the point), weighted by a bump that vanishes to second order on every cell-centre line, so the read keeps GEN-188's exactness at the centres and its C1 across the lines and
//!   only the cell interiors turn along the gullies. It is isophote-directed averaging in the spirit of ICBI (edge-directed, curvature-minimising), not Giachetti and Asuni's iteration: a point read has
//!   no 2x grid to iterate on.
//! - `PLANET_SPIKE_O3_WARP` (1): a continuous `f64` curl-noise warp of the lookup direction of the layer, 35 to 70 m, made from the 3D direction (no face seam), faded to 0 at the sea over
//!   [`crate::erosion_layer::COAST_FADE_M`] (the lake masks are not known to the field: the spike reports the lake rims instead). The bounds over a cap widen by the warp radius (LOD-008).
//! - `PLANET_SPIKE_O3_KERNEL4` (1): the layer read through a 4-cell kernel (the cubic B-spline over the 4 x 4 cells around the point, smoothing: not exact at the centres) and, with it, GEN-187's pin
//!   off (`PLANET_SPIKE_O3_NOPIN` 1 alone switches the pin off without the kernel).
//! - `PLANET_SPIKE_O3_CREASE` (metres, 0: off): GEN-109's band up to 450 m as slope- and curvature-conditioned downhill creases of that amplitude: ridged noise of 120 and 240 m averaged along the
//!   downhill direction over 450 m, strongest in concave places on slopes, 0 on flat floors (slope under 0.10) and at the sea.
//!
//! Everything is `f64` and `libm`, a pure function of the direction and the stored layer (CON-14).

use planet_core::hash::{hash_u64s, unit_f64};
use planet_core::Vec3;

use crate::erosion_layer::monotone_read;

/// The warp's radius and its smallest amplitude in metres (35 to 70 m).
pub const WARP_MAX_M: f64 = 70.0;
pub const WARP_MIN_M: f64 = 35.0;
/// The wavelength of the warp's noise in metres.
pub const WARP_WAVELENGTH_M: f64 = 1500.0;
/// The slope (rise over run) under which the creases are 0 (a flat floor) and the slope at which they are full.
pub const CREASE_FLAT_SLOPE: f64 = 0.10;
pub const CREASE_FULL_SLOPE: f64 = 0.35;
/// The wavelengths of the crease noise in metres, and the length over which it is averaged along the downhill direction (450 m).
pub const CREASE_WAVELENGTHS_M: [f64; 2] = [120.0, 240.0];
pub const CREASE_ALONG_M: f64 = 450.0;

/// The levers of the O3 runtime decode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct O3 {
    pub icbi: bool,
    pub warp: bool,
    pub kernel4: bool,
    pub nopin: bool,
    /// E2 (`PLANET_SPIKE_O3_RAISR`): the learned directional read of [`crate::o3_raisr`] in place of GEN-188's monotone cubic.
    pub raisr: bool,
    /// The crease amplitude in metres (0: off).
    pub crease_m: f64,
    /// Round 2 (E1): the edge-directed read on a 6 x 6 stencil that relaxes the cell-centre lines too (no bump; not exact at the centres).
    pub icbi2: bool,
    /// Round 2 (E1): the share of the edge-directed correction the second read applies (1: all of it).
    pub icbi2_mix: f64,
    /// Round 2 (E1): the warp's wavelength and its largest displacement in metres (its smallest is half).
    pub warp_wl_m: f64,
    pub warp_amp_m: f64,
    /// Round 2 (E3): the share of the 4-cell kernel in the layer read, the rest being GEN-188's monotone cubic (1: the first round's kernel; less shaves 200 to 400 m ridges less, and every
    /// mix reproduces a plane, which a narrower normalised kernel does not).
    pub kmix: f64,
    /// Round 2 (E3): the spacing in metres of the crease taps along the downhill line (0: the first round's five taps over 450 m), zig-zagged at +-18 degrees.
    pub tap_m: f64,
    /// Round 2 (E3): the creases are steered by the gradient of the base plus the smoothed change, not the base alone.
    pub steer_l: bool,
    /// Round 2 (E3, speed): with `steer_l`, the smoothed change's gradient comes from a memo of per-cell gradients (bilinear between four cell centres) instead of eight reads of the layer a vertex.
    pub steer_fast: bool,
}

impl Default for O3 {
    fn default() -> O3 {
        O3 {
            icbi: false,
            warp: false,
            kernel4: false,
            nopin: false,
            crease_m: 0.0,
            icbi2: false,
            icbi2_mix: 1.0,
            raisr: false,
            warp_wl_m: WARP_WAVELENGTH_M,
            warp_amp_m: WARP_MAX_M,
            kmix: 1.0,
            tap_m: 0.0,
            steer_l: false,
            steer_fast: false,
        }
    }
}

impl O3 {
    pub fn from_env() -> O3 {
        let get = |k: &str| std::env::var(k).ok().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
        let on = |k: &str| get(k).is_some_and(|v| v > 0.0);
        let kernel4 = on("PLANET_SPIKE_O3_KERNEL4");
        let icbi2 = on("PLANET_SPIKE_O3_ICBI2");
        O3 {
            icbi: on("PLANET_SPIKE_O3_ICBI") && !kernel4 && !icbi2,
            icbi2: icbi2 && !kernel4,
            icbi2_mix: get("PLANET_SPIKE_O3_ICBI2_MIX").unwrap_or(1.0).clamp(0.0, 1.0),
            raisr: on("PLANET_SPIKE_O3_RAISR") && !kernel4 && !on("PLANET_SPIKE_O3_ICBI") && !icbi2,
            warp_wl_m: get("PLANET_SPIKE_O3_WARP_WL").unwrap_or(WARP_WAVELENGTH_M).clamp(100.0, 5000.0),
            warp_amp_m: get("PLANET_SPIKE_O3_WARP_AMP").unwrap_or(WARP_MAX_M).clamp(1.0, 200.0),
            kmix: get("PLANET_SPIKE_O3_KMIX").unwrap_or(1.0).clamp(0.0, 1.0),
            tap_m: get("PLANET_SPIKE_O3_TAP").map_or(0.0, |t| if t > 0.0 { t.clamp(5.0, 112.5) } else { 0.0 }),
            steer_l: on("PLANET_SPIKE_O3_STEER_L"),
            steer_fast: get("PLANET_SPIKE_O3_STEER_L").is_some_and(|v| v >= 2.0),
            warp: on("PLANET_SPIKE_O3_WARP"),
            kernel4,
            // the 4-cell kernel switches the pin off (E3 as ordered) unless `PLANET_SPIKE_O3_PIN` keeps it (the unpinned detail's negative mean shifts a flat plain by metres: the coast)
            nopin: (kernel4 && !on("PLANET_SPIKE_O3_PIN")) || on("PLANET_SPIKE_O3_NOPIN"),
            crease_m: get("PLANET_SPIKE_O3_CREASE").unwrap_or(0.0).clamp(0.0, 50.0),
        }
    }

    pub fn is_off(&self) -> bool {
        *self == O3::default()
    }

    /// The levers as one word: 0 while every one is off, a hash of the values while any is on (it enters the field's keys).
    pub fn identity(&self) -> u64 {
        if self.is_off() {
            return 0;
        }
        hash_u64s(
            0x5e1e_0003_0149,
            &[
                u64::from(self.icbi),
                u64::from(self.warp),
                u64::from(self.kernel4),
                u64::from(self.nopin),
                self.crease_m.to_bits(),
                u64::from(self.icbi2),
                self.icbi2_mix.to_bits(),
                self.warp_wl_m.to_bits(),
                self.warp_amp_m.to_bits(),
                self.kmix.to_bits(),
                self.tap_m.to_bits(),
                u64::from(self.steer_l),
                u64::from(self.steer_fast),
                if self.raisr { crate::o3_raisr::table_id() } else { 0 },
            ],
        ) | 1
    }
}

static OVERRIDE_SET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static OVERRIDE: std::sync::Mutex<O3> = std::sync::Mutex::new(O3 {
    icbi: false,
    warp: false,
    kernel4: false,
    nopin: false,
    crease_m: 0.0,
    icbi2: false,
    icbi2_mix: 1.0,
    raisr: false,
    warp_wl_m: WARP_WAVELENGTH_M,
    warp_amp_m: WARP_MAX_M,
    kmix: 1.0,
    tap_m: 0.0,
    steer_l: false,
    steer_fast: false,
});

/// For tests only (nextest runs each test in its own process): the levers a process uses in place of the environment's; `None` goes back to the environment.
pub fn set_switches_for_tests(o: Option<O3>) {
    match o {
        Some(v) => {
            *OVERRIDE.lock().expect("the override") = v;
            OVERRIDE_SET.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        None => OVERRIDE_SET.store(false, std::sync::atomic::Ordering::SeqCst),
    }
}

/// The levers of this process (read once from the environment, or a test's override).
pub fn switches() -> O3 {
    if OVERRIDE_SET.load(std::sync::atomic::Ordering::Relaxed) {
        return *OVERRIDE.lock().expect("the override");
    }
    static S: std::sync::OnceLock<O3> = std::sync::OnceLock::new();
    *S.get_or_init(O3::from_env)
}

/// [`O3::identity`] of this process.
pub fn identity() -> u64 {
    switches().identity()
}

/// The water and its shore (D1 bar 4, final): a lever's change against main is 0 on every wet cell (ocean or lake) and on the 1-cell shore ring around them, and fades in from 0 to 1 across the cells 1 to 5
/// out from the water (about 450 m). The weight is read bilinearly from per-cell weights at the cell centres: a cell weighs 0 up to [`HALO_START_CELLS`] centre distances from a wet cell (the shore ring's
/// cells, 1.41 centre distances, and the corners' reach of a bilinear read inside them) and 1 from [`HALO_END_CELLS`] (5 cells out from the water's edge).
pub const HALO_CELLS: f64 = 1.0;
pub const HALO_START_CELLS: f64 = 3.0;
pub const HALO_END_CELLS: f64 = 6.0;
/// The search radius in cells around a cell for a wet cell.
pub const HALO_SEARCH_CELLS: i64 = 7;

type LakeMask = std::sync::Arc<dyn crate::lake_water::LakeMaskSource + Send + Sync>;

/// The registered mask and its epoch, always read and written together under one lock.
static LAKE_STATE: std::sync::RwLock<(Option<LakeMask>, u64)> = std::sync::RwLock::new((None, 0));

/// Registers the lake mask of the commit the viewer reads (the app calls it where it sets its lakes): the halo reads it. None: no lakes.
pub fn set_lake_mask(m: Option<LakeMask>) {
    let mut state = LAKE_STATE.write().expect("the lake mask");
    state.0 = m;
    state.1 += 1;
}

/// A number that changes whenever the registered mask does: a cache of weights is valid for one epoch.
pub fn lake_epoch() -> u64 {
    LAKE_STATE.read().expect("the lake mask").1
}

/// The registered lake mask, if any.
pub fn lake_mask() -> Option<LakeMask> {
    LAKE_STATE.read().expect("the lake mask").0.clone()
}

/// The registered mask and the epoch it was registered at, read together (a weight computed from the mask is cached under that epoch).
pub fn lake_mask_and_epoch() -> (Option<LakeMask>, u64) {
    let state = LAKE_STATE.read().expect("the lake mask");
    (state.0.clone(), state.1)
}

/// The lever weight of a cell from its water: `wet(i, j)` says whether cell `(i, j)` is ocean or lake. 0 when a wet cell lies within [`HALO_START_CELLS`] centre distances, rising by a smoothstep
/// to 1 at [`HALO_END_CELLS`], 1 when no wet cell lies within [`HALO_SEARCH_CELLS`]. A bilinear read of these weights at a point is 0 on every wet cell and on the 1-cell ring around them, and continuous.
pub fn cell_weight(wet: &mut dyn FnMut(i64, i64) -> bool, i: i64, j: i64) -> f64 {
    if wet(i, j) {
        return 0.0;
    }
    let mut nearest = f64::INFINITY;
    let r = HALO_SEARCH_CELLS;
    for dj in -r..=r {
        for di in -r..=r {
            let d2 = (di * di + dj * dj) as f64;
            if d2 == 0.0 || d2 >= nearest * nearest || d2 > (r as f64 + 0.5) * (r as f64 + 0.5) {
                continue;
            }
            if wet(i + di, j + dj) {
                nearest = libm::sqrt(d2);
                if nearest <= HALO_START_CELLS {
                    return 0.0;
                }
            }
        }
    }
    if !nearest.is_finite() {
        return 1.0;
    }
    let t = ((nearest - HALO_START_CELLS) / (HALO_END_CELLS - HALO_START_CELLS)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The cubic B-spline weights of the 4 samples around `t` in `[0, 1]` (between the second and third sample).
fn bspline_weights(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [(1.0 - t) * (1.0 - t) * (1.0 - t) / 6.0, (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0, (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0, t3 / 6.0]
}

/// The share-weighted 4-cell kernel read (E3): `mono + mix * (kernel4 - mono)`, `mix` 1 the kernel itself, 0 GEN-188.
pub fn kmix_read(p: [[f64; 4]; 4], fx: f64, fy: f64, mix: f64) -> f64 {
    let mono = monotone_read(p, fx, fy);
    if mix >= 1.0 {
        return kernel4_read(p, fx, fy);
    }
    mono + mix * (kernel4_read(p, fx, fy) - mono)
}

/// The 4-cell kernel read (E3): the tensor product of the cubic B-spline over the 4 x 4 cells `p[row][column]` around the point (`p[1][1]` the cell at the floor, `fx` and `fy` the offsets from it).
/// It is smoothing (the kernel is 4 cells wide and does not interpolate: a centre reads `(1 4 1)` of its row and column), C2, and lies within the range of the 16 cells.
pub fn kernel4_read(p: [[f64; 4]; 4], fx: f64, fy: f64) -> f64 {
    let (wx, wy) = (bspline_weights(fx), bspline_weights(fy));
    let mut v = 0.0;
    for (row, wr) in p.iter().zip(wy) {
        for (c, wc) in row.iter().zip(wx) {
            v += wr * wc * c;
        }
    }
    v
}

/// The bump that weights the edge-directed correction: `(4 fx (1 - fx))^2 (4 fy (1 - fy))^2`, 0 to second order on every cell-centre line (so the read is the monotone cubic's value and slope there)
/// and 1 at the middle of the cell.
fn bump(fx: f64, fy: f64) -> f64 {
    let (a, b) = (4.0 * fx * (1.0 - fx), 4.0 * fy * (1.0 - fy));
    a * a * b * b
}

/// The edge-directed read (E1): `mono + bump * (along - mono)` where `mono` is GEN-188's [`monotone_read`] and `along` its average at the point and at `+-0.5` cell along the isophote through it
/// (the direction perpendicular to the gradient of the stored change, from the central differences at the four corners of the cell, bilinear), weights `1 2 1`. The offset points stay in the
/// cell (clamped), and the result stays within the range of the 16 cells. Where the gradient vanishes the read is the monotone cubic.
pub fn icbi_read(p: [[f64; 4]; 4], fx: f64, fy: f64) -> f64 {
    let mono = monotone_read(p, fx, fy);
    let m = bump(fx, fy);
    if m <= 0.0 {
        return mono;
    }
    // The central differences of the four corners of the cell (p[1][1], p[1][2], p[2][1], p[2][2]).
    let gx = |r: usize, c: usize| 0.5 * (p[r][c + 1] - p[r][c - 1]);
    let gy = |r: usize, c: usize| 0.5 * (p[r + 1][c] - p[r - 1][c]);
    let bil =
        |f: &dyn Fn(usize, usize) -> f64| (1.0 - fy) * ((1.0 - fx) * f(1, 1) + fx * f(1, 2)) + fy * ((1.0 - fx) * f(2, 1) + fx * f(2, 2));
    let (dx, dy) = (bil(&gx), bil(&gy));
    let norm = libm::sqrt(dx * dx + dy * dy);
    let (lo, hi) = p.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &v| (l.min(v), h.max(v)));
    // The correction is weighted by `norm^2 / (norm^2 + eps^2)` (eps: a twentieth of the stencil's range), so it vanishes smoothly where the interpolated gradient does (no edge there: the direction
    // of the isophote is undefined at a zero of the gradient, and a hard cut would step).
    if norm.is_nan() || norm <= 0.0 {
        return mono;
    }
    let eps = 0.05 * (hi - lo).max(1e-12);
    let gate = norm * norm / (norm * norm + eps * eps);
    let m = m * gate;
    let (ux, uy) = (-dy / norm, dx / norm);
    // the step along the isophote is half a cell, shortened so that both points stay in the cell (a plane then reads as itself: both points lie on its contour)
    let room = |x: f64, u: f64| {
        if u > 1e-12 {
            (1.0 - x) / u
        } else if u < -1e-12 {
            x / -u
        } else {
            f64::INFINITY
        }
    };
    let h = 0.5f64.min(room(fx, ux)).min(room(fy, uy)).min(room(fx, -ux)).min(room(fy, -uy));
    let at = |s: f64| monotone_read(p, (fx + s * ux).clamp(0.0, 1.0), (fy + s * uy).clamp(0.0, 1.0));
    let along = 0.25 * at(-h) + 0.5 * mono + 0.25 * at(h);
    (mono + m * (along - mono)).clamp(lo, hi)
}

/// Round 2's edge-directed read (E1): GEN-188's monotone cubic `F` made continuous over a 6 x 6 stencil `p[row][col]` (cells `-2..=3` around the cell `(ii, jj)` at index 2; the point at
/// `(fx, fy)` in that cell), `F + gate * (along - F)` where `along` is the average of `F` at the point and at `+-0.5` cell along the contour through it (perpendicular to `F`'s gradient there, by
/// central differences). There is no bump: the contour reads cross the cell-centre lines, where the tabletops and the saddle pinches of the stored change sit, so the read is not exact at the centres
/// (the first round's was); it is continuous (`F` is, the direction is, the gate vanishes where the gradient does, and nothing in it depends on the cell the stencil was taken for). It is an average of
/// values of `F`, so it stays within the range of the cells those values come from.
pub fn icbi2_read(p: [[f64; 6]; 6], fx: f64, fy: f64) -> f64 {
    icbi2_mix_read(p, fx, fy, switches().icbi2_mix)
}

/// [`icbi2_read`] with the share of the correction.
pub fn icbi2_mix_read(p: [[f64; 6]; 6], fx: f64, fy: f64, mix: f64) -> f64 {
    // F at (x, y) in cell units relative to the cell `(ii, jj)`, x and y in [-0.5, 1.5]
    let f = |x: f64, y: f64| -> f64 {
        let (cx, cy) = ((libm::floor(x) as i64).clamp(-1, 1), (libm::floor(y) as i64).clamp(-1, 1));
        let mut q = [[0.0; 4]; 4];
        for (r, row) in q.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = p[(cy + 1) as usize + r][(cx + 1) as usize + c];
            }
        }
        monotone_read(q, (x - cx as f64).clamp(0.0, 1.0), (y - cy as f64).clamp(0.0, 1.0))
    };
    let here = f(fx, fy);
    let d = 0.05;
    let (gx, gy) = ((f(fx + d, fy) - f(fx - d, fy)) / (2.0 * d), (f(fx, fy + d) - f(fx, fy - d)) / (2.0 * d));
    let norm = libm::sqrt(gx * gx + gy * gy);
    if norm.is_nan() || norm <= 0.0 {
        return here;
    }
    // the gate's scale is a constant (0.1 m of the stored change per cell), not the stencil's range: the read must not depend on which cell's stencil it was made from
    let eps = 0.1;
    let gate = norm * norm / (norm * norm + eps * eps);
    let (ux, uy) = (-gy / norm, gx / norm);
    let h = 0.5;
    let along = 0.25 * f(fx - h * ux, fy - h * uy) + 0.5 * here + 0.25 * f(fx + h * ux, fy + h * uy);
    here + mix * gate * (along - here)
}

fn quintic(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Value noise in `[-1, 1]` of lattice `layer` at `p`, C2 (quintic interpolation), a pure function of the lattice hash.
fn vnoise(layer: u64, p: Vec3) -> f64 {
    let (fx, fy, fz) = (libm::floor(p.x), libm::floor(p.y), libm::floor(p.z));
    let (tx, ty, tz) = (quintic(p.x - fx), quintic(p.y - fy), quintic(p.z - fz));
    let (ix, iy, iz) = (fx as i64, fy as i64, fz as i64);
    let c = |dx: i64, dy: i64, dz: i64| {
        unit_f64(hash_u64s(0x0300_0149, &[layer, (ix + dx) as u64, (iy + dy) as u64, (iz + dz) as u64])) * 2.0 - 1.0
    };
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), tx);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), tx);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), tx);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), tx);
    lerp(lerp(x00, x10, ty), lerp(x01, x11, ty), tz)
}

/// The curl of a vector potential of three noises at `q`: divergence-free in 3D, by central differences.
fn curl3(q: Vec3) -> Vec3 {
    let h = 0.01;
    let d = |layer: u64, ax: Vec3| (vnoise(layer, q + ax * h) - vnoise(layer, q - ax * h)) / (2.0 * h);
    let (ex, ey, ez) = (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0));
    Vec3::new(d(3, ey) - d(2, ez), d(1, ez) - d(3, ex), d(2, ex) - d(1, ey))
}

/// The displacement in metres, a tangent vector of the unit direction `d` on a body of radius `radius_m`, of the warp of the layer's lookup (E1): curl noise of wavelength 1.5 km from the 3D position
/// (continuous across cube faces), tangent to the sphere, its magnitude below 70 m everywhere (35 to 70 m times a smooth gain, `x / sqrt(1 + x^2)` of the curl), times `fade` in `[0, 1]`.
pub fn warp_offset_m(d: Vec3, radius_m: f64, fade: f64) -> Vec3 {
    // (a NaN fade, from a failed read of the base, is no warp: the height is NaN by the read itself, and the field records the error)
    if fade.is_nan() || fade <= 0.0 {
        return Vec3::new(0.0, 0.0, 0.0);
    }
    let o3 = switches();
    let q = d * (radius_m / o3.warp_wl_m);
    let c = curl3(q);
    let tangent = c - d * c.dot(d);
    let v = tangent * 0.7;
    let mag = v.length();
    let unit = v * (1.0 / libm::sqrt(1.0 + mag * mag));
    let amplitude = 0.5 * o3.warp_amp_m + 0.5 * o3.warp_amp_m * (0.5 + 0.5 * vnoise(9, q * (1.0 / 3.0)));
    unit * (amplitude * fade)
}

/// The direction the layer is looked up at: `d` moved by the warp (`fade` 0 at the sea: `d` itself).
pub fn warp_direction(d: Vec3, radius_m: f64, fade: f64) -> Vec3 {
    let off = warp_offset_m(d, radius_m, fade);
    if off.length() == 0.0 {
        return d;
    }
    (d + off * (1.0 / radius_m)).normalized()
}

/// The smoothstep of `x` between `a` and `b`.
fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The weight of the creases from the slope (rise over run): 0 on flat floors, 1 on steep ground.
pub fn crease_slope_weight(slope: f64) -> f64 {
    smoothstep(CREASE_FLAT_SLOPE, CREASE_FULL_SLOPE, slope)
}

/// The weight of the creases from the curvature across the slope, `cn = (e+ + e- - 2 e) / (2 h slope)` (about 1 in a valley whose sides rise at the slope, 0 on a planar slope, negative on a ridge):
/// `0.25 + 0.75 (0.5 + 0.5 tanh(2 cn))`, so a ridge keeps a quarter and a valley all.
pub fn crease_curvature_weight(cn: f64) -> f64 {
    0.25 + 0.75 * (0.5 + 0.5 * libm::tanh(2.0 * cn))
}

/// The crease pattern at `d` in `[-1, 1]`: ridged noise of two wavelengths (120 and 240 m) of the 3D position averaged over 450 m along the unit tangent `along` (the downhill direction) in five
/// samples, so the grooves run down the slope; positive where a groove lies. Zero-mean-ish and continuous in `d` and `along`.
pub fn crease_pattern(d: Vec3, radius_m: f64, along: Vec3) -> f64 {
    let tap = switches().tap_m;
    let ridged = |p: Vec3| {
        let mut v = 0.0;
        for (k, (wl, w)) in CREASE_WAVELENGTHS_M.iter().zip([0.65, 0.35]).enumerate() {
            let n = vnoise(20 + k as u64, p * (radius_m / wl));
            let r = 1.0 - n.abs();
            v += w * (r * r * r);
        }
        v
    };
    let mut acc = 0.0;
    if tap > 0.0 {
        // round 2: taps `tap` m apart over 450 m along the line, each tap's direction turned by +-18 degrees from it in turn (a herring-bone), triangular weights
        let half = libm::floor(0.5 * CREASE_ALONG_M / tap) as i64;
        let across = d.cross(along).normalized();
        let (c18, s18) = (libm::cos(0.1 * core::f64::consts::PI), libm::sin(0.1 * core::f64::consts::PI));
        let mut total = 0.0;
        for k in -half..=half {
            let w = (half + 1 - k.abs()) as f64;
            let side = if k.rem_euclid(2) == 0 { 1.0 } else { -1.0 };
            let off = (along * c18 + across * (side * s18)) * (k as f64 * tap / radius_m);
            acc += w * ridged((d + off).normalized());
            total += w;
        }
        acc /= total;
    } else {
        for (k, w) in [(-2.0, 0.1), (-1.0, 0.2), (0.0, 0.4), (1.0, 0.2), (2.0, 0.1)] {
            let off = along * (k * 0.5 * CREASE_ALONG_M / radius_m);
            acc += w * ridged((d + off).normalized());
        }
    }
    // The ridged value lies in [0, 1] with mean about 0.2 after averaging; centre it and scale to [-1, 1].
    ((acc - 0.2) * 2.5).clamp(-1.0, 1.0)
}

/// SPIKE-149 diagnostics (PLANET_SPIKE_O3_STATS=1): counters of the water weights, printed every 5 s by a thread started with the first weight.
pub mod stats {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    pub static WEIGHTS: AtomicU64 = AtomicU64::new(0);
    pub static LAKE_AT: AtomicU64 = AtomicU64::new(0);
    pub static LAKE_NS: AtomicU64 = AtomicU64::new(0);
    pub static ELEV: AtomicU64 = AtomicU64::new(0);
    pub static ELEV_NS: AtomicU64 = AtomicU64::new(0);
    pub static RESETS: AtomicU64 = AtomicU64::new(0);
    pub static WEIGHT_NS: AtomicU64 = AtomicU64::new(0);
    /// Blocks the water halo certified free of water, and blocks it tried and could not (computed, not memo hits).
    pub static CERT_YES: AtomicU64 = AtomicU64::new(0);
    pub static CERT_NO: AtomicU64 = AtomicU64::new(0);
    /// The fast steering: gradients read from the memo, computed, and the points that fell back to the exact steering.
    pub static LG_HIT: AtomicU64 = AtomicU64::new(0);
    pub static LG_MISS: AtomicU64 = AtomicU64::new(0);
    pub static LG_NONE: AtomicU64 = AtomicU64::new(0);
    static STARTED: std::sync::Once = std::sync::Once::new();
    pub fn on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("PLANET_SPIKE_O3_STATS").is_ok())
    }
    pub fn start() {
        STARTED.call_once(|| {
            std::thread::spawn(|| loop {
                std::thread::sleep(std::time::Duration::from_secs(5));
                eprintln!(
                    "o3 stats: weights {} ({:.1} s), lake_at {} ({:.1} s), elevations {} ({:.1} s), memo resets {}, blocks dry {} not {}",
                    WEIGHTS.load(Relaxed),
                    WEIGHT_NS.load(Relaxed) as f64 * 1e-9,
                    LAKE_AT.load(Relaxed),
                    LAKE_NS.load(Relaxed) as f64 * 1e-9,
                    ELEV.load(Relaxed),
                    ELEV_NS.load(Relaxed) as f64 * 1e-9,
                    RESETS.load(Relaxed),
                    CERT_YES.load(Relaxed),
                    CERT_NO.load(Relaxed)
                );
            });
        });
    }
}

static CERT_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CERT_FORCED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the water halo's block certificate is off (`PLANET_SPIKE_O3_NOCERT=1`, or a test's override): the certificate only skips work, so the heights are the same bits either way.
pub fn cert_off() -> bool {
    if CERT_FORCED.load(std::sync::atomic::Ordering::Relaxed) {
        return CERT_OFF.load(std::sync::atomic::Ordering::Relaxed);
    }
    static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("PLANET_SPIKE_O3_NOCERT").is_ok_and(|v| v.trim() == "1"))
}

/// For tests only: the certificate off (`Some(true)`), on (`Some(false)`), or the environment's (`None`).
pub fn set_cert_off_for_tests(v: Option<bool>) {
    match v {
        Some(b) => {
            CERT_OFF.store(b, std::sync::atomic::Ordering::SeqCst);
            CERT_FORCED.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        None => CERT_FORCED.store(false, std::sync::atomic::Ordering::SeqCst),
    }
}
