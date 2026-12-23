//! The clump mask (ADR 0147 point 2): a union of smooth compact bumps `K = (1 - rho^2)^2` in planet-fixed 3D at `R d`, hashed from the placement seed, the mask salt and
//! the 3D cell. No grid, plane or face seam, no world read. Pure f64 with `libm` and integer hashing (CON-14).

use std::collections::HashMap;

use planet_core::hash::hash_u64s;
use planet_core::Vec3;

use super::kinds::{CoverKind, CoverKindTable, MaskParams, MaskSource, BLOB_COUNT_CAP};

const MASK_TAG: u64 = 0x6d61_736b;

fn unit(h: u64) -> f64 {
    ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

/// One blob: centre in planet-fixed metres and radius.
#[derive(Clone, Copy, Debug)]
pub struct Blob {
    pub c: Vec3,
    pub r: f64,
}

type BlobMemo = HashMap<(i64, i64, i64), Vec<Blob>>;

/// One clump mask over 3D cells of edge `1.5 L` (the largest blob radius): every blob reaching a point has its centre in the point's cell or one of its 26 neighbours.
#[derive(Clone, Debug)]
pub struct ClumpMask {
    pub params: MaskParams,
    pub seed: u64,
    cell_m: f64,
    r_lo: f64,
    r_hi: f64,
    mu: f64,
}

impl ClumpMask {
    pub fn new(params: MaskParams, seed: u64) -> Self {
        let (r_lo, r_hi) = params.radii();
        Self { params, seed, cell_m: r_hi, r_lo, r_hi, mu: params.mu() }
    }

    fn cell_blobs(&self, c: (i64, i64, i64)) -> Vec<Blob> {
        let key = [c.0 as u64, c.1 as u64, c.2 as u64];
        let salt = MASK_TAG ^ self.params.salt;
        let seed = self.seed;
        let u = unit(hash_u64s(salt, &[seed, key[0], key[1], key[2], 0]));
        // The inverse CDF of Poisson(mu), capped (the refusal bounds the tail).
        let mut p = libm::exp(-self.mu);
        let mut cdf = p;
        let mut n = 0u32;
        while u >= cdf && n < BLOB_COUNT_CAP {
            n += 1;
            p *= self.mu / f64::from(n);
            cdf += p;
        }
        (0..n)
            .map(|j| {
                let h = |k: u64| unit(hash_u64s(salt, &[seed, key[0], key[1], key[2], 1 + 4 * u64::from(j) + k]));
                let cx = (c.0 as f64 + h(0)) * self.cell_m;
                let cy = (c.1 as f64 + h(1)) * self.cell_m;
                let cz = (c.2 as f64 + h(2)) * self.cell_m;
                Blob { c: Vec3::new(cx, cy, cz), r: self.r_lo + (self.r_hi - self.r_lo) * h(3) }
            })
            .collect()
    }

    /// The mask value at the planet-fixed point `p` (metres, `R d`); the memo of per-cell blobs changes nothing.
    fn eval_with(&self, p: Vec3, memo: &mut BlobMemo) -> f64 {
        let ix = libm::floor(p.x / self.cell_m) as i64;
        let iy = libm::floor(p.y / self.cell_m) as i64;
        let iz = libm::floor(p.z / self.cell_m) as i64;
        let mut keep = 1.0f64;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let c = (ix + dx, iy + dy, iz + dz);
                    let blobs = memo.entry(c).or_insert_with(|| self.cell_blobs(c));
                    for b in blobs.iter() {
                        let d = p - b.c;
                        let d2 = d.dot(d);
                        let r2 = b.r * b.r;
                        if d2 < r2 {
                            let t = 1.0 - d2 / r2;
                            keep *= 1.0 - t * t;
                        }
                    }
                }
            }
        }
        1.0 - keep
    }

    pub fn eval(&self, p: Vec3) -> f64 {
        self.eval_with(p, &mut HashMap::new())
    }
}

/// The masks of one table for one placement seed, with the per-cell blob memos (one `Ev` owns one; the memos only save work).
pub struct MaskSet {
    own: HashMap<u16, (ClumpMask, BlobMemo)>,
    groups: Vec<(ClumpMask, BlobMemo)>,
}

impl MaskSet {
    pub fn new(table: &CoverKindTable, seed: u64) -> Self {
        let mut own = HashMap::new();
        for k in &table.kinds {
            if let MaskSource::Own(p) | MaskSource::ComplementTimesOwn { own: p, .. } = &k.dist.mask {
                own.insert(k.id, (ClumpMask::new(*p, seed), HashMap::new()));
            }
        }
        let groups = table.groups.iter().map(|(_, p)| (ClumpMask::new(*p, seed), HashMap::new())).collect();
        Self { own, groups }
    }

    /// The kind's mask value at the planet-fixed point `p`.
    pub fn value(&mut self, k: &CoverKind, p: Vec3) -> f64 {
        match &k.dist.mask {
            MaskSource::None => 1.0,
            MaskSource::Own(_) => {
                let (m, memo) = self.own.get_mut(&k.id).expect("an own mask");
                m.eval_with(p, memo)
            }
            MaskSource::Group(i) => {
                let (m, memo) = &mut self.groups[*i];
                m.eval_with(p, memo)
            }
            MaskSource::ComplementTimesOwn { group, .. } => {
                let mg = {
                    let (m, memo) = &mut self.groups[*group];
                    m.eval_with(p, memo)
                };
                let (m, memo) = self.own.get_mut(&k.id).expect("an own mask");
                (1.0 - mg) * m.eval_with(p, memo)
            }
        }
    }
}
