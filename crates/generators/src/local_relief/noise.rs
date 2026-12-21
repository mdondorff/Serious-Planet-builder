//! The gradient noise, bases, domain warp and gullies of the local relief (GEN-232).
//!
//! Origins:
//! - the integer hash's finalizer is the published "lowbias32" parameter set (C. Wellons, hash-prospector, public domain; the same function as
//!   `crate::surface_material`'s);
//! - the gradient noise with the quintic fade and the 12 edge gradients padded to 16 is K. Perlin, "Improving Noise", SIGGRAPH 2002 (a published
//!   technique; own code with an analytic derivative);
//! - derivative damping and domain warping are known techniques of procedural terrain.

use super::band_weight;
use planet_world_def::relief::Basis;
use std::sync::OnceLock;

/// The 32-bit integer hash of a lattice point (wrapping i32 coordinates, so the GPU's i32 lattice gives the same bits).
pub fn hash3(x: i64, y: i64, z: i64, salt: u32) -> u32 {
    let mut h = (x as i32 as u32).wrapping_mul(0x8da6_b343)
        ^ (y as i32 as u32).wrapping_mul(0xd816_3841)
        ^ (z as i32 as u32).wrapping_mul(0xcb1a_b31f)
        ^ salt.wrapping_mul(0x9e37_79b9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

/// A hash in `[0, 1)`.
pub fn unit(h: u32) -> f64 {
    f64::from(h) / 4_294_967_296.0
}

/// The number of fixed rotations (octaves of every term draw from them by index).
pub const ROTATIONS: usize = 32;

/// The fixed rotation `k` (row-major 3x3): a unit quaternion from integer hashes. A pure function; the table is a pure cache.
pub fn rotation(k: usize) -> [f64; 9] {
    static TABLE: OnceLock<Vec<[f64; 9]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..ROTATIONS)
            .map(|i| {
                let q: Vec<f64> = (0..4).map(|c| unit(hash3(i as i64, c, 7, 0x0072_6f74)) * 2.0 - 1.0).collect();
                let l = libm::sqrt(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
                let (w, x, y, z) = (q[0] / l, q[1] / l, q[2] / l, q[3] / l);
                [
                    1.0 - 2.0 * (y * y + z * z),
                    2.0 * (x * y - w * z),
                    2.0 * (x * z + w * y),
                    2.0 * (x * y + w * z),
                    1.0 - 2.0 * (x * x + z * z),
                    2.0 * (y * z - w * x),
                    2.0 * (x * z - w * y),
                    2.0 * (y * z + w * x),
                    1.0 - 2.0 * (x * x + y * y),
                ]
            })
            .collect()
    })[k % ROTATIONS]
}

/// `m v` for a row-major 3x3 matrix.
pub(crate) fn mat_mul(m: &[f64; 9], v: [f64; 3]) -> [f64; 3] {
    [m[0] * v[0] + m[1] * v[1] + m[2] * v[2], m[3] * v[0] + m[4] * v[1] + m[5] * v[2], m[6] * v[0] + m[7] * v[1] + m[8] * v[2]]
}

/// `m^T v` for a row-major 3x3 matrix.
pub(crate) fn mat_t_mul(m: &[f64; 9], v: [f64; 3]) -> [f64; 3] {
    [m[0] * v[0] + m[3] * v[1] + m[6] * v[2], m[1] * v[0] + m[4] * v[1] + m[7] * v[2], m[2] * v[0] + m[5] * v[1] + m[8] * v[2]]
}

/// Scale of the gradient noise so its RMS is about 0.5 (measured over random points: the `perlin` test).
pub const PERLIN_SCALE: f64 = 1.85;

/// The proven bound N of [`perlin_cf`] (GEN-203): `PERLIN_SCALE` times 1.036354 (the maximum over the fraction and every corner's gradient choice),
/// rounded up.
pub const PERLIN_VALUE_BOUND: f64 = 1.9173;
/// Proven upper bound on the L2 gradient norm `|dn/dq|_2` of [`perlin_cf`] in lattice units (`plan::GRADIENT_NOISE_GRADIENT_RAW * PERLIN_SCALE = 3.80 * 1.85 = 7.03`, rounded up).
pub const PERLIN_GRAD_BOUND: f64 = 7.04;
/// Proven upper bound on the Hessian spectral norm `||d^2 n / dq^2||_2` of [`perlin_cf`] in lattice units (Frobenius upper bound `143.2`, rounded up).
pub const PERLIN_HESSIAN_BOUND: f64 = 150.0;

const GRADS: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [0.0, -1.0, -1.0],
];

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn dfade(t: f64) -> f64 {
    30.0 * t * t * (t - 1.0) * (t - 1.0)
}

/// Gradient noise at the lattice cell `c` and fraction `f` (in `[0, 1)`), with its derivative in lattice units: `(n, dn/dq)`.
pub fn perlin_cf(c: [i64; 3], f: [f64; 3], salt: u32) -> (f64, [f64; 3]) {
    let u = [fade(f[0]), fade(f[1]), fade(f[2])];
    let du = [dfade(f[0]), dfade(f[1]), dfade(f[2])];
    let mut n = 0.0;
    let mut d = [0.0; 3];
    for k in 0..8 {
        let o = [(k & 1) as i64, ((k >> 1) & 1) as i64, ((k >> 2) & 1) as i64];
        let g = GRADS[(hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], salt) & 15) as usize];
        let p = [f[0] - o[0] as f64, f[1] - o[1] as f64, f[2] - o[2] as f64];
        let v = g[0] * p[0] + g[1] * p[1] + g[2] * p[2];
        let w = |a: usize| if o[a] == 1 { u[a] } else { 1.0 - u[a] };
        let dw = |a: usize| if o[a] == 1 { du[a] } else { -du[a] };
        let (w0, w1, w2) = (w(0), w(1), w(2));
        n += w0 * w1 * w2 * v;
        d[0] += dw(0) * w1 * w2 * v + w0 * w1 * w2 * g[0];
        d[1] += w0 * dw(1) * w2 * v + w0 * w1 * w2 * g[1];
        d[2] += w0 * w1 * dw(2) * v + w0 * w1 * w2 * g[2];
    }
    (n * PERLIN_SCALE, [d[0] * PERLIN_SCALE, d[1] * PERLIN_SCALE, d[2] * PERLIN_SCALE])
}

