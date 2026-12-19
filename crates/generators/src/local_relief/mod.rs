//! The local relief of a world with a relief recipe table (GEN-230 to GEN-234, ADR 0144): the compiled plan, the recipe weights and shares, the
//! relief `R = sum_i s_i r_i v_i` at a point and its proven negative bound `A_neg`. The erosion field reads the drivers and draws the relief
//! (`crate::erosion_relief`); this module is pure arithmetic over the plan.
//!
//! Origins (CON-27): the integer hash's finalizer is the "lowbias32" parameter set (C. Wellons, hash-prospector, public domain); the gradient noise is
//! K. Perlin's improved noise (SIGGRAPH 2002); the hex tiling of exemplars is Heitz and Neyret 2018 (ADR 0144); derivative damping and domain warping
//! are known procedural-terrain techniques. Each is own code.

pub mod noise;
pub mod plan;
pub mod sha256;
pub mod stamps;

use plan::{CompiledMethod, ReliefPlan, DRIVERS, MAX_RECIPES};
use planet_world_def::relief::ReliefTable;
use stamps::StampPack;
use std::sync::Arc;

/// The stage's version (GEN-230): it enters the field's keys.
pub const LOCAL_RELIEF_VERSION: u32 = 1;
/// The land split's width over the sea level (GEN-230).
pub const RELIEF_SPLIT_M: f64 = 2.5;
/// The shore band's floor (GEN-234).
pub const SHORE_BAND_MIN_M: f64 = 0.5;
/// The shore band over `A_neg` (smoothstep's exact factor, GEN-234).
pub const SHORE_BAND_FACTOR: f64 = 1.125;
/// `w_r = 1` within this distance of a bowl cell, in layer cells (GEN-234).
pub const LAKE_REACH_FULL_CELLS: f64 = 2.0;
/// `w_r = 0` from this distance, in layer cells (GEN-234).
pub const LAKE_REACH_CELLS: f64 = 3.0;
/// Driver nodes at every this many layer cell centres of a face (GEN-231).
pub const NODE_STRIDE_CELLS: i64 = 2;
/// The largest displacement of the node read's point, in node spacings (GEN-231).
pub const NODE_JITTER: f64 = 0.6;
/// The declared reach of the relief's reads, in layer cells (GEN-231).
pub const NODE_REACH_CELLS: u32 = 7;
/// The index of the first node driver in the driver order (the point drivers `slope_deg` and `curvature` come first).
pub const FIRST_NODE_DRIVER: usize = 2;

/// What the relief at one point reads (GEN-231, GEN-232).
#[derive(Clone, Debug)]
pub struct PointIn {
    /// The world point in metres (the unit direction times the body radius) and the unit up direction.
    pub p: [f64; 3],
    pub d: [f64; 3],
    /// The fall-line gradient of the driver surface `B_s + L_s` (tangent, metres per metre).
    pub grad: [f64; 3],
    pub slope_deg: f64,
    pub curvature: f64,
    /// `B + L` minus the sea level at the point (the response's height).
    pub height_over_sea_m: f64,
    /// Per recipe: the lattice read of its node products (GEN-231).
    pub lattice: [f64; MAX_RECIPES],
    /// The faces the stamps read, each with its rotated face-plane point in metres and its convex weight `w_f` (GEN-230); `nfaces` of them.
    pub faces: [(u8, [f64; 2], f64); 3],
    pub nfaces: usize,
}

/// The relief at a point: `R`, the point's proven bounds `A_neg` and `A_pos` (both `>= 0`, `-A_neg <= R <= A_pos`, GEN-203) and the shares.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReliefAt {
    pub r: f64,
    pub a_neg: f64,
    pub a_pos: f64,
    pub shares: [f64; MAX_RECIPES],
}

/// A compiled relief recipe table with the stamp packs it reads.
pub struct LocalRelief {
    plan: ReliefPlan,
    packs: Vec<Arc<StampPack>>,
    key: u64,
}

fn trap(t: Option<[f64; 4]>, x: f64) -> f64 {
    match t {
        Some(t) => crate::surface_material::trapezoid(t, x),
        None => 1.0,
    }
}

fn hash8(b: &[u8]) -> u64 {
    let h = sha256::sha256(b);
    u64::from_le_bytes([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]])
}

impl LocalRelief {
    /// Compiles `table` of body `body` (GEN-232) for a world of `seed` on a body of radius `radius_m`, the stamp ids supplied by `packs`.
    pub fn compile(table: &ReliefTable, body: &str, seed: u64, radius_m: f64, packs: &[Arc<StampPack>]) -> Result<LocalRelief, String> {
        let plan = ReliefPlan::compile(table, body, seed, radius_m, packs)?;
        let key = Self::key_for_version(LOCAL_RELIEF_VERSION, table, body, &plan);
        Ok(LocalRelief { plan, packs: packs.to_vec(), key })
    }

