//! Stamp packs and the hex tiling of the local relief (GEN-232, GEN-233).
//!
//! The hex tiling is the stochastic tiling of E. Heitz and F. Neyret, "High-Performance By-Example Noise using a Histogram-Preserving Blending
//! Operator", 2018 (a technique, ADR 0144's licence section; own code: axial hex coordinates, `b^4` weights, per-vertex turns).

use super::noise::{hash3, perlin_world, salt, unit};
use super::sha256::Sha256;
use std::sync::{Arc, OnceLock};

/// Texels a side of a built-in exemplar.
pub const EXEMPLAR_N: usize = 256;
/// The exemplars' high-pass: minus a Gaussian blur of this sigma (metres).
pub const HIGH_PASS_SIGMA_M: f64 = 16.0;
/// Exemplars per built-in family.
pub const EXEMPLARS_PER_FAMILY: usize = 3;
/// The fixed turn of the hex lattice against the face axes (degrees): no hex row runs along the layer's grid.
pub const HEX_TURN_DEG: f64 = 17.0;
/// A texel's magnitude up to which the soft clip is the identity.
pub const SOFT_CLIP_KNEE: f64 = 2.5;
/// The most a clipped texel's magnitude reaches (the knee plus the tanh's 1, never attained).
pub const SOFT_CLIP_MAX: f64 = 3.5;
/// The seed of the built-in pack.
pub const BUILTIN_PACK_SEED: u64 = 14;

/// One exemplar: `n * n` heights, zero mean, unit RMS before the clip, plane removed; its downhill axis is `+v` (rows increasing).
#[derive(Clone, Debug, PartialEq)]
pub struct Exemplar {
    pub n: usize,
    pub h: Vec<f32>,
}

impl Exemplar {
    /// Bilinear read at texel coordinates `(u, v)` (clamped to the exemplar).
    pub fn at(&self, u: f64, v: f64) -> f64 {
        let n = self.n as f64;
        let (u, v) = (u.clamp(0.0, n - 1.000_001), v.clamp(0.0, n - 1.000_001));
        let (i, j) = (libm::floor(u) as usize, libm::floor(v) as usize);
        let (fu, fv) = (u - i as f64, v - j as f64);
        let g = |a: usize, b: usize| f64::from(self.h[b * self.n + a]);
        let r0 = g(i, j) + fu * (g(i + 1, j) - g(i, j));
        let r1 = g(i, j + 1) + fu * (g(i + 1, j + 1) - g(i, j + 1));
        r0 + fv * (r1 - r0)
    }
}

/// The parameters of an exemplar run (`make_exemplar_with`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExParams {
    /// The initial surface's tilt (m/m, downhill along `+v`) and noise relief (m).
    pub tilt: f64,
    pub relief_m: f64,
    /// Stream power `K` (per step, `A` in m^2), hillslope diffusion (per step, in texel units), the talus slope (m/m), the steps.
    pub k_sp: f64,
    pub diffusion: f64,
    pub talus: f64,
    pub steps: usize,
    /// The flow-split exponent of the multiple-flow-direction routing.
    pub mfd_p: f64,
}

impl ExParams {
    /// The defaults of family `kind` (0 rock, 1 meadow).
    pub fn of(kind: u32) -> ExParams {
        if kind == 0 {
            ExParams { tilt: 0.35, relief_m: 22.0, k_sp: 0.004, diffusion: 0.03, talus: 1.2, steps: 100, mfd_p: 1.5 }
        } else {
            ExParams { tilt: 0.08, relief_m: 6.0, k_sp: 0.0006, diffusion: 0.2, talus: 10.0, steps: 60, mfd_p: 1.1 }
        }
    }
}