/// Splits a lattice coordinate into its cell and fraction.
pub fn split(q: [f64; 3]) -> ([i64; 3], [f64; 3]) {
    let c = [libm::floor(q[0]), libm::floor(q[1]), libm::floor(q[2])];
    ([c[0] as i64, c[1] as i64, c[2] as i64], [q[0] - c[0], q[1] - c[1], q[2] - c[2]])
}

/// Gradient noise of octave rotation `rot` at world point `p` (metres) over a lattice of cell `cell_m`: value and derivative in 1/m (world frame).
pub fn perlin_world(p: [f64; 3], cell_m: f64, rot: usize, salt: u32) -> (f64, [f64; 3]) {
    let m = rotation(rot);
    let r = mat_mul(&m, p);
    let (c, f) = split([r[0] / cell_m, r[1] / cell_m, r[2] / cell_m]);
    let (n, dq) = perlin_cf(c, f, salt);
    let dw = mat_t_mul(&m, dq);
    (n, [dw[0] / cell_m, dw[1] / cell_m, dw[2] / cell_m])
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn tangent(v: [f64; 3], d: [f64; 3]) -> [f64; 3] {
    let k = v[0] * d[0] + v[1] * d[1] + v[2] * d[2];
    [v[0] - k * d[0], v[1] - k * d[1], v[2] - k * d[2]]
}

/// The salt of recipe `i`'s term `term`.
pub fn salt(seed: u64, i: usize, term: u32) -> u32 {
    (planet_core::hash::mix64(seed ^ ((i as u64) << 8) ^ u64::from(term)) & 0xffff_ffff) as u32
}

/// The most a gully corner's grooves turn off the fall line (radians).
pub const GULLY_TURN: f64 = 0.45;

/// The basis of a noise value and its derivative.
pub fn basis(b: Basis, n: f64, dn: [f64; 3]) -> (f64, [f64; 3]) {
    match b {
        Basis::Perlin => (n, dn),
        Basis::Billow => {
            let s = libm::sqrt(n * n + 0.01);
            (2.0 * s - 0.9, [2.0 * n / s * dn[0], 2.0 * n / s * dn[1], 2.0 * n / s * dn[2]])
        }
        Basis::Ridged => {
            let s = libm::sqrt(n * n + 0.01);
            (0.9 - 2.0 * s, [-2.0 * n / s * dn[0], -2.0 * n / s * dn[1], -2.0 * n / s * dn[2]])
        }
    }
}

/// A basis' value bounds `(lo, hi)` from the noise bound [`PERLIN_VALUE_BOUND`].
pub fn basis_bounds(b: Basis) -> (f64, f64) {
    let n = PERLIN_VALUE_BOUND;
    let top = 2.0 * libm::sqrt(n * n + 0.01) - 0.9;
    match b {
        Basis::Perlin => (-n, n),
        Basis::Billow => (-0.7, top),
        Basis::Ridged => (-top, 0.7),
    }
}

/// The gully profile of a blended wave in `[-1, 1]`: narrow V floors, broad rounded crests.
pub fn gully_profile(wave: f64) -> f64 {
    let t = (1.0 + wave) * 0.5;
    2.0 * libm::sqrt(t + 0.03) / libm::sqrt(1.03) - 1.0
}

/// The lower bound of [`gully_profile`] (at wave -1): `2 sqrt(0.03 / 1.03) - 1`; its upper bound is 1.
pub fn gully_profile_min() -> f64 {
    2.0 * libm::sqrt(0.03 / 1.03) - 1.0
}

/// One lattice term: its cell in metres, weight, rotation index and salt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Term {
    pub cell_m: f64,
    pub a: f64,
    pub rot: u32,
    pub salt: u32,
}

/// A noise recipe's terms: the warp's three reads, the octaves (with `1 / sqrt(sum a^2)`) and the gully octaves (with `1 / sum a`).
#[derive(Clone, Debug, PartialEq)]
pub struct NoiseRecipe {
    pub basis: Basis,
    pub amplitude_m: f64,
    pub damping: f64,
    pub warp_m: f64,
    pub warp: Vec<Term>,
    pub octaves: Vec<Term>,
    pub inv_norm: f64,
    pub gully_m: f64,
    pub gully_slope_deg: [f64; 2],
    pub gully: Vec<Term>,
    pub inv_gully_norm: f64,
}

/// The terms of recipe `i` from its table terms `t` and amplitude `amplitude_m`: warp terms (3) only when `warp_m > 0`; octaves from `wavelength_m`
/// divided by `lacunarity` while the cell is at least `min_wavelength_m` (every octave counts in the norm); gullies only when `gully_m > 0`.
pub fn noise_terms(seed: u64, i: usize, t: &planet_world_def::relief::NoiseTerms, amplitude_m: f64) -> NoiseRecipe {
    let warp = if t.warp_m > 0.0 {
        (0..3).map(|a| Term { cell_m: t.warp_wavelength_m, a: 1.0, rot: 24 + a, salt: salt(seed, i, 100 + a) }).collect()
    } else {
        Vec::new()
    };
    let mut octaves = Vec::new();
    let mut norm = 0.0;
    let mut a = 1.0;
    let mut cell = t.wavelength_m;
    let mut o = 0u32;
    while cell >= t.min_wavelength_m * 0.999 && o < 24 {
        octaves.push(Term { cell_m: cell, a, rot: o, salt: salt(seed, i, o) });
        norm += a * a;
        a *= t.gain;
        cell /= t.lacunarity;
        o += 1;
    }
    let mut gully = Vec::new();
    let mut gn = 0.0;
    let (mut ga, mut gc) = (1.0, t.gully_wavelength_m);
    if t.gully_m > 0.0 {
        for go in 0..t.gully_octaves {
            gully.push(Term { cell_m: gc, a: ga, rot: 16 + go, salt: salt(seed, i, 200 + go) });
            gn += ga;
            ga *= 0.5;
            gc *= 0.5;
        }
    }
    NoiseRecipe {
        basis: t.basis,
        amplitude_m,
        damping: t.damping,
        warp_m: t.warp_m,
        warp,
        octaves,
        inv_norm: if norm > 0.0 { 1.0 / libm::sqrt(norm) } else { 0.0 },
        gully_m: t.gully_m,
        gully_slope_deg: t.gully_slope_deg,
        gully,
        inv_gully_norm: if gn > 0.0 { 1.0 / gn } else { 0.0 },
    }
}

