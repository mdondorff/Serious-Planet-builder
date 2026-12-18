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

/// A pack of stamp families with its content hash (GEN-233).
#[derive(Clone, Debug, PartialEq)]
pub struct StampPack {
    families: Vec<Family>,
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
        Ok(StampPack { families: out, hash: sha.finish() })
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
/// cache); the six exemplars are pure functions made on scoped threads and joined in a fixed order, so the bytes do not depend on scheduling.
pub fn builtin() -> Arc<StampPack> {
    static PACK: OnceLock<Arc<StampPack>> = OnceLock::new();
    PACK.get_or_init(|| {
        let made: Vec<Vec<Exemplar>> = std::thread::scope(|s| {
            let handles: Vec<Vec<_>> = (0..2u32)
                .map(|kind| {
                    (0..EXEMPLARS_PER_FAMILY)
                        .map(|index| s.spawn(move || make_exemplar_with(BUILTIN_PACK_SEED, kind, index, &ExParams::of(kind), EXEMPLAR_N)))
                        .collect()
                })
                .collect();
            handles.into_iter().map(|row| row.into_iter().map(|h| h.join().expect("exemplar thread")).collect()).collect()
        });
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
}