    /// Computes the relief key for an explicit stage `version` (GEN-230, TEST-240).
    pub fn key_for_version(version: u32, table: &ReliefTable, body: &str, plan: &ReliefPlan) -> u64 {
        let mut values = vec![u64::from(version), hash8(&table.canonical_bytes(body)), hash8(&plan.bytes())];
        for h in plan.pack_hashes() {
            values.push(hash8(h));
        }
        planet_core::hash::hash_u64s(0x6c72_6c66, &values)
    }

    /// What the relief adds to the field's keys (GEN-230).
    pub fn key(&self) -> u64 {
        self.key
    }

    pub fn plan(&self) -> &ReliefPlan {
        &self.plan
    }

    /// Whether any recipe's weight reads node driver `k` (driver order).
    pub fn reads_driver(&self, k: usize) -> bool {
        self.plan.recipes().iter().any(|r| r.when[k].is_some())
    }

    /// The largest tiling cell of the stamp recipes in metres (0 without one): the stamps read the drivers at hex vertices up to a cell away.
    pub fn max_stamp_cell_m(&self) -> f64 {
        self.plan.recipes().iter().fold(0.0, |a, r| match r.method {
            CompiledMethod::Stamps { cell_m, .. } => a.max(cell_m),
            CompiledMethod::Noise(_) => a,
        })
    }

    /// Whether any recipe is a stamp recipe.
    pub fn has_stamps(&self) -> bool {
        self.plan.recipes().iter().any(|r| matches!(r.method, CompiledMethod::Stamps { .. }))
    }

    /// The product of recipe `i`'s node-driver trapezoids at a node with drivers `nd` (all drivers, point drivers ignored), per recipe (GEN-231).
    pub fn node_products(&self, nd: &[f64; DRIVERS]) -> [f64; MAX_RECIPES] {
        let mut out = [0.0; MAX_RECIPES];
        for (o, r) in out.iter_mut().zip(self.plan.recipes()) {
            let mut p = 1.0;
            for (t, x) in r.when[FIRST_NODE_DRIVER..].iter().zip(&nd[FIRST_NODE_DRIVER..]) {
                if t.is_some() {
                    p *= trap(*t, *x);
                }
            }
            *o = p;
        }
        out
    }

    /// The weights `w_i` (GEN-232): each recipe's lattice read times its point-driver trapezoids; where the non-fallback sum `S` exceeds 1 each is
    /// divided by it; the fallback's is `max(0, 1 - S)` times its own.
    pub fn weights(&self, lattice: &[f64; MAX_RECIPES], slope_deg: f64, curvature: f64) -> [f64; MAX_RECIPES] {
        let mut w = [0.0; MAX_RECIPES];
        let fb = self.plan.fallback();
        let mut s = 0.0;
        for (i, r) in self.plan.recipes().iter().enumerate() {
            w[i] = lattice[i] * trap(r.when[0], slope_deg) * trap(r.when[1], curvature);
            if i != fb {
                s += w[i];
            }
        }
        if s > 1.0 {
            for (i, wi) in w.iter_mut().enumerate() {
                if i != fb {
                    *wi /= s;
                }
            }
        }
        w[fb] *= (1.0 - s).max(0.0);
        w
    }

    /// The shares `s_i = W (w_i / m)^p / sum_j (w_j / m)^p`, `m = max w`, `W = min(1, sum w)`, `p` the blend power by repeated multiplication;
    /// all 0 where `m = 0` (GEN-232).
    pub fn shares(&self, w: &[f64; MAX_RECIPES]) -> [f64; MAX_RECIPES] {
        let n = self.plan.recipes().len();
        let m = w[..n].iter().fold(0.0f64, |a, &b| a.max(b));
        let mut s = [0.0; MAX_RECIPES];
        if m <= 0.0 {
            return s;
        }
        let total: f64 = w[..n].iter().sum();
        let big_w = total.min(1.0);
        let mut sum = 0.0;
        for i in 0..n {
            let q = w[i] / m;
            let mut v = q;
            for _ in 1..self.plan.blend_power() {
                v *= q;
            }
            s[i] = v;
            sum += v;
        }
        for v in s[..n].iter_mut() {
            *v = big_w * *v / sum;
        }
        s
    }

    /// The amplitude response `r_i` (GEN-232): the slope trapezoid floored at the slope floor, times the height trapezoid (an absent trapezoid is 1).
    pub fn response(&self, i: usize, slope_deg: f64, height_over_sea_m: f64) -> f64 {
        let r = &self.plan.recipes()[i];
        let s = match r.response_slope_deg {
            Some(t) => r.slope_floor + (1.0 - r.slope_floor) * crate::surface_material::trapezoid(t, slope_deg),
            None => 1.0,
        };
        s * trap(r.response_height_over_sea_m, height_over_sea_m)
    }