/// The noise relief of a recipe at a point, in metres: `p` the world point in metres, `d` the unit up direction, `grad` the frozen fall-line gradient
/// of the pre-relief surface (tangent, m/m). Returns `amplitude_m * fbm + gully`.
pub fn noise_value(r: &NoiseRecipe, p: [f64; 3], d: [f64; 3], grad: [f64; 3]) -> f64 {
    // Domain warp: a tangent displacement from three noise reads.
    let mut q = p;
    if !r.warp.is_empty() {
        let mut w = [0.0; 3];
        for (a, t) in r.warp.iter().enumerate() {
            w[a] = perlin_world(p, t.cell_m, t.rot as usize, t.salt).0;
        }
        let w = tangent(w, d);
        q = [q[0] + r.warp_m * w[0], q[1] + r.warp_m * w[1], q[2] + r.warp_m * w[2]];
    }
    // fBm with derivative damping.
    let mut sum = 0.0;
    let mut slope = [0.0; 3];
    for t in &r.octaves {
        let (n, dn) = perlin_world(q, t.cell_m, t.rot as usize, t.salt);
        let (v, dv) = basis(r.basis, n, dn);
        let dv = tangent(dv, d);
        let damp = 1.0 / (1.0 + r.damping * (slope[0] * slope[0] + slope[1] * slope[1] + slope[2] * slope[2]));
        sum += t.a * v * damp;
        for k in 0..3 {
            slope[k] += r.amplitude_m * t.a * dv[k] * damp;
        }
    }
    let fbm = 2.0 * sum * r.inv_norm;
    // Gullies along the fall line: cosine waves across it, one per corner of a rotated lattice, blended by the corners' fade weights.
    let mut gully = 0.0;
    let g = grad;
    let gl = libm::sqrt(g[0] * g[0] + g[1] * g[1] + g[2] * g[2]);
    let gully_share = if r.gully.is_empty() || gl <= 1e-9 {
        0.0
    } else {
        smoothstep(r.gully_slope_deg[0], r.gully_slope_deg[1], libm::atan(gl).to_degrees())
    };
    if gully_share > 0.0 {
        let fall = [-g[0] / gl, -g[1] / gl, -g[2] / gl];
        let across = [d[1] * fall[2] - d[2] * fall[1], d[2] * fall[0] - d[0] * fall[2], d[0] * fall[1] - d[1] * fall[0]];
        for t in &r.gully {
            let m = rotation(t.rot as usize);
            let qq = mat_mul(&m, q);
            let (c, f) = split([qq[0] / t.cell_m, qq[1] / t.cell_m, qq[2] / t.cell_m]);
            let ac = mat_mul(&m, across);
            let af = mat_mul(&m, fall);
            let u = [fade(f[0]), fade(f[1]), fade(f[2])];
            let mut wave = 0.0;
            for k in 0..8 {
                let o = [(k & 1) as i64, ((k >> 1) & 1) as i64, ((k >> 2) & 1) as i64];
                let h = hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], t.salt);
                // each corner's grooves turn up to GULLY_TURN off the fall line and take their own spacing, so the blend is no corrugation
                let ha = hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], t.salt ^ 0x5151);
                let ang = (f64::from(ha & 0xffff) / 65536.0 * 2.0 - 1.0) * GULLY_TURN;
                let freq = 0.75 + 0.55 * (f64::from(ha >> 16) / 65536.0);
                let (ca, sa) = (libm::cos(ang), libm::sin(ang));
                let dirk = [ac[0] * ca + af[0] * sa, ac[1] * ca + af[1] * sa, ac[2] * ca + af[2] * sa];
                let off = [f[0] - o[0] as f64, f[1] - o[1] as f64, f[2] - o[2] as f64];
                let along = (off[0] * dirk[0] + off[1] * dirk[1] + off[2] * dirk[2]) * freq;
                let phase = unit(h) * core::f64::consts::TAU;
                let w = |a: usize| if o[a] == 1 { u[a] } else { 1.0 - u[a] };
                wave += w(0) * w(1) * w(2) * libm::cos(core::f64::consts::TAU * along + phase);
            }
            gully += t.a * gully_profile(wave);
        }
        gully = gully * r.inv_gully_norm * r.gully_m * gully_share;
    }
    r.amplitude_m * fbm + gully
}

/// Whether any noise or gully octave of `r` has `band_weight > 0` at `spacing_m` (GEN-236).
pub fn noise_has_active_terms(r: &NoiseRecipe, spacing_m: f64) -> bool {
    r.octaves.iter().any(|t| band_weight(t.cell_m, spacing_m) > 0.0) || r.gully.iter().any(|t| band_weight(t.cell_m, spacing_m) > 0.0)
}

/// Whether every noise and gully octave of `r` has `band_weight == 1` at `spacing_m` (GEN-236).
pub fn noise_is_full_band(r: &NoiseRecipe, spacing_m: f64) -> bool {
    r.octaves.iter().all(|t| band_weight(t.cell_m, spacing_m) >= 1.0) && r.gully.iter().all(|t| band_weight(t.cell_m, spacing_m) >= 1.0)
}