/// The exemplar `index` of family `kind` (0 rock, 1 meadow), `n` texels a side: a deterministic landscape-evolution run (stream power with
/// multiple-flow-direction routing, hillslope diffusion and a talus limit) over a tilted noise surface, high-passed, the centre cropped, the plane
/// removed, scaled to unit RMS. Pure, single-threaded.
pub fn make_exemplar_with(seed: u64, kind: u32, index: usize, ep: &ExParams, n: usize) -> Exemplar {
    let pad = 32usize;
    let m = n + 2 * pad;
    let texel = 2.0; // metres
    let s = salt(seed, 900 + kind as usize * 16 + index, 0);
    let mut h = vec![0.0f64; m * m];
    for y in 0..m {
        for x in 0..m {
            let p = [x as f64 * texel, y as f64 * texel, 0.37 * index as f64 * 1000.0];
            let mut v = 0.0;
            let mut a = 1.0;
            let mut cell = 160.0;
            let mut norm = 0.0;
            for o in 0..6 {
                v += a * perlin_world(p, cell, o, s.wrapping_add(o as u32)).0;
                norm += a;
                a *= 0.55;
                cell *= 0.5;
            }
            h[y * m + x] = ep.relief_m * v / norm - ep.tilt * y as f64 * texel;
        }
    }
    let idx = |x: usize, y: usize| y * m + x;
    const NB: [(i64, i64); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
    let mut area = vec![0.0f64; m * m];
    let mut order: Vec<usize> = (0..m * m).collect();
    for _ in 0..ep.steps {
        order.sort_by(|&a, &b| h[b].total_cmp(&h[a]).then(a.cmp(&b)));
        area.iter_mut().for_each(|a| *a = texel * texel);
        // Multiple-flow-direction routing: each cell sends its area to its lower neighbours by `(slope L)^p`; the last row drains out.
        for &i in &order {
            let (x, y) = (i % m, i / m);
            if y == m - 1 {
                continue;
            }
            let mut w = [0.0f64; 8];
            let mut sum = 0.0;
            for (k, (dx, dy)) in NB.iter().enumerate() {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= m as i64 || ny >= m as i64 {
                    continue;
                }
                let j = idx(nx as usize, ny as usize);
                let diag = *dx != 0 && *dy != 0;
                let dist = if diag { core::f64::consts::SQRT_2 } else { 1.0 } * texel;
                let sl = (h[i] - h[j]) / dist;
                if sl > 0.0 {
                    let l = if diag { 0.354 } else { 0.5 };
                    w[k] = libm::pow(sl * l, ep.mfd_p);
                    sum += w[k];
                }
            }
            if sum > 0.0 {
                let a = area[i];
                for (k, (dx, dy)) in NB.iter().enumerate() {
                    if w[k] > 0.0 {
                        let j = idx((x as i64 + dx) as usize, (y as i64 + dy) as usize);
                        area[j] += a * w[k] / sum;
                    }
                }
            }
        }
        // Stream power (m 0.5, n 1) on the isotropic slope, never below the lowest neighbour; diffusion; the talus limit.
        let mut nh = h.clone();
        for y in 1..m - 1 {
            for x in 1..m - 1 {
                let i = idx(x, y);
                let gx = (h[idx(x + 1, y)] - h[idx(x - 1, y)]) / (2.0 * texel);
                let gy = (h[idx(x, y + 1)] - h[idx(x, y - 1)]) / (2.0 * texel);
                let sl = libm::sqrt(gx * gx + gy * gy);
                let mut low = h[i];
                for (dx, dy) in NB {
                    low = low.min(h[idx((x as i64 + dx) as usize, (y as i64 + dy) as usize)]);
                }
                let e = (ep.k_sp * libm::sqrt(area[i]) * sl).min(0.5 * (h[i] - low).max(0.0));
                let lap = h[idx(x - 1, y)] + h[idx(x + 1, y)] + h[idx(x, y - 1)] + h[idx(x, y + 1)] - 4.0 * h[i];
                let mut t = 0.0;
                for j in [idx(x - 1, y), idx(x + 1, y), idx(x, y - 1), idx(x, y + 1)] {
                    let dh = (h[i] - h[j]) / texel;
                    if dh > ep.talus {
                        t += 0.1 * (dh - ep.talus) * texel;
                    }
                }
                nh[i] = h[i] - e + ep.diffusion * lap - t;
            }
        }
        h = nh;
    }
    // High-pass: the pin aliases wavelengths near the layer cell, so the exemplar keeps only what is finer than about 100 m: minus its Gaussian blur
    // of sigma `HIGH_PASS_SIGMA_M`.
    let sigma = HIGH_PASS_SIGMA_M / texel;
    let rad = libm::ceil(3.0 * sigma) as i64;
    let kern: Vec<f64> = (-rad..=rad).map(|k| libm::exp(-0.5 * (k as f64 / sigma) * (k as f64 / sigma))).collect();
    let ksum: f64 = kern.iter().sum();
    let blur = |src: &Vec<f64>, horizontal: bool| -> Vec<f64> {
        let mut out = vec![0.0; m * m];
        for y in 0..m {
            for x in 0..m {
                let mut acc = 0.0;
                for (k, w) in kern.iter().enumerate() {
                    let o = k as i64 - rad;
                    let (sx, sy) = if horizontal {
                        ((x as i64 + o).clamp(0, m as i64 - 1) as usize, y)
                    } else {
                        (x, (y as i64 + o).clamp(0, m as i64 - 1) as usize)
                    };
                    acc += w * src[sy * m + sx];
                }
                out[y * m + x] = acc / ksum;
            }
        }
        out
    };
    let low = blur(&blur(&h, true), false);
    for (v, l) in h.iter_mut().zip(&low) {
        *v -= l;
    }
    // Crop, remove the plane, unit RMS.
    let mut c = vec![0.0f64; n * n];
    for y in 0..n {
        for x in 0..n {
            c[y * n + x] = h[idx(x + pad, y + pad)];
        }
    }
    let (mut sx, mut sy, mut sz, mut sxx, mut syy, mut sxz, mut syz) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let cnt = (n * n) as f64;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy, z) = (x as f64, y as f64, c[y * n + x]);
            sx += fx;
            sy += fy;
            sz += z;
            sxx += fx * fx;
            syy += fy * fy;
            sxz += fx * z;
            syz += fy * z;
        }
    }
    let (mx, my, mz) = (sx / cnt, sy / cnt, sz / cnt);
    let bx = (sxz / cnt - mx * mz) / (sxx / cnt - mx * mx);
    let by = (syz / cnt - my * mz) / (syy / cnt - my * my);
    let mut ss = 0.0;
    for y in 0..n {
        for x in 0..n {
            let v = c[y * n + x] - mz - bx * (x as f64 - mx) - by * (y as f64 - my);
            c[y * n + x] = v;
            ss += v * v;
        }
    }
    let rms = libm::sqrt(ss / cnt).max(1e-9);
    Exemplar { n, h: c.iter().map(|v| (v / rms) as f32).collect() }
}

/// The soft clip of a pack texel: `e` for `|e| <= SOFT_CLIP_KNEE`, else `sign(e) (knee + tanh(|e| - knee))` (C1 at the knee, magnitude below
/// [`SOFT_CLIP_MAX`]).
pub fn soft_clip(e: f64) -> f64 {
    if e.abs() <= SOFT_CLIP_KNEE {
        e
    } else {
        let m = SOFT_CLIP_KNEE + libm::tanh(e.abs() - SOFT_CLIP_KNEE);
        if e < 0.0 {
            -m
        } else {
            m
        }
    }
}

/// A stamp family: its exemplars (after the clip), their texel in metres and the exact range over every texel of every exemplar.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub name: String,
    pub texel_m: f64,
    pub exemplars: Vec<Exemplar>,
    pub min: f32,
    pub max: f32,
}

/// Precomputed 2D min/max mip pyramid and adjacent-texel Lipschitz bounds for one clipped exemplar.
/// Stored privately inside [`StampPack`] so public `Exemplar` / `Family` layouts and pack hashes stay unchanged.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ExemplarBounds {
    n: usize,
    max_du: f64,
    max_dv: f64,
    sides: Vec<usize>,
    levels: Vec<Vec<(f32, f32)>>,
}

impl ExemplarBounds {
    fn build(ex: &Exemplar) -> ExemplarBounds {
        let n = ex.n;
        let (mut max_du, mut max_dv) = (0.0f64, 0.0f64);
        for y in 0..n {
            for x in 0..n {
                let v = f64::from(ex.h[y * n + x]);
                if x + 1 < n {
                    max_du = max_du.max((f64::from(ex.h[y * n + x + 1]) - v).abs());
                }
                if y + 1 < n {
                    max_dv = max_dv.max((f64::from(ex.h[(y + 1) * n + x]) - v).abs());
                }
            }
        }
        let max_du = max_du * (1.0 + 1e-9);
        let max_dv = max_dv * (1.0 + 1e-9);
        let mut sides = Vec::new();
        let mut levels: Vec<Vec<(f32, f32)>> = Vec::new();
        let mut prev_side = n;
        while prev_side > 1 {
            let next_side = prev_side.div_ceil(2);
            let mut next = Vec::with_capacity(next_side * next_side);
            for ny in 0..next_side {
                for nx in 0..next_side {
                    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
                    for dy in 0..2 {
                        let py = ny * 2 + dy;
                        if py >= prev_side {
                            continue;
                        }
                        for dx in 0..2 {
                            let px = nx * 2 + dx;
                            if px >= prev_side {
                                continue;
                            }
                            let (clo, chi) = match levels.last() {
                                None => {
                                    let v = ex.h[py * prev_side + px];
                                    (v, v)
                                }
                                Some(prev) => prev[py * prev_side + px],
                            };
                            lo = lo.min(clo);
                            hi = hi.max(chi);
                        }
                    }
                    next.push((lo, hi));
                }
            }
            sides.push(next_side);
            levels.push(next);
            prev_side = next_side;
        }
        ExemplarBounds { n, max_du, max_dv, sides, levels }
    }