    /// The bounds `(neg, pos)` of `v_i` at a point whose stamps read faces of weights summing to 1 with `sum w_f^2 = sw2` (GEN-203).
    pub fn bounds_at(&self, i: usize, sw2: f64) -> (f64, f64) {
        let r = &self.plan.recipes()[i];
        match r.method {
            CompiledMethod::Noise(_) => (r.neg, r.pos),
            CompiledMethod::Stamps { .. } => {
                let k = 1.0 / libm::sqrt(sw2);
                (r.neg * k, r.pos * k)
            }
        }
    }

    /// Bitmask with one bit per compiled recipe in the plan.
    pub fn all_recipes_mask(&self) -> u8 {
        let n = self.plan.recipes().len();
        if n >= 8 {
            u8::MAX
        } else {
            ((1u16 << n) - 1) as u8
        }
    }

    /// The relief's range `(neg, pos)` (both `>= 0`) over the recipes selected by `mask` (GEN-203), using stamp face-weight sum-of-squares floor
    /// `sw2_min` (`1.0` interior, `0.5` edge band, `1.0 / 3.0` corner) and optional cap `height_over_sea_m` interval to prune recipes whose height
    /// response trapezoid is identically 0 over the cap.
    pub fn range_for_mask(&self, mask: u8, sw2_min: f64, height_over_sea_range: Option<(f64, f64)>) -> (f64, f64) {
        let (mut neg, mut pos) = (0.0f64, 0.0f64);
        for (i, r) in self.plan.recipes().iter().enumerate() {
            if (mask & (1u8 << i)) == 0 {
                continue;
            }
            if let (Some((hlo, hhi)), Some(tr)) = (height_over_sea_range, r.response_height_over_sea_m) {
                // Strict inequalities: step trapezoids (tr[0] == tr[1] or tr[2] == tr[3]) evaluate to 1.0 at the boundary.
                if hhi < tr[0] || hlo > tr[3] {
                    continue;
                }
            }
            let (n, p) = self.bounds_at(i, sw2_min);
            neg = neg.max(n);
            pos = pos.max(p);
        }
        (neg, pos)
    }

    /// The relief's range `(neg, pos)` over the whole body (GEN-203's global fallback): the largest of every recipe's, stamps at a cube corner (3, not `sqrt 3`).
    pub fn global_range(&self) -> (f64, f64) {
        self.range_for_mask(self.all_recipes_mask(), 1.0 / 3.0, None)
    }

    /// `v_i` at response 1 (GEN-232): the noise value, or the stamps of every face the point reads blended by `sum w_f x_f / sqrt(sum w_f^2)` (GEN-230).
    /// `fall(face, cell_m, i, j)` is the unit face-plane fall vector at hex vertex `(i, j)` of a stamp recipe's tiling on `face`.
    pub fn value(&self, i: usize, pt: &PointIn, fall: &dyn Fn(u8, f64, i64, i64) -> [f64; 2]) -> f64 {
        let r = &self.plan.recipes()[i];
        match &r.method {
            CompiledMethod::Noise(nr) => noise::noise_value(nr, pt.p, pt.d, pt.grad),
            CompiledMethod::Stamps { pack, family, cell_m, texel_m, salt, .. } => {
                let fam = &self.packs[*pack].families()[*family];
                let (mut acc, mut w2) = (0.0, 0.0);
                for &(face, plane, wf) in &pt.faces[..pt.nfaces] {
                    if wf > 0.0 {
                        let x = stamps::stamp_value(fam, *cell_m, *texel_m, *salt, face, plane, &|a, b| fall(face, *cell_m, a, b));
                        acc += wf * x;
                        w2 += wf * wf;
                    }
                }
                r.amplitude_m * acc / libm::sqrt(w2)
            }
        }
    }

    /// The blended relief at a point (GEN-232): `R = sum_i s_i r_i v_i`, `A_neg = sum_i s_i r_i neg_i`, and `A_pos = sum_i s_i r_i pos_i`,
    /// with no weight threshold (a recipe of share or response 0 adds exactly 0 and is not evaluated).
    pub fn relief(&self, pt: &PointIn, fall: &dyn Fn(u8, f64, i64, i64) -> [f64; 2]) -> ReliefAt {
        let w = self.weights(&pt.lattice, pt.slope_deg, pt.curvature);
        let shares = self.shares(&w);
        let sw2: f64 = pt.faces[..pt.nfaces].iter().map(|f| f.2 * f.2).sum();
        let (mut r, mut a_neg, mut a_pos) = (0.0, 0.0, 0.0);
        for (i, &s) in shares.iter().enumerate().take(self.plan.recipes().len()) {
            if s <= 0.0 {
                continue;
            }
            let k = s * self.response(i, pt.slope_deg, pt.height_over_sea_m);
            if k <= 0.0 {
                continue;
            }
            let (neg, pos) = self.bounds_at(i, sw2);
            r += k * self.value(i, pt, fall);
            a_neg += k * neg;
            a_pos += k * pos;
        }
        ReliefAt { r, a_neg, a_pos, shares }
    }
}