/// Band-limited noise relief at `spacing_m` with single-pass parent band `2 * spacing_m` (GEN-236).
/// Returns `(own, parent)` where `parent` is `0.0` when `want_parent` is false.
/// Bit-exact with [`noise_value`] where every octave has weight 1, and `parent` equals `own` at `2 * spacing_m` bit for bit.
pub fn noise_value_band(r: &NoiseRecipe, p: [f64; 3], d: [f64; 3], grad: [f64; 3], spacing_m: f64, want_parent: bool) -> (f64, f64) {
    if !noise_has_active_terms(r, spacing_m) {
        return (0.0, 0.0);
    }
    let parent_spacing_m = 2.0 * spacing_m;
    if want_parent {
        if noise_is_full_band(r, parent_spacing_m) {
            let v = noise_value(r, p, d, grad);
            return (v, v);
        }
    } else if noise_is_full_band(r, spacing_m) {
        return (noise_value(r, p, d, grad), 0.0);
    }
    // Domain warp runs once at unmodified coordinates whenever any octave or gully is active.
    let mut q = p;
    if !r.warp.is_empty() {
        let mut w = [0.0; 3];
        for (a, t) in r.warp.iter().enumerate() {
            w[a] = perlin_world(p, t.cell_m, t.rot as usize, t.salt).0;
        }
        let w = tangent(w, d);
        q = [q[0] + r.warp_m * w[0], q[1] + r.warp_m * w[1], q[2] + r.warp_m * w[2]];
    }
    // Single-pass fBm with derivative damping for child (s) and parent (2s).
    let (mut sum_c, mut sum_p) = (0.0, 0.0);
    let (mut slope_c, mut slope_p) = ([0.0; 3], [0.0; 3]);
    for t in &r.octaves {
        let wc = band_weight(t.cell_m, spacing_m);
        if wc <= 0.0 {
            continue;
        }
        let (n, dn) = perlin_world(q, t.cell_m, t.rot as usize, t.salt);
        let (v, dv) = basis(r.basis, n, dn);
        let dv = tangent(dv, d);
        let damp_c = 1.0 / (1.0 + r.damping * (slope_c[0] * slope_c[0] + slope_c[1] * slope_c[1] + slope_c[2] * slope_c[2]));
        let ac = if wc >= 1.0 { t.a } else { wc * t.a };
        sum_c += ac * v * damp_c;
        for k in 0..3 {
            slope_c[k] += r.amplitude_m * ac * dv[k] * damp_c;
        }
        if want_parent {
            let wp = band_weight(t.cell_m, parent_spacing_m);
            if wp > 0.0 {
                let damp_p = 1.0 / (1.0 + r.damping * (slope_p[0] * slope_p[0] + slope_p[1] * slope_p[1] + slope_p[2] * slope_p[2]));
                let ap = if wp >= 1.0 { t.a } else { wp * t.a };
                sum_p += ap * v * damp_p;
                for k in 0..3 {
                    slope_p[k] += r.amplitude_m * ap * dv[k] * damp_p;
                }
            }
        }
    }
    let fbm_c = 2.0 * sum_c * r.inv_norm;
    let fbm_p = if want_parent { 2.0 * sum_p * r.inv_norm } else { 0.0 };
    // Single-pass gullies along the fall line.
    let (mut gully_c, mut gully_p) = (0.0, 0.0);
    let g = grad;
    let gl = libm::sqrt(g[0] * g[0] + g[1] * g[1] + g[2] * g[2]);
    let any_gully = r.gully.iter().any(|t| band_weight(t.cell_m, spacing_m) > 0.0);
    let gully_share =
        if !any_gully || gl <= 1e-9 { 0.0 } else { smoothstep(r.gully_slope_deg[0], r.gully_slope_deg[1], libm::atan(gl).to_degrees()) };
    if gully_share > 0.0 {
        let fall = [-g[0] / gl, -g[1] / gl, -g[2] / gl];
        let across = [d[1] * fall[2] - d[2] * fall[1], d[2] * fall[0] - d[0] * fall[2], d[0] * fall[1] - d[1] * fall[0]];
        for t in &r.gully {
            let wc = band_weight(t.cell_m, spacing_m);
            if wc <= 0.0 {
                continue;
            }
            let m = rotation(t.rot as usize);
            let qq = mat_mul(&m, q);
            let (c, f) = split([qq[0] / t.cell_m, qq[1] / t.cell_m, qq[2] / t.cell_m]);
            let ac = mat_mul(&m, across);
            let af = mat_mul(&m, fall);
            let u = [fade(f[0]), fade(f[1]), fade(f[2])];
            let mut wave = 0.0;
            for k in 0..8 {
                let o = [(k & 1) as i64, ((k >> 1) & 1) as i64, ((k >> 2) & 1) as i64];
                let h = hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], t.salt);
                let ha = hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], t.salt ^ 0x5151);
                let ang = (f64::from(ha & 0xffff) / 65536.0 * 2.0 - 1.0) * GULLY_TURN;
                let freq = 0.75 + 0.55 * (f64::from(ha >> 16) / 65536.0);
                let (ca, sa) = (libm::cos(ang), libm::sin(ang));
                let dirk = [ac[0] * ca + af[0] * sa, ac[1] * ca + af[1] * sa, ac[2] * ca + af[2] * sa];
                let off = [f[0] - o[0] as f64, f[1] - o[1] as f64, f[2] - o[2] as f64];
                let along = (off[0] * dirk[0] + off[1] * dirk[1] + off[2] * dirk[2]) * freq;
                let phase = unit(h) * core::f64::consts::TAU;
                let w = |a: usize| if o[a] == 1 { u[a] } else { 1.0 - u[a] };
                wave += w(0) * w(1) * w(2) * libm::cos(core::f64::consts::TAU * along + phase);
            }
            let gp = gully_profile(wave);
            gully_c += (if wc >= 1.0 { t.a } else { wc * t.a }) * gp;
            if want_parent {
                let wp = band_weight(t.cell_m, parent_spacing_m);
                if wp > 0.0 {
                    gully_p += (if wp >= 1.0 { t.a } else { wp * t.a }) * gp;
                }
            }
        }
        gully_c = gully_c * r.inv_gully_norm * r.gully_m * gully_share;
        if want_parent {
            gully_p = gully_p * r.inv_gully_norm * r.gully_m * gully_share;
        }
    }
    (r.amplitude_m * fbm_c + gully_c, if want_parent { r.amplitude_m * fbm_p + gully_p } else { 0.0 })
}

/// Proven upper bound on `|noise_value(r, ...) - noise_value_band(r, ..., spacing_m, false).0|` (GEN-237).
/// Sound under derivative damping: octaves past the first faded octave `k0` contribute full weight `1.0 * t.a` when `damping > 0`.
pub fn noise_deviation_bound_m(r: &NoiseRecipe, spacing_m: f64) -> f64 {
    let (lo, hi) = basis_bounds(r.basis);
    let b_max = (-lo).max(hi);
    let mut first_faded: Option<usize> = None;
    let mut oct_dev = 0.0;
    for (o, t) in r.octaves.iter().enumerate() {
        let w = band_weight(t.cell_m, spacing_m);
        if first_faded.is_none() && w < 1.0 {
            first_faded = Some(o);
        }
        if let Some(k0) = first_faded {
            let factor = if r.damping == 0.0 || o == k0 { 1.0 - w } else { 1.0 };
            oct_dev += factor * t.a;
        }
    }
    let mut gully_dev = 0.0;
    for t in &r.gully {
        let w = band_weight(t.cell_m, spacing_m);
        if w < 1.0 {
            gully_dev += (1.0 - w) * t.a;
        }
    }
    if oct_dev == 0.0 && gully_dev == 0.0 {
        return 0.0;
    }
    let dev = 2.0 * r.inv_norm * r.amplitude_m * b_max * oct_dev + r.gully_m * r.inv_gully_norm * gully_dev;
    dev * (1.0 + 1e-12)
}