    /// Conservative `(min, max)` over integer texel box `[i0, i1] x [j0, j1]` (inclusive, clamped to `n - 1`).
    /// Scans `ex.h` directly for boxes up to `49 x 49` (zero mip-block inflation on L18-L21) and uses dyadic mip blocks above that;
    /// nested integer boxes always yield nested intervals (`exact(B_in) subset exact(B_out) subset mip(B_out)`).
    fn box_range(&self, ex: &Exemplar, i0: usize, i1: usize, j0: usize, j1: usize) -> (f64, f64) {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        if i1 - i0 <= 48 && j1 - j0 <= 48 {
            for y in j0..=j1 {
                let row = y * self.n;
                for x in i0..=i1 {
                    let v = ex.h[row + x];
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            return (f64::from(lo), f64::from(hi));
        }
        let mut lvl = 1usize;
        while lvl < self.levels.len() && ((i1 >> lvl) - (i0 >> lvl) > 3 || (j1 >> lvl) - (j0 >> lvl) > 3) {
            lvl += 1;
        }
        let side = self.sides[lvl - 1];
        let data = &self.levels[lvl - 1];
        for y in (j0 >> lvl)..=(j1 >> lvl) {
            let row = y * side;
            for x in (i0 >> lvl)..=(i1 >> lvl) {
                let (clo, chi) = data[row + x];
                lo = lo.min(clo);
                hi = hi.max(chi);
            }
        }
        (f64::from(lo), f64::from(hi))
    }
}

/// A pack of stamp families with its content hash (GEN-233).
#[derive(Clone, Debug, PartialEq)]
pub struct StampPack {
    families: Vec<Family>,
    bounds: Vec<Vec<ExemplarBounds>>,
    hash: [u8; 32],
}

impl StampPack {
    /// Builds a pack from `(name, texel_m, exemplars)` per family: clips every texel, takes each family's exact range, refuses an empty family, a
    /// wrong exemplar size or a range that does not contain 0, and hashes the manifest and the texels (SHA-256).
    pub fn new(families: Vec<(String, f64, Vec<Exemplar>)>) -> Result<StampPack, String> {
        let mut out = Vec::with_capacity(families.len());
        for (name, texel_m, exemplars) in families {
            if exemplars.is_empty() {
                return Err(format!("stamp family `{name}` holds no exemplar"));
            }
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            let mut clipped = Vec::with_capacity(exemplars.len());
            for (k, e) in exemplars.into_iter().enumerate() {
                if e.n == 0 || e.h.len() != e.n * e.n {
                    return Err(format!("stamp family `{name}` exemplar {k}: {} texels, expected {}^2", e.h.len(), e.n));
                }
                let h: Vec<f32> = e.h.iter().map(|v| soft_clip(f64::from(*v)) as f32).collect();
                for v in &h {
                    lo = lo.min(*v);
                    hi = hi.max(*v);
                }
                clipped.push(Exemplar { n: e.n, h });
            }
            if !(lo <= 0.0 && hi >= 0.0) {
                return Err(format!("stamp family `{name}` range [{lo}, {hi}] does not contain 0"));
            }
            out.push(Family { name, texel_m, exemplars: clipped, min: lo, max: hi });
        }
        let bounds: Vec<Vec<ExemplarBounds>> = out.iter().map(|f| f.exemplars.iter().map(ExemplarBounds::build).collect()).collect();
        let mut sha = Sha256::new();
        for f in &out {
            sha.update(&(f.name.len() as u32).to_le_bytes());
            sha.update(f.name.as_bytes());
            sha.update(&f.texel_m.to_bits().to_le_bytes());
            sha.update(&(f.exemplars.len() as u32).to_le_bytes());
            for e in &f.exemplars {
                sha.update(&(e.n as u32).to_le_bytes());
            }
            sha.update(&f.min.to_bits().to_le_bytes());
            sha.update(&f.max.to_bits().to_le_bytes());
        }
        for f in &out {
            for e in &f.exemplars {
                for v in &e.h {
                    sha.update(&v.to_le_bytes());
                }
            }
        }
        Ok(StampPack { families: out, bounds, hash: sha.finish() })
    }

    /// Precomputed per-exemplar bounds for family index `family`.
    pub(crate) fn family_bounds(&self, family: usize) -> &[ExemplarBounds] {
        &self.bounds[family]
    }

    /// The content hash.
    pub fn hash(&self) -> [u8; 32] {
        self.hash
    }

    /// The families in order.
    pub fn families(&self) -> &[Family] {
        &self.families
    }

    /// The family named `id` and its index.
    pub fn family(&self, id: &str) -> Option<(usize, &Family)> {
        self.families.iter().enumerate().find(|(_, f)| f.name == id)
    }
}

/// The built-in pack: families "rock" (kind 0) and "meadow" (kind 1), `EXEMPLARS_PER_FAMILY` exemplars each, texel 2 m. Made once a process (a pure
/// cache); the six exemplars are pure functions made in a fixed order on the calling thread.
pub fn builtin() -> Arc<StampPack> {
    static PACK: OnceLock<Arc<StampPack>> = OnceLock::new();
    PACK.get_or_init(|| {
        // made on the calling thread (BUDG-004: no thread outside the job system); once a process
        let made: Vec<Vec<Exemplar>> = (0..2u32)
            .map(|kind| {
                (0..EXEMPLARS_PER_FAMILY)
                    .map(|index| make_exemplar_with(BUILTIN_PACK_SEED, kind, index, &ExParams::of(kind), EXEMPLAR_N))
                    .collect()
            })
            .collect();
        let mut it = made.into_iter();
        let families = vec![
            ("rock".to_string(), 2.0, it.next().expect("rock exemplars")),
            ("meadow".to_string(), 2.0, it.next().expect("meadow exemplars")),
        ];
        Arc::new(StampPack::new(families).expect("the built-in pack is valid"))
    })
    .clone()
}

/// The hex cells around a face-plane point: three `(i, j, weight b^4)` and the point's offset `(dx, dy)` in metres from each cell's vertex.
pub fn hex_taps(plane: [f64; 2], cell_m: f64) -> [(i64, i64, f64, f64, f64); 3] {
    let hh = cell_m * 0.866_025_403_784_438_6;
    let r = plane[1] / hh;
    let q = plane[0] / cell_m - r * 0.5;
    let (qi, ri) = (libm::floor(q), libm::floor(r));
    let (fq, fr) = (q - qi, r - ri);
    let tri: [(f64, f64, f64); 3] = if fq + fr < 1.0 {
        [(0.0, 0.0, 1.0 - fq - fr), (1.0, 0.0, fq), (0.0, 1.0, fr)]
    } else {
        [(1.0, 1.0, fq + fr - 1.0), (0.0, 1.0, 1.0 - fq), (1.0, 0.0, 1.0 - fr)]
    };
    tri.map(|(a, b, bary)| {
        let (dq, dr) = (fq - a, fr - b);
        let b2 = bary.max(0.0) * bary.max(0.0);
        ((qi as i64) + a as i64, (ri as i64) + b as i64, b2 * b2, (dq + 0.5 * dr) * cell_m, dr * hh)
    })
}

/// The face-plane point of a hex vertex `(i, j)`.
pub fn hex_vertex(i: i64, j: i64, cell_m: f64) -> [f64; 2] {
    [(i as f64 + 0.5 * j as f64) * cell_m, j as f64 * cell_m * 0.866_025_403_784_438_6]
}

/// The stamp value of a family at a face-plane point, in unit-RMS units before the clip and before the amplitude: the three hex taps, each its
/// exemplar turned so `+v` runs along `fall(vi, vj)` (the unit face-plane fall vector of the tap's vertex), offset by its hash, blended with weights
/// `b^4`, variance-preserving (`acc / sqrt(sum wt^2)`).
pub fn stamp_value(
    family: &Family,
    cell_m: f64,
    texel_m: f64,
    salt: u32,
    face: u8,
    plane: [f64; 2],
    fall: &dyn Fn(i64, i64) -> [f64; 2],
) -> f64 {
    let taps = hex_taps(plane, cell_m);
    let wsum: f64 = taps.iter().map(|t| t.2).sum();
    let (mut acc, mut w2) = (0.0, 0.0);
    for (vi, vj, w, dx, dy) in taps {
        let wt = w / wsum;
        if wt <= 0.0 {
            continue;
        }
        let h = hash3(vi, vj, i64::from(face), salt);
        let ex = &family.exemplars[(h as usize) % family.exemplars.len()];
        let half = ex.n as f64 * 0.5;
        let reach = half - cell_m / texel_m - 1.0;
        let f = fall(vi, vj);
        let right = [f[1], -f[0]];
        let u = (dx * right[0] + dy * right[1]) / texel_m;
        let v = (dx * f[0] + dy * f[1]) / texel_m;
        let ou = (unit(hash3(vi, vj, i64::from(face), salt ^ 0x55)) * 2.0 - 1.0) * reach.max(0.0);
        let ov = (unit(hash3(vi, vj, i64::from(face), salt ^ 0xaa)) * 2.0 - 1.0) * reach.max(0.0);
        acc += wt * ex.at(half + ou + u, half + ov + v);
        w2 += wt * wt;
    }
    acc / libm::sqrt(w2)
}

/// Sound, algebraically monotone per-cap bounds `(lo, hi)` (in metres, intersected with `[-global.0, global.1]`)
/// of one stamp recipe over an unrotated face-plane projection rectangle `[px_c - hx, px_c + hx] x [py_c - hy, py_c + hy]`
/// (GEN-203, LOD-012). Falls back to `(-global.0, global.1)` whenever `hx` or `hy` is non-finite, negative, or exceeds `0.75 * cell_m`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stamp_cap_bounds(
    family: &Family,
    ex_bounds: &[ExemplarBounds],
    cell_m: f64,
    texel_m: f64,
    salt: u32,
    amplitude_m: f64,
    face: u8,
    px_c: f64,
    py_c: f64,
    hx: f64,
    hy: f64,
    fall: &dyn Fn(i64, i64) -> [f64; 2],
    global: (f64, f64),
) -> (f64, f64) {
    if !hx.is_finite()
        || !hy.is_finite()
        || hx < 0.0
        || hy < 0.0
        || hx.max(hy) > 0.75 * cell_m
        || !cell_m.is_finite()
        || cell_m <= 0.0
        || texel_m <= 0.0
    {
        return (-global.0, global.1);
    }
    let mut fall_memo: Vec<(i64, i64, [f64; 2])> = Vec::with_capacity(16);
    let mut get_fall = |vi: i64, vj: i64| -> Option<[f64; 2]> {
        for &(mi, mj, f) in &fall_memo {
            if mi == vi && mj == vj {
                return Some(f);
            }
        }
        let f = fall(vi, vj);
        if !(f[0].is_finite() && f[1].is_finite()) {
            return None;
        }
        fall_memo.push((vi, vj, f));
        Some(f)
    };

    // Exact monotone dyadic sub-cell cover of `[px_c - hx, px_c + hx] x [py_c - hy, py_c + hy]`.
    // Because `s_k` is an exact power of 2, any nested sub-rectangle's clipped cells refine the outer rectangle's clipped cells.
    let mut s_k = 2.0f64;
    let target = 0.4 * hx.max(hy);
    while s_k < target {
        s_k *= 2.0;
    }
    let (x_lo, x_hi) = (px_c - hx, px_c + hx);
    let (y_lo, y_hi) = (py_c - hy, py_c + hy);
    let ix_min = libm::floor(x_lo / s_k) as i64;
    let ix_max = libm::floor(x_hi / s_k) as i64;
    let iy_min = libm::floor(y_lo / s_k) as i64;
    let iy_max = libm::floor(y_hi / s_k) as i64;

    let turn = HEX_TURN_DEG.to_radians();
    let (cs, sn) = (libm::cos(turn), libm::sin(turn));
    let hh = cell_m * 0.866_025_403_784_438_6;
    let fam_lo = f64::from(family.min);
    let fam_hi = f64::from(family.max);

    let (mut out_lo, mut out_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut memo: Vec<(i64, i64, f64, f64)> = Vec::with_capacity(12);

    for iy in iy_min..=iy_max {
        let sy0 = (iy as f64 * s_k).max(y_lo);
        let sy1 = ((iy + 1) as f64 * s_k).min(y_hi);
        if sy0 > sy1 {
            continue;
        }
        let scy = 0.5 * (sy0 + sy1);
        let shy = (sy1 - scy).max(scy - sy0).max(0.0);
        for ix in ix_min..=ix_max {
            let sx0 = (ix as f64 * s_k).max(x_lo);
            let sx1 = ((ix + 1) as f64 * s_k).min(x_hi);
            if sx0 > sx1 {
                continue;
            }
            let scx = 0.5 * (sx0 + sx1);
            let shx = (sx1 - scx).max(scx - sx0).max(0.0);
            let plane_c = [cs * scx - sn * scy, sn * scx + cs * scy];
            // Exact half-range of linear functional `a * X + b * Y` over rotated image of `[scx +- shx] x [scy +- shy]`.
            let half_range =
                |a: f64, b: f64| -> f64 { ((a * cs + b * sn).abs() * shx + (-a * sn + b * cs).abs() * shy) * (1.0 + 1e-9) + 1e-12 };
            let r_c = plane_c[1] / hh;
            let q_c = plane_c[0] / cell_m - r_c * 0.5;
            let s_c = q_c + r_c;
            let delta_q = half_range(1.0 / cell_m, -0.5 / hh);
            let delta_r = half_range(0.0, 1.0 / hh);
            let delta_s = half_range(1.0 / cell_m, 0.5 / hh);
            let (q_lo, q_hi) = (q_c - delta_q, q_c + delta_q);
            let (r_lo, r_hi) = (r_c - delta_r, r_c + delta_r);
            let (s_lo, s_hi) = (s_c - delta_s, s_c + delta_s);
            let qi_min = libm::floor(q_lo) as i64;
            let qi_max = libm::floor(q_hi) as i64;
            let ri_min = libm::floor(r_lo) as i64;
            let ri_max = libm::floor(r_hi) as i64;

            memo.clear();
            let mut vertex_range = |vi: i64, vj: i64| -> Option<(f64, f64)> {
                for &(mi, mj, lo, hi) in &memo {
                    if mi == vi && mj == vj {
                        return Some((lo, hi));
                    }
                }
                let f = get_fall(vi, vj)?;
                let h = hash3(vi, vj, i64::from(face), salt);
                let ex_idx = (h as usize) % family.exemplars.len();
                let ex = &family.exemplars[ex_idx];
                let (elo, ehi) = if ex.n < 2 {
                    (fam_lo, fam_hi)
                } else {
                    let eb = &ex_bounds[ex_idx];
                    let hv = hex_vertex(vi, vj, cell_m);
                    let (dx, dy) = (plane_c[0] - hv[0], plane_c[1] - hv[1]);
                    let half = ex.n as f64 * 0.5;
                    let reach = (half - cell_m / texel_m - 1.0).max(0.0);
                    let right = [f[1], -f[0]];
                    let u = (dx * right[0] + dy * right[1]) / texel_m;
                    let v = (dx * f[0] + dy * f[1]) / texel_m;
                    let uv_pad = 1e-9 + 1e-13 * ((plane_c[0].abs() + hx) + (plane_c[1].abs() + hy)) / texel_m;
                    let du_tex = half_range(right[0] / texel_m, right[1] / texel_m) + uv_pad;
                    let dv_tex = half_range(f[0] / texel_m, f[1] / texel_m) + uv_pad;
                    let ou = (unit(hash3(vi, vj, i64::from(face), salt ^ 0x55)) * 2.0 - 1.0) * reach;
                    let ov = (unit(hash3(vi, vj, i64::from(face), salt ^ 0xaa)) * 2.0 - 1.0) * reach;
                    let (u_c, v_c) = (half + ou + u, half + ov + v);
                    let max_c = ex.n as f64 - 1.000_001;
                    let (u_lo, u_hi) = ((u_c - du_tex).clamp(0.0, max_c), (u_c + du_tex).clamp(0.0, max_c));
                    let (v_lo, v_hi) = ((v_c - dv_tex).clamp(0.0, max_c), (v_c + dv_tex).clamp(0.0, max_c));
                    let bi0 = (libm::floor(u_lo) as usize).min(ex.n - 2);
                    let bi1 = (libm::floor(u_hi) as usize).min(ex.n - 2);
                    let bj0 = (libm::floor(v_lo) as usize).min(ex.n - 2);
                    let bj1 = (libm::floor(v_hi) as usize).min(ex.n - 2);
                    if (bi1 - bi0) <= 6 && (bj1 - bj0) <= 6 {
                        // Exact bilinear extrema over `[u_lo, u_hi] x [v_lo, v_hi]` occur at the clipped cell corners.
                        let (mut blo, mut bhi) = (f64::INFINITY, f64::NEG_INFINITY);
                        for cj in bj0..=bj1 {
                            let cv0 = (cj as f64).max(v_lo);
                            let cv1 = ((cj + 1) as f64).min(v_hi);
                            if cv0 > cv1 {
                                continue;
                            }
                            let fv0 = cv0 - cj as f64;
                            let fv1 = cv1 - cj as f64;
                            let row0 = cj * ex.n;
                            let row1 = (cj + 1) * ex.n;
                            for ci in bi0..=bi1 {
                                let cu0 = (ci as f64).max(u_lo);
                                let cu1 = ((ci + 1) as f64).min(u_hi);
                                if cu0 > cu1 {
                                    continue;
                                }
                                let fu0 = cu0 - ci as f64;
                                let fu1 = cu1 - ci as f64;
                                let h00 = f64::from(ex.h[row0 + ci]);
                                let h10 = f64::from(ex.h[row0 + ci + 1]);
                                let h01 = f64::from(ex.h[row1 + ci]);
                                let h11 = f64::from(ex.h[row1 + ci + 1]);
                                let r0_u0 = h00 + fu0 * (h10 - h00);
                                let r0_u1 = h00 + fu1 * (h10 - h00);
                                let r1_u0 = h01 + fu0 * (h11 - h01);
                                let r1_u1 = h01 + fu1 * (h11 - h01);
                                for val in [
                                    r0_u0 + fv0 * (r1_u0 - r0_u0),
                                    r0_u1 + fv0 * (r1_u1 - r0_u1),
                                    r0_u0 + fv1 * (r1_u0 - r0_u0),
                                    r0_u1 + fv1 * (r1_u1 - r0_u1),
                                ] {
                                    blo = blo.min(val);
                                    bhi = bhi.max(val);
                                }
                            }
                        }
                        if blo <= bhi {
                            ((blo - 1e-12).max(fam_lo), (bhi + 1e-12).min(fam_hi))
                        } else {
                            (fam_lo, fam_hi)
                        }
                    } else {
                        let i0 = (libm::floor(u_lo) as usize).min(ex.n - 1);
                        let i1 = (libm::floor(u_hi) as usize + 1).min(ex.n - 1);
                        let j0 = (libm::floor(v_lo) as usize).min(ex.n - 1);
                        let j1 = (libm::floor(v_hi) as usize + 1).min(ex.n - 1);
                        let (blo, bhi) = eb.box_range(ex, i0, i1, j0, j1);
                        let ec = ex.at(u_c, v_c);
                        let lsl = eb.max_du * du_tex + eb.max_dv * dv_tex;
                        ((blo.max(ec - lsl) - 1e-12).max(fam_lo), (bhi.min(ec + lsl) + 1e-12).min(fam_hi))
                    }
                };
                if elo > ehi {
                    memo.push((vi, vj, fam_lo, fam_hi));
                    return Some((fam_lo, fam_hi));
                }
                memo.push((vi, vj, elo, ehi));
                Some((elo, ehi))
            };

            let mut eval_tri = |verts: [(i64, i64); 3], mut bl: [f64; 3], mut bh: [f64; 3]| -> bool {
                for k in 0..3 {
                    bl[k] = bl[k].clamp(0.0, 1.0);
                    bh[k] = bh[k].clamp(0.0, 1.0);
                }
                // Refine once using b_0 + b_1 + b_2 = 1.
                let mut rbl = bl;
                let mut rbh = bh;
                for k in 0..3 {
                    let j1 = (k + 1) % 3;
                    let j2 = (k + 2) % 3;
                    rbl[k] = bl[k].max(1.0 - bh[j1] - bh[j2]).clamp(0.0, 1.0);
                    rbh[k] = bh[k].min(1.0 - bl[j1] - bl[j2]).clamp(0.0, 1.0);
                }
                if (0..3).any(|k| rbl[k] > rbh[k]) {
                    return true;
                }
                let wl = rbl.map(|b| {
                    let b2 = b * b;
                    b2 * b2
                });
                let wh = rbh.map(|b| {
                    let b2 = b * b;
                    b2 * b2
                });
                let mut a_lo = [0.0f64; 3];
                let mut a_hi = [0.0f64; 3];
                let mut elo = [0.0f64; 3];
                let mut ehi = [0.0f64; 3];
                let (mut sum_lo, mut sum_hi) = (0.0f64, 0.0f64);
                let (mut cs_neg2, mut cs_pos2) = (0.0f64, 0.0f64);
                for k in 0..3 {
                    let j1 = (k + 1) % 3;
                    let j2 = (k + 2) % 3;
                    let ah =
                        if wh[k] > 0.0 { (wh[k] / libm::sqrt(wh[k] * wh[k] + wl[j1] * wl[j1] + wl[j2] * wl[j2])).min(1.0) } else { 0.0 };
                    if ah <= 0.0 {
                        continue;
                    }
                    let al = if wl[k] > 0.0 { wl[k] / libm::sqrt(wl[k] * wl[k] + wh[j1] * wh[j1] + wh[j2] * wh[j2]) } else { 0.0 };
                    let Some((lo_k, hi_k)) = vertex_range(verts[k].0, verts[k].1) else {
                        return false;
                    };
                    a_lo[k] = al;
                    a_hi[k] = ah;
                    elo[k] = lo_k;
                    ehi[k] = hi_k;
                    sum_lo += if lo_k >= 0.0 { al * lo_k } else { ah * lo_k };
                    sum_hi += if hi_k >= 0.0 { ah * hi_k } else { al * hi_k };
                    if lo_k < 0.0 {
                        cs_neg2 += lo_k * lo_k;
                    }
                    if hi_k > 0.0 {
                        cs_pos2 += hi_k * hi_k;
                    }
                }
                let t_lo_v2 = sum_lo.max(-libm::sqrt(cs_neg2));
                let t_hi_v2 = sum_hi.min(libm::sqrt(cs_pos2));
                let mut t_lo = t_lo_v2;
                let mut t_hi = t_hi_v2;
                // Exact monotone box-midpoint Taylor bound preserving correlation across `alpha_k = b_k^4 / sqrt(sum b_j^8)`.
                let n_min2 = wl[0] * wl[0] + wl[1] * wl[1] + wl[2] * wl[2];
                if n_min2 > 0.0 {
                    let b_mid = [0.5 * (rbl[0] + rbh[0]), 0.5 * (rbl[1] + rbh[1]), 0.5 * (rbl[2] + rbh[2])];
                    let rb = [0.5 * (rbh[0] - rbl[0]), 0.5 * (rbh[1] - rbl[1]), 0.5 * (rbh[2] - rbl[2])];
                    let w_mid = b_mid.map(|b| {
                        let b2 = b * b;
                        b2 * b2
                    });
                    let n_mid = libm::sqrt(w_mid[0] * w_mid[0] + w_mid[1] * w_mid[1] + w_mid[2] * w_mid[2]);
                    let mut g_lo_mid = 0.0f64;
                    let mut g_hi_mid = 0.0f64;
                    for k in 0..3 {
                        let ak = w_mid[k] / n_mid;
                        g_lo_mid += ak * elo[k];
                        g_hi_mid += ak * ehi[k];
                    }
                    let mut slack = 0.0f64;
                    for m in 0..3 {
                        if rb[m] <= 0.0 || rbh[m] <= 0.0 {
                            continue;
                        }
                        let j1 = (m + 1) % 3;
                        let j2 = (m + 2) % 3;
                        let other_min2 = wl[j1] * wl[j1] + wl[j2] * wl[j2];
                        let factor_m = if other_min2 == 0.0 {
                            4.0 / rbl[m]
                        } else {
                            let x = libm::pow(3.0 * other_min2, 0.125).clamp(rbl[m], rbh[m]);
                            let x2 = x * x;
                            let x4 = x2 * x2;
                            4.0 * (x2 * x) / libm::sqrt(x4 * x4 + other_min2)
                        };
                        let ps = [a_lo[m] * t_lo_v2, a_lo[m] * t_hi_v2, a_hi[m] * t_lo_v2, a_hi[m] * t_hi_v2];
                        let ag_lo = ps[0].min(ps[1]).min(ps[2]).min(ps[3]);
                        let ag_hi = ps[0].max(ps[1]).max(ps[2]).max(ps[3]);
                        let diff_m = (elo[m] - ag_hi).abs().max((ehi[m] - ag_lo).abs());
                        slack += factor_m * diff_m * rb[m];
                    }
                    slack = slack * (1.0 + 1e-9) + 1e-12;
                    let cand_lo = t_lo_v2.max(g_lo_mid - slack);
                    let cand_hi = t_hi_v2.min(g_hi_mid + slack);
                    if cand_lo <= cand_hi {
                        t_lo = cand_lo;
                        t_hi = cand_hi;
                    }
                }
                out_lo = out_lo.min(t_lo);
                out_hi = out_hi.max(t_hi);
                true
            };

            for ri in ri_min..=ri_max {
                for qi in qi_min..=qi_max {
                    let qf = qi as f64;
                    let rf = ri as f64;
                    let sum_i = (qi + ri) as f64;
                    if s_lo <= sum_i + 1.0 && s_hi >= sum_i {
                        let bl = [sum_i + 1.0 - s_hi, q_lo - qf, r_lo - rf];
                        let bh = [sum_i + 1.0 - s_lo, q_hi - qf, r_hi - rf];
                        if !eval_tri([(qi, ri), (qi + 1, ri), (qi, ri + 1)], bl, bh) {
                            return (-global.0, global.1);
                        }
                    }
                    if s_hi >= sum_i + 1.0 && s_lo <= sum_i + 2.0 {
                        let bl = [s_lo - (sum_i + 1.0), qf + 1.0 - q_hi, rf + 1.0 - r_hi];
                        let bh = [s_hi - (sum_i + 1.0), qf + 1.0 - q_lo, rf + 1.0 - r_lo];
                        if !eval_tri([(qi + 1, ri + 1), (qi, ri + 1), (qi + 1, ri)], bl, bh) {
                            return (-global.0, global.1);
                        }
                    }
                }
            }
        }
    }
    if out_lo > out_hi || !out_lo.is_finite() || !out_hi.is_finite() {
        return (-global.0, global.1);
    }
    let lo_m = out_lo * amplitude_m;
    let hi_m = out_hi * amplitude_m;
    let pad = 1e-9 * lo_m.abs().max(hi_m.abs()) + 1e-12;
    ((lo_m - pad).max(-global.0), (hi_m + pad).min(global.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize, lo: f32, hi: f32) -> Exemplar {
        let cnt = n * n;
        Exemplar { n, h: (0..cnt).map(|k| lo + (hi - lo) * k as f32 / (cnt - 1) as f32).collect() }
    }

    fn hex(d: [u8; 32]) -> String {
        d.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn soft_clip_is_identity_within_the_knee_bounded_monotone_and_c1() {
        // spec: GEN-233, TEST-240
        for k in -2500..=2500 {
            let e = f64::from(k) * 0.001;
            assert_eq!(soft_clip(e).to_bits(), e.to_bits());
        }
        let mut last = f64::NEG_INFINITY;
        for k in -20_000..=20_000 {
            let e = f64::from(k) * 0.005;
            let c = soft_clip(e);
            assert!(c.abs() <= SOFT_CLIP_MAX, "{e} -> {c}");
            assert!(c >= last, "not monotone at {e}");
            last = c;
        }
        assert!(soft_clip(1.0e9).abs() <= SOFT_CLIP_MAX);
        let h = 1e-7;
        for s in [1.0, -1.0] {
            let k = s * SOFT_CLIP_KNEE;
            let inner = (soft_clip(k) - soft_clip(k - s * h)) / h;
            let outer = (soft_clip(k + s * h) - soft_clip(k)) / h;
            assert!((inner - outer).abs() < 1e-6, "kink at {k}: {inner} vs {outer}");
        }
    }

    #[test]
    fn a_pack_clips_ranges_and_hashes() {
        // spec: GEN-233, TEST-240
        let e = ramp(16, -7.0, 3.0);
        let pack = StampPack::new(vec![("test".to_string(), 2.0, vec![e.clone()])]).unwrap();
        let (idx, f) = pack.family("test").unwrap();
        assert_eq!(idx, 0);
        assert!(pack.family("none").is_none());
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for (src, got) in e.h.iter().zip(&f.exemplars[0].h) {
            assert!(f64::from(*got).abs() <= SOFT_CLIP_MAX);
            if f64::from(*src).abs() <= SOFT_CLIP_KNEE {
                assert_eq!(src.to_bits(), got.to_bits());
            }
            lo = lo.min(*got);
            hi = hi.max(*got);
        }
        assert_eq!(f.min.to_bits(), lo.to_bits());
        assert_eq!(f.max.to_bits(), hi.to_bits());
        assert!(f.min < -3.0 && f.max > 2.9);
        assert_eq!(pack.families().len(), 1);
        // the same input, the same hash
        let again = StampPack::new(vec![("test".to_string(), 2.0, vec![e.clone()])]).unwrap();
        assert_eq!(pack.hash(), again.hash());
        // one texel changed, another hash
        let mut e2 = e.clone();
        e2.h[100] += 0.25;
        let other = StampPack::new(vec![("test".to_string(), 2.0, vec![e2])]).unwrap();
        assert_ne!(pack.hash(), other.hash());
    }

    #[test]
    fn a_pack_refuses_a_family_without_zero_in_its_range_an_empty_family_and_a_wrong_size() {
        // spec: GEN-233, TEST-240
        let err = StampPack::new(vec![("flat".to_string(), 2.0, vec![ramp(8, 0.5, 4.0)])]).unwrap_err();
        assert!(err.contains("flat") && err.contains("0"), "{err}");
        assert!(StampPack::new(vec![("none".to_string(), 2.0, Vec::new())]).is_err());
        let bad = Exemplar { n: 8, h: vec![0.0; 63] };
        assert!(StampPack::new(vec![("bad".to_string(), 2.0, vec![bad])]).is_err());
    }

    #[test]
    fn the_hex_blend_is_continuous_and_its_weights_vanish_at_the_far_edge() {
        // spec: GEN-232, TEST-240
        let mut last: Option<f64> = None;
        for k in 0..4000 {
            let p = [k as f64 * 0.05, 13.0 + k as f64 * 0.031];
            let t = hex_taps(p, 100.0);
            let s: f64 = t.iter().map(|x| x.2).sum();
            assert!(s > 0.0);
            let blend: f64 = t.iter().map(|x| x.2 / s * (x.0 * 7 + x.1 * 3) as f64).sum();
            if let Some(l) = last {
                assert!((blend - l).abs() < 1.0, "jump at {k}: {l} -> {blend}");
            }
            last = Some(blend);
        }
    }

    #[test]
    #[ignore = "slow: makes the built-in pack"]
    fn the_builtin_pack_holds_zero_in_both_ranges() {
        // spec: GEN-233, TEST-240
        let pack = builtin();
        for f in pack.families() {
            println!("{}: min {} max {}", f.name, f.min, f.max);
            assert!(f.min <= 0.0 && f.max >= 0.0);
        }
        println!("hash {}", hex(pack.hash()));
        assert_eq!(pack.families().len(), 2);
    }

    #[test]
    fn exemplar_bounds_pyramid_is_sound_and_nested_including_odd_sizes() {
        // spec: GEN-203, LOD-012, TEST-242
        for n in [17usize, 32, 63] {
            let mut h = Vec::with_capacity(n * n);
            for y in 0..n {
                for x in 0..n {
                    let hval = hash3(x as i64, y as i64, n as i64, 0x7711);
                    h.push((unit(hval) * 5.0 - 2.5) as f32);
                }
            }
            let ex = Exemplar { n, h };
            let eb = ExemplarBounds::build(&ex);
            let mut last = 1u64;
            let mut next = || {
                last = last.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((last >> 33) as usize) % n
            };
            for _ in 0..400 {
                let (a, b) = (next(), next());
                let (c, d) = (next(), next());
                let (i0, i1) = (a.min(b), a.max(b));
                let (j0, j1) = (c.min(d), c.max(d));
                let (lo, hi) = eb.box_range(&ex, i0, i1, j0, j1);
                let (mut exact_lo, mut exact_hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for y in j0..=j1 {
                    for x in i0..=i1 {
                        let v = f64::from(ex.h[y * n + x]);
                        exact_lo = exact_lo.min(v);
                        exact_hi = exact_hi.max(v);
                    }
                }
                assert!(lo <= exact_lo && hi >= exact_hi, "n={n} [{i0},{i1}]x[{j0},{j1}]: [{lo},{hi}] misses [{exact_lo},{exact_hi}]");
                let (si0, si1) = ((i0 + 1).min(i1), i1.saturating_sub(1).max((i0 + 1).min(i1)));
                let (sj0, sj1) = ((j0 + 1).min(j1), j1.saturating_sub(1).max((j0 + 1).min(j1)));
                let (slo, shi) = eb.box_range(&ex, si0, si1, sj0, sj1);
                assert!(lo <= slo && hi >= shi, "n={n} inner [{slo},{shi}] not in outer [{lo},{hi}]");
            }
        }
    }

    #[test]
    fn stamp_cap_bounds_are_sound_nested_and_tight_at_level_20() {
        // spec: GEN-203, LOD-012, TEST-242
        let make = |s: u32| -> Exemplar {
            let n = 64usize;
            let mut h = Vec::with_capacity(n * n);
            for y in 0..n {
                for x in 0..n {
                    let fx = x as f64 / n as f64 * core::f64::consts::TAU;
                    let fy = y as f64 / n as f64 * core::f64::consts::TAU;
                    let v = 1.6 * libm::sin(2.0 * fx + f64::from(s)) * libm::cos(2.0 * fy) + 0.5 * libm::sin(4.0 * fx - 3.0 * fy);
                    h.push(v as f32);
                }
            }
            Exemplar { n, h }
        };
        let pack = StampPack::new(vec![("rock".to_string(), 2.0, vec![make(1), make(2), make(3)])]).unwrap();
        let fam = &pack.families()[0];
        let eb = pack.family_bounds(0);
        let cell_m = 112.0;
        let texel_m = 2.0;
        let amp = 3.0;
        let salt_v = 0x51a0_0001u32;
        let s3 = libm::sqrt(3.0);
        let global = ((-f64::from(fam.min)).max(0.0) * s3 * amp, f64::from(fam.max).max(0.0) * s3 * amp);
        let fall = |vi: i64, vj: i64| -> [f64; 2] {
            let ang = unit(hash3(vi, vj, 0, 0xfa11)) * core::f64::consts::TAU;
            [libm::cos(ang), libm::sin(ang)]
        };

        let turn = HEX_TURN_DEG.to_radians();
        let (cs, sn) = (libm::cos(turn), libm::sin(turn));
        let radii_m = [0.64, 6.4, 20.0, 40.0, 64.0];
        let mut l20_widths = Vec::new();
        for case in 0..32usize {
            // Mix interior points and points straddling hex triangle edges/vertices (in unrotated face-plane metres).
            let pc_unrot = match case % 4 {
                0 => {
                    let v = hex_vertex(case as i64, 1, cell_m);
                    [cs * v[0] + sn * v[1], -sn * v[0] + cs * v[1]]
                }
                1 => {
                    let v0 = hex_vertex(0, 0, cell_m);
                    let v1 = hex_vertex(1, 0, cell_m);
                    let rx = 0.5 * (v0[0] + v1[0]) + (case as f64) * 0.13;
                    let ry = 0.5 * (v0[1] + v1[1]) - (case as f64) * 0.07;
                    [cs * rx + sn * ry, -sn * rx + cs * ry]
                }
                _ => [case as f64 * 17.3 - 90.0, case as f64 * 23.1 - 120.0],
            };
            let mut prev: Option<(f64, f64)> = None;
            for &rad in &radii_m {
                let (lo, hi) =
                    stamp_cap_bounds(fam, eb, cell_m, texel_m, salt_v, amp, 0, pc_unrot[0], pc_unrot[1], rad, rad * 0.9, &fall, global);
                assert!(lo >= -global.0 - 1e-12 && hi <= global.1 + 1e-12 && lo <= hi);
                if (rad - 6.4).abs() < 1e-9 {
                    l20_widths.push(hi - lo);
                }
                if let Some((plo, phi)) = prev {
                    assert!(lo <= plo + 1e-6 && hi >= phi - 1e-6, "case {case} rad={rad}: inner [{plo}, {phi}] not in outer [{lo}, {hi}]");
                }
                // Off-centre child rectangle strictly inside [pc_unrot +- (rad, rad*0.9)].
                let child_hx = rad * 0.35;
                let child_hy = rad * 0.9 * 0.35;
                let ang = (case as f64) * 1.1;
                let ccx = pc_unrot[0] + 0.5 * rad * libm::cos(ang);
                let ccy = pc_unrot[1] + 0.5 * rad * 0.9 * libm::sin(ang);
                let (clo, chi) = stamp_cap_bounds(fam, eb, cell_m, texel_m, salt_v, amp, 0, ccx, ccy, child_hx, child_hy, &fall, global);
                assert!(
                    lo <= clo + 1e-6 && hi >= chi - 1e-6,
                    "case {case} rad={rad}: off-centre child [{clo}, {chi}] not in outer [{lo}, {hi}]"
                );
                // Soundness over sampled points in the unrotated rectangle rotated into the hex plane.
                for k in 0..80usize {
                    let rx = pc_unrot[0] + (unit(hash3(case as i64, k as i64, (rad * 10.0) as i64, 0x11)) * 2.0 - 1.0) * rad;
                    let ry = pc_unrot[1] + (unit(hash3(case as i64, k as i64, (rad * 10.0) as i64, 0x22)) * 2.0 - 1.0) * (rad * 0.9);
                    let pt = [cs * rx - sn * ry, sn * rx + cs * ry];
                    let v = amp * stamp_value(fam, cell_m, texel_m, salt_v, 0, pt, &|i, j| fall(i, j));
                    assert!(v >= lo && v <= hi, "case {case} rad={rad} pt={pt:?}: {v} outside [{lo}, {hi}]");
                }
                prev = Some((lo, hi));
            }
        }
        l20_widths.sort_by(f64::total_cmp);
        let p50 = l20_widths[l20_widths.len() / 2];
        let gwidth = global.0 + global.1;
        assert!(p50 < 0.6 * gwidth, "expected L20 cap p50 width {p50:.2} m < 60% of global {gwidth:.2} m");
    }
}