/// The proven bounds `(neg, pos)` (both >= 0; the value lies in `[-neg, pos]`) of [`noise_value`] over every octave of the recipe: the octaves' basis
/// bounds times `2 sum(a) inv_norm amplitude` (the derivative damping lies in (0, 1]; the warp moves the point only), plus the gullies'
/// `[-gully_profile_min() gully_m, gully_m]` when the recipe has gully terms.
pub fn noise_bounds(r: &NoiseRecipe) -> (f64, f64) {
    let (lo, hi) = basis_bounds(r.basis);
    let sa: f64 = r.octaves.iter().map(|t| t.a).sum();
    let k = 2.0 * sa * r.inv_norm * r.amplitude_m;
    let g = if r.gully.is_empty() { 0.0 } else { r.gully_m };
    ((-lo).max(0.0) * k + (-gully_profile_min()) * g, hi.max(0.0) * k + g)
}

#[inline]
fn iv_mul(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let p0 = a.0 * b.0;
    let p1 = a.0 * b.1;
    let p2 = a.1 * b.0;
    let p3 = a.1 * b.1;
    (p0.min(p1).min(p2).min(p3), p0.max(p1).max(p2).max(p3))
}

fn d2fade(t: f64) -> f64 {
    60.0 * t * (1.0 - t) * (1.0 - 2.0 * t)
}

fn d2fade_bounds(lo: f64, hi: f64) -> (f64, f64) {
    const T_POS: f64 = 0.211_324_865_405_187_13;
    const T_NEG: f64 = 0.788_675_134_594_812_9;
    const EXTREME: f64 = 5.773_502_691_896_26;
    let v0 = d2fade(lo);
    let v1 = d2fade(hi);
    let mut d2_lo = v0.min(v1);
    let mut d2_hi = v0.max(v1);
    if lo <= T_POS && hi >= T_POS {
        d2_hi = d2_hi.max(EXTREME);
    }
    if lo <= T_NEG && hi >= T_NEG {
        d2_lo = d2_lo.min(-EXTREME);
    }
    (d2_lo, d2_hi)
}

/// Sound, algebraically monotone upper bound on the Hessian Frobenius/spectral norm `||d^2 n / dq^2||_2`
/// of [`perlin_world`] (in lattice units) over the ball of radius `reach_m` around `q_c` (GEN-203, LOD-012).
fn perlin_ball_hessian(q_c: [f64; 3], cell_m: f64, rot: usize, salt: u32, reach_m: f64) -> f64 {
    let reach = (reach_m / cell_m) * (1.0 + 1e-9) + 1e-12;
    if !reach.is_finite() || reach < 0.0 || reach > 0.5 {
        return PERLIN_HESSIAN_BOUND;
    }
    let m = rotation(rot);
    let r = mat_mul(&m, q_c);
    let r_c = [r[0] / cell_m, r[1] / cell_m, r[2] / cell_m];
    let r_lo = [r_c[0] - reach, r_c[1] - reach, r_c[2] - reach];
    let r_hi = [r_c[0] + reach, r_c[1] + reach, r_c[2] + reach];
    let c_lo = [libm::floor(r_lo[0]) as i64, libm::floor(r_lo[1]) as i64, libm::floor(r_lo[2]) as i64];
    let c_hi = [libm::floor(r_hi[0]) as i64, libm::floor(r_hi[1]) as i64, libm::floor(r_hi[2]) as i64];
    let bilinear_range = |u1_lo: f64, u1_hi: f64, u2_lo: f64, u2_hi: f64, vlo: &[f64; 4], vhi: &[f64; 4]| -> (f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for uk in 0..4 {
            let u1 = if uk & 1 == 0 { u1_lo } else { u1_hi };
            let u2 = if uk & 2 == 0 { u2_lo } else { u2_hi };
            let (w10, w11) = (1.0 - u1, u1);
            let (w20, w21) = (1.0 - u2, u2);
            let mut m_lo = 0.0f64;
            let mut m_hi = 0.0f64;
            for j in 0..4 {
                let w = (if j & 1 == 0 { w10 } else { w11 }) * (if j & 2 == 0 { w20 } else { w21 });
                m_lo += w * vlo[j];
                m_hi += w * vhi[j];
            }
            lo = lo.min(m_lo);
            hi = hi.max(m_hi);
        }
        (lo, hi)
    };
    let mut h_max = 0.0f64;
    for cz in c_lo[2]..=c_hi[2] {
        for cy in c_lo[1]..=c_hi[1] {
            for cx in c_lo[0]..=c_hi[0] {
                let c = [cx, cy, cz];
                let f_lo =
                    [(r_lo[0] - cx as f64).clamp(0.0, 1.0), (r_lo[1] - cy as f64).clamp(0.0, 1.0), (r_lo[2] - cz as f64).clamp(0.0, 1.0)];
                let f_hi =
                    [(r_hi[0] - cx as f64).clamp(0.0, 1.0), (r_hi[1] - cy as f64).clamp(0.0, 1.0), (r_hi[2] - cz as f64).clamp(0.0, 1.0)];
                let mut g = [[0.0f64; 3]; 8];
                for (k, gk) in g.iter_mut().enumerate() {
                    let o = [(k & 1) as i64, ((k >> 1) & 1) as i64, ((k >> 2) & 1) as i64];
                    *gk = GRADS[(hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], salt) & 15) as usize];
                }
                let u_lo = [fade(f_lo[0]), fade(f_lo[1]), fade(f_lo[2])];
                let u_hi = [fade(f_hi[0]), fade(f_hi[1]), fade(f_hi[2])];
                let du_min = [dfade(f_lo[0]).min(dfade(f_hi[0])), dfade(f_lo[1]).min(dfade(f_hi[1])), dfade(f_lo[2]).min(dfade(f_hi[2]))];
                let du_max = [
                    if f_lo[0] <= 0.5 && f_hi[0] >= 0.5 { 1.875 } else { dfade(f_lo[0]).max(dfade(f_hi[0])) },
                    if f_lo[1] <= 0.5 && f_hi[1] >= 0.5 { 1.875 } else { dfade(f_lo[1]).max(dfade(f_hi[1])) },
                    if f_lo[2] <= 0.5 && f_hi[2] >= 0.5 { 1.875 } else { dfade(f_lo[2]).max(dfade(f_hi[2])) },
                ];
                let d2u = [d2fade_bounds(f_lo[0], f_hi[0]), d2fade_bounds(f_lo[1], f_hi[1]), d2fade_bounds(f_lo[2], f_hi[2])];
                let mut h_mat = [[0.0f64; 3]; 3];
                for a in 0..3 {
                    let b1 = (a + 1) % 3;
                    let b2 = (a + 2) % 3;
                    let mut d_lo = [0.0f64; 4];
                    let mut d_hi = [0.0f64; 4];
                    let mut dg_a = [0.0f64; 4];
                    for j in 0..4 {
                        let o1 = j & 1;
                        let o2 = (j >> 1) & 1;
                        let k0 = (o1 << b1) | (o2 << b2);
                        let k1 = k0 | (1 << a);
                        let o0 = [(k0 & 1) as f64, ((k0 >> 1) & 1) as f64, ((k0 >> 2) & 1) as f64];
                        let dg = [g[k1][0] - g[k0][0], g[k1][1] - g[k0][1], g[k1][2] - g[k0][2]];
                        let mut lo_j = -g[k1][a];
                        let mut hi_j = -g[k1][a];
                        for i in 0..3 {
                            let p0 = dg[i] * (f_lo[i] - o0[i]);
                            let p1 = dg[i] * (f_hi[i] - o0[i]);
                            lo_j += p0.min(p1);
                            hi_j += p0.max(p1);
                        }
                        d_lo[j] = lo_j;
                        d_hi[j] = hi_j;
                        dg_a[j] = dg[a];
                    }
                    let t1_range = bilinear_range(u_lo[b1], u_hi[b1], u_lo[b2], u_hi[b2], &d_lo, &d_hi);
                    let gdiff_range = bilinear_range(u_lo[b1], u_hi[b1], u_lo[b2], u_hi[b2], &dg_a, &dg_a);
                    let term_a = iv_mul(d2u[a], t1_range);
                    let term_b = iv_mul((2.0 * du_min[a], 2.0 * du_max[a]), gdiff_range);
                    h_mat[a][a] = (term_a.0 + term_b.0).abs().max((term_a.1 + term_b.1).abs());
                }
                for (a, b, c_ax) in [(0usize, 1usize, 2usize), (0, 2, 1), (1, 2, 0)] {
                    let mut q_lo = [0.0f64; 2];
                    let mut q_hi = [0.0f64; 2];
                    for oc in 0..2 {
                        let k00 = oc << c_ax;
                        let k10 = k00 | (1 << a);
                        let k01 = k00 | (1 << b);
                        let k11 = k10 | (1 << b);
                        let o00 = [(k00 & 1) as f64, ((k00 >> 1) & 1) as f64, ((k00 >> 2) & 1) as f64];
                        let ddg = [
                            g[k11][0] - g[k10][0] - g[k01][0] + g[k00][0],
                            g[k11][1] - g[k10][1] - g[k01][1] + g[k00][1],
                            g[k11][2] - g[k10][2] - g[k01][2] + g[k00][2],
                        ];
                        let c_off = (g[k10][a] - g[k11][a]) + (g[k01][b] - g[k11][b]);
                        let mut lo_oc = c_off;
                        let mut hi_oc = c_off;
                        for i in 0..3 {
                            let p0 = ddg[i] * (f_lo[i] - o00[i]);
                            let p1 = ddg[i] * (f_hi[i] - o00[i]);
                            lo_oc += p0.min(p1);
                            hi_oc += p0.max(p1);
                        }
                        q_lo[oc] = lo_oc;
                        q_hi[oc] = hi_oc;
                    }
                    let b1_lo =
                        ((1.0 - u_lo[c_ax]) * q_lo[0] + u_lo[c_ax] * q_lo[1]).min((1.0 - u_hi[c_ax]) * q_lo[0] + u_hi[c_ax] * q_lo[1]);
                    let b1_hi =
                        ((1.0 - u_lo[c_ax]) * q_hi[0] + u_lo[c_ax] * q_hi[1]).max((1.0 - u_hi[c_ax]) * q_hi[0] + u_hi[c_ax] * q_hi[1]);
                    let t1 = iv_mul((du_min[a] * du_min[b], du_max[a] * du_max[b]), (b1_lo, b1_hi));
                    let mut dg_b = [0.0f64; 4];
                    let mut dg_a2 = [0.0f64; 4];
                    for j in 0..4 {
                        let o1 = j & 1;
                        let o2 = (j >> 1) & 1;
                        let k0_a = (o1 << b) | (o2 << c_ax);
                        dg_b[j] = g[k0_a | (1 << a)][b] - g[k0_a][b];
                        let k0_b = (o1 << a) | (o2 << c_ax);
                        dg_a2[j] = g[k0_b | (1 << b)][a] - g[k0_b][a];
                    }
                    let t2_range = bilinear_range(u_lo[b], u_hi[b], u_lo[c_ax], u_hi[c_ax], &dg_b, &dg_b);
                    let t2 = iv_mul((du_min[a], du_max[a]), t2_range);
                    let t3_range = bilinear_range(u_lo[a], u_hi[a], u_lo[c_ax], u_hi[c_ax], &dg_a2, &dg_a2);
                    let t3 = iv_mul((du_min[b], du_max[b]), t3_range);
                    let lo = t1.0 + t2.0 + t3.0;
                    let hi = t1.1 + t2.1 + t3.1;
                    let hab = lo.abs().max(hi.abs());
                    h_mat[a][b] = hab;
                    h_mat[b][a] = hab;
                }
                let frob = libm::sqrt(
                    h_mat[0][0] * h_mat[0][0]
                        + h_mat[1][1] * h_mat[1][1]
                        + h_mat[2][2] * h_mat[2][2]
                        + 2.0 * (h_mat[0][1] * h_mat[0][1] + h_mat[0][2] * h_mat[0][2] + h_mat[1][2] * h_mat[1][2]),
                );
                h_max = h_max.max(PERLIN_SCALE * frob);
            }
        }
    }
    h_max.min(PERLIN_HESSIAN_BOUND)
}

/// Sound, algebraically monotone Euclidean-ball 2nd-order Taylor bound on [`perlin_world`] over all points `q`
/// within L2 distance `reach_m` of `q_c` (GEN-203, LOD-012).
fn perlin_ball_bounds(q_c: [f64; 3], cell_m: f64, rot: usize, salt: u32, reach_m: f64) -> (f64, f64) {
    let reach = reach_m / cell_m;
    let (n0, dn_w) = perlin_world(q_c, cell_m, rot, salt);
    let g_norm = libm::sqrt(dn_w[0] * dn_w[0] + dn_w[1] * dn_w[1] + dn_w[2] * dn_w[2]) * cell_m;
    let h_ball = perlin_ball_hessian(q_c, cell_m, rot, salt, reach_m);
    let taylor = g_norm * reach + 0.5 * h_ball * reach * reach;
    let lip = PERLIN_GRAD_BOUND * reach;
    let slack = taylor.min(lip) * (1.0 + 1e-9) + 1e-12;
    ((n0 - slack).max(-PERLIN_VALUE_BOUND), (n0 + slack).min(PERLIN_VALUE_BOUND))
}

/// Range of [`basis`] over an interval `[n_lo, n_hi]`.
fn basis_interval(b: Basis, n_lo: f64, n_hi: f64) -> (f64, f64) {
    match b {
        Basis::Perlin => (n_lo, n_hi),
        Basis::Billow => {
            let f = |n: f64| 2.0 * libm::sqrt(n * n + 0.01) - 0.9;
            let lo = if n_lo <= 0.0 && n_hi >= 0.0 { f(0.0) } else { f(n_lo).min(f(n_hi)) };
            let hi = f(n_lo).max(f(n_hi));
            (lo, hi)
        }
        Basis::Ridged => {
            let f = |n: f64| 0.9 - 2.0 * libm::sqrt(n * n + 0.01);
            let hi = if n_lo <= 0.0 && n_hi >= 0.0 { f(0.0) } else { f(n_lo).max(f(n_hi)) };
            let lo = f(n_lo).min(f(n_hi));
            (lo, hi)
        }
    }
}

/// Monotone per-cap bounds `(lo, hi)` (where `lo <= hi`, intersected with global `[-neg, pos]`) of [`noise_value`]
/// over the spherical cap `(centre, angular_radius)` on a body of radius `radius_m` (GEN-203, LOD-012).
/// Falls back immediately when `reach_m` exceeds half the coarsest octave cell; finer octaves saturate to
/// `[-PERLIN_VALUE_BOUND, PERLIN_VALUE_BOUND]` individually so multi-octave micro recipes still tighten at L18-L21.
pub fn noise_cap_bounds(r: &NoiseRecipe, centre: [f64; 3], angular_radius: f64, radius_m: f64) -> (f64, f64) {
    let (gneg, gpos) = noise_bounds(r);
    let max_cell = r.octaves.iter().map(|t| t.cell_m).fold(0.0f64, f64::max);
    let reach_m = radius_m * angular_radius * (1.0 + 1e-9);
    if !reach_m.is_finite() || reach_m < 0.0 || max_cell <= 0.0 || reach_m > 0.5 * max_cell {
        return (-gneg, gpos);
    }
    let p_c = [centre[0] * radius_m, centre[1] * radius_m, centre[2] * radius_m];
    // Euclidean Jacobian/Hessian Frobenius bound keeps `|w(c1) - w(c2)|_2 + dw(c1) <= dw(c2)` algebraically exact across off-centre nested caps.
    let mut q_c = p_c;
    let mut q_reach_m = reach_m;
    if !r.warp.is_empty() {
        let mut w_c = [0.0f64; 3];
        let mut j_norm2 = 0.0f64;
        let mut h_w2 = 0.0f64;
        let mut lip_w2 = 0.0f64;
        for (a, t) in r.warp.iter().enumerate() {
            let (wa, dwa) = perlin_world(p_c, t.cell_m, t.rot as usize, t.salt);
            w_c[a] = wa;
            j_norm2 += dwa[0] * dwa[0] + dwa[1] * dwa[1] + dwa[2] * dwa[2];
            let ha = perlin_ball_hessian(p_c, t.cell_m, t.rot as usize, t.salt, reach_m) / (t.cell_m * t.cell_m);
            h_w2 += ha * ha;
            let la = PERLIN_GRAD_BOUND / t.cell_m;
            lip_w2 += la * la;
        }
        let dw_taylor = libm::sqrt(j_norm2) * reach_m + 0.5 * libm::sqrt(h_w2) * reach_m * reach_m;
        let dw_lip = libm::sqrt(lip_w2) * reach_m;
        let dw = dw_taylor.min(dw_lip) * (1.0 + 1e-9) + 1e-12;
        let wt = tangent(w_c, centre);
        q_c = [p_c[0] + r.warp_m * wt[0], p_c[1] + r.warp_m * wt[1], p_c[2] + r.warp_m * wt[2]];
        let rot_slack = 2.0 * r.warp_m * libm::sqrt(3.0) * PERLIN_VALUE_BOUND * angular_radius * (1.0 + 1e-9);
        q_reach_m += r.warp_m * dw + rot_slack;
    }
    let sat_ratio = 2.0 * PERLIN_VALUE_BOUND / PERLIN_GRAD_BOUND;
    let (mut sum_lo, mut sum_hi) = (0.0, 0.0);
    for t in &r.octaves {
        let (n_lo, n_hi) = if q_reach_m / t.cell_m >= sat_ratio {
            (-PERLIN_VALUE_BOUND, PERLIN_VALUE_BOUND)
        } else {
            perlin_ball_bounds(q_c, t.cell_m, t.rot as usize, t.salt, q_reach_m)
        };
        let (v_lo, v_hi) = basis_interval(r.basis, n_lo, n_hi);
        // Every octave's cap range holds 0 so a band limit fading out any octave stays inside the bound (ADR 0144 point 4, GEN-203, GEN-237).
        let (d_lo, d_hi) = (v_lo.min(0.0), v_hi.max(0.0));
        sum_lo += t.a * d_lo;
        sum_hi += t.a * d_hi;
    }
    let scale = 2.0 * r.inv_norm * r.amplitude_m;
    let g_lo = if r.gully.is_empty() { 0.0 } else { gully_profile_min() * r.gully_m };
    let g_hi = if r.gully.is_empty() { 0.0 } else { r.gully_m };
    let lo = (scale * sum_lo + g_lo).max(-gneg);
    let hi = (scale * sum_hi + g_hi).min(gpos);
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_world_def::relief::NoiseTerms;

    struct SplitMix(u64);
    impl SplitMix {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }
        fn unit(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    fn rock() -> NoiseTerms {
        NoiseTerms {
            basis: Basis::Billow,
            wavelength_m: 64.0,
            min_wavelength_m: 12.0,
            lacunarity: 1.93,
            gain: 0.55,
            damping: 1.5,
            warp_m: 8.0,
            warp_wavelength_m: 90.0,
            gully_m: 2.5,
            gully_wavelength_m: 40.0,
            gully_octaves: 3,
            gully_slope_deg: [10.0, 30.0],
        }
    }

    #[test]
    fn perlin_rms_is_about_a_half_and_its_derivative_matches_differences() {
        // spec: GEN-232, TEST-240
        let mut ss = 0.0;
        let n = 20000;
        for k in 0..n {
            let p = [unit(hash3(k, 1, 2, 3)) * 1000.0, unit(hash3(k, 4, 5, 6)) * 1000.0, unit(hash3(k, 7, 8, 9)) * 1000.0];
            let (v, d) = perlin_world(p, 37.0, 3, 11);
            ss += v * v;
            let e = 1e-4;
            for a in 0..3 {
                let mut q = p;
                q[a] += e;
                let mut r = p;
                r[a] -= e;
                let fd = (perlin_world(q, 37.0, 3, 11).0 - perlin_world(r, 37.0, 3, 11).0) / (2.0 * e);
                assert!((fd - d[a]).abs() < 1e-5, "derivative {a}: {fd} vs {}", d[a]);
            }
        }
        let rms = (ss / n as f64).sqrt();
        assert!((rms - 0.5).abs() < 0.08, "rms {rms}");
    }

    #[test]
    fn noise_value_is_finite_and_within_its_bounds_for_every_basis() {
        // spec: GEN-203, TEST-242
        for basis in [Basis::Perlin, Basis::Billow, Basis::Ridged] {
            let t = NoiseTerms { basis, ..rock() };
            let r = noise_terms(5, 2, &t, 6.0);
            let (neg, pos) = noise_bounds(&r);
            assert!(neg >= 0.0 && pos >= 0.0);
            let mut rng = SplitMix(0x1234_5678 + basis as u64);
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for _ in 0..20_000 {
                let p = [(rng.unit() - 0.5) * 2.0e6, (rng.unit() - 0.5) * 2.0e6, (rng.unit() - 0.5) * 2.0e6];
                let mut d = [rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0];
                let l = libm::sqrt(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).max(1e-6);
                d = [d[0] / l, d[1] / l, d[2] / l];
                let s = rng.unit() * 1.6;
                let g = tangent([rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5], d);
                let gl = libm::sqrt(g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).max(1e-9);
                let g = [g[0] / gl * s, g[1] / gl * s, g[2] / gl * s];
                let v = noise_value(&r, p, d, g);
                assert!(v.is_finite(), "{basis:?}: {v}");
                assert!(v >= -neg - 1e-9 && v <= pos + 1e-9, "{basis:?}: {v} outside [-{neg}, {pos}]");
                lo = lo.min(v);
                hi = hi.max(v);
            }
            assert!(lo < hi);
        }
    }

    #[test]
    fn noise_terms_of_the_rock_numbers_give_three_octaves() {
        // spec: GEN-232, TEST-240
        let t = NoiseTerms { warp_m: 0.0, gully_m: 0.0, ..rock() };
        let r = noise_terms(1, 0, &t, 6.0);
        assert_eq!(r.octaves.len(), 3);
        assert!(r.warp.is_empty() && r.gully.is_empty());
        assert_eq!(r.octaves[0].cell_m, 64.0);
        assert!((r.octaves[1].cell_m - 64.0 / 1.93).abs() < 1e-9, "{}", r.octaves[1].cell_m);
        assert!((r.octaves[2].cell_m - 64.0 / (1.93 * 1.93)).abs() < 1e-9, "{}", r.octaves[2].cell_m);
        assert!((r.octaves[1].cell_m - 33.161).abs() < 1e-3 && (r.octaves[2].cell_m - 17.182).abs() < 1e-3);
        assert!((r.inv_norm - 0.846969).abs() < 1e-6, "{}", r.inv_norm);
        let with = noise_terms(1, 0, &rock(), 6.0);
        assert_eq!(with.warp.len(), 3);
        assert_eq!(with.gully.len(), 3);
    }

    #[test]
    fn micro_multi_octave_noise_cap_bounds_tighten_at_level_20_and_nest_off_centre() {
        // spec: GEN-203, LOD-012, TEST-242
        let r_m = 6_371_000.0;
        let meadow = NoiseTerms {
            basis: Basis::Perlin,
            wavelength_m: 48.0,
            min_wavelength_m: 1.5,
            lacunarity: 1.93,
            gain: 0.55,
            damping: 0.0,
            warp_m: 20.0,
            warp_wavelength_m: 120.0,
            gully_m: 0.0,
            gully_wavelength_m: 56.0,
            gully_octaves: 1,
            gully_slope_deg: [6.0, 25.0],
        };
        let nr = noise_terms(14, 1, &meadow, 0.6);
        let (gneg, gpos) = noise_bounds(&nr);
        let gwidth = gneg + gpos;
        let ang_l20 = 6.8 / r_m;
        let mut rng = SplitMix(0x2420_0055);
        let mut tighter = 0usize;
        for _ in 0..32 {
            let mut c = [rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0];
            let l = libm::sqrt(c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).max(1e-6);
            c = [c[0] / l, c[1] / l, c[2] / l];
            let (lo, hi) = noise_cap_bounds(&nr, c, ang_l20, r_m);
            assert!(lo >= -gneg && hi <= gpos && lo <= 0.0 && hi >= 0.0);
            if hi - lo < gwidth - 1e-6 {
                tighter += 1;
            }
            // Off-centre child cap inside (c, ang_l20).
            let ax = if c[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
            let e1 = [c[1] * ax[2] - c[2] * ax[1], c[2] * ax[0] - c[0] * ax[2], c[0] * ax[1] - c[1] * ax[0]];
            let el = libm::sqrt(e1[0] * e1[0] + e1[1] * e1[1] + e1[2] * e1[2]);
            let shift = 0.5 * ang_l20;
            let mut cc = [c[0] + e1[0] / el * shift, c[1] + e1[1] / el * shift, c[2] + e1[2] / el * shift];
            let cl = libm::sqrt(cc[0] * cc[0] + cc[1] * cc[1] + cc[2] * cc[2]);
            cc = [cc[0] / cl, cc[1] / cl, cc[2] / cl];
            let (clo, chi) = noise_cap_bounds(&nr, cc, 0.35 * ang_l20, r_m);
            assert!(lo <= clo + 1e-9 && hi >= chi - 1e-9, "child [{clo}, {chi}] not in outer [{lo}, {hi}]");
        }
        assert!(tighter >= 16, "expected micro noise_cap_bounds to tighten on >= 16/32 L20 caps, got {tighter}");
    }
}
