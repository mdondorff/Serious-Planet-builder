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
/// The band-limit version (GEN-236): enters height and mesh keys when local relief is active.
pub const LOCAL_RELIEF_BAND_LIMIT_VERSION: u32 = 1;
/// The cap-bounds version (GEN-203, LOD-012): enters `SelectionCache` keys when local relief is active.
pub const LOCAL_RELIEF_BOUNDS_VERSION: u32 = 1;
/// Effective wavelength factor of a stamp recipe relative to its hex `cell_m` (GEN-236): `lambda_stamp = 0.5 * cell_m`.
pub const STAMP_WAVELENGTH_FACTOR: f64 = 0.5;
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
    /// `GEN-222` break-up noise at `d` in `[0, 1]` (`0.5` when no recipe has point break-up, `GEN-239`).
    pub breakup: f64,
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

#[inline]
fn perturb(x: f64, k: f64, breakup: f64) -> f64 {
    if k > 0.0 {
        x + k * (breakup - 0.5)
    } else {
        x
    }
}

fn hash8(b: &[u8]) -> u64 {
    let h = sha256::sha256(b);
    u64::from_le_bytes([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]])
}

/// Canonical vertex spacing in metres for a tile of `level` and `cells` cells on a body of radius `radius_m` (GEN-236),
/// matching `LodParams::sample_spacing` bit for bit (`2.0 * band_spacing_m(L, cells, R) == band_spacing_m(L - 1, cells, R)`).
pub fn band_spacing_m(level: u8, cells: u32, radius_m: f64) -> f64 {
    radius_m * core::f64::consts::FRAC_PI_2 / (1u64 << level) as f64 / f64::from(cells)
}

/// Smooth band-limit weight `smoothstep(2 s, 4 s, lambda)` (GEN-236): `0.0` at and under `2 s`, `1.0` from `4 s`.
pub fn band_weight(lambda_m: f64, spacing_m: f64) -> f64 {
    let lo = 2.0 * spacing_m;
    let hi = 4.0 * spacing_m;
    if lambda_m <= lo {
        0.0
    } else if lambda_m >= hi {
        1.0
    } else {
        let t = (lambda_m - lo) / (hi - lo);
        t * t * (3.0 - 2.0 * t)
    }
}

/// Monotone per-cap bounds on the point drivers and node-product lattice (GEN-203, LOD-012).
#[derive(Clone, Copy, Debug)]
pub struct CapDrivers {
    pub slope_deg: (f64, f64),
    pub curvature: (f64, f64),
    pub lattice_min: [f64; MAX_RECIPES],
}

impl CapDrivers {
    /// Unbounded driver intervals (safe conservative fallback for caps outside the stencil band).
    pub const fn unbounded() -> Self {
        Self { slope_deg: (0.0, 90.0), curvature: (f64::NEG_INFINITY, f64::INFINITY), lattice_min: [0.0; MAX_RECIPES] }
    }
}

impl Default for CapDrivers {
    fn default() -> Self {
        Self::unbounded()
    }
}

/// Unimodal trapezoid range `(min, max)` over `[lo, hi]` widened by `+-0.5 * breakup`.
fn trap_interval(tr: [f64; 4], lo: f64, hi: f64, breakup: f64) -> (f64, f64) {
    if !(lo.is_finite() && hi.is_finite()) || lo > hi {
        return (0.0, 1.0);
    }
    let pad = 0.5 * breakup;
    let a = lo - pad;
    let b = hi + pad;
    let va = crate::surface_material::trapezoid(tr, a);
    let vb = crate::surface_material::trapezoid(tr, b);
    let min_v = va.min(vb);
    let max_v = if a <= tr[2] && b >= tr[1] { 1.0 } else { va.max(vb) };
    (min_v, max_v)
}

impl LocalRelief {
    /// Compiles `table` of body `body` (GEN-232) for a world of `seed` on a body of radius `radius_m`, the stamp ids supplied by `packs`.
    pub fn compile(table: &ReliefTable, body: &str, seed: u64, radius_m: f64, packs: &[Arc<StampPack>]) -> Result<LocalRelief, String> {
        let plan = ReliefPlan::compile(table, body, seed, radius_m, packs)?;
        let key = Self::key_for_version(LOCAL_RELIEF_VERSION, table, body, &plan);
        Ok(LocalRelief { plan, packs: packs.to_vec(), key })
    }

    /// Computes the relief key for an explicit stage `version` (GEN-230, GEN-239, TEST-240).
    pub fn key_for_version(version: u32, table: &ReliefTable, body: &str, plan: &ReliefPlan) -> u64 {
        let mut values = vec![u64::from(version), hash8(&table.canonical_bytes(body)), hash8(&plan.bytes())];
        if plan.has_breakup() {
            values.push(u64::from(crate::surface_material::BREAKUP_VERSION));
        }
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

    /// Whether any term of any recipe has `band_weight > 0` at vertex spacing `spacing_m` (GEN-236).
    /// When false, coarse tiles skip driver reads, lattice reads, lake searches and relief evaluation.
    pub fn has_active_terms(&self, spacing_m: f64) -> bool {
        self.plan.recipes().iter().any(|r| match &r.method {
            CompiledMethod::Noise(nr) => noise::noise_has_active_terms(nr, spacing_m),
            CompiledMethod::Stamps { cell_m, .. } => band_weight(STAMP_WAVELENGTH_FACTOR * *cell_m, spacing_m) > 0.0,
        })
    }

    /// Whether every term of every recipe has `band_weight == 1` at vertex spacing `spacing_m` (GEN-236).
    pub fn is_full_band(&self, spacing_m: f64) -> bool {
        self.plan.recipes().iter().all(|r| match &r.method {
            CompiledMethod::Noise(nr) => noise::noise_is_full_band(nr, spacing_m),
            CompiledMethod::Stamps { cell_m, .. } => band_weight(STAMP_WAVELENGTH_FACTOR * *cell_m, spacing_m) >= 1.0,
        })
    }

    /// Proven upper bound on `|height(dir) - tile_height(dir, spacing_m)|` over a tile with stamp face-weight floor `sw2_min` (GEN-237).
    /// Returns `0.0` at fine levels where every term has weight 1.
    pub fn deviation_bound_m(&self, spacing_m: f64, sw2_min: f64) -> f64 {
        if self.is_full_band(spacing_m) {
            return 0.0;
        }
        let mut dev = 0.0f64;
        for (i, r) in self.plan.recipes().iter().enumerate() {
            let d = match &r.method {
                CompiledMethod::Noise(nr) => noise::noise_deviation_bound_m(nr, spacing_m),
                CompiledMethod::Stamps { cell_m, .. } => {
                    let w = band_weight(STAMP_WAVELENGTH_FACTOR * *cell_m, spacing_m);
                    if w >= 1.0 {
                        0.0
                    } else {
                        let (neg, pos) = self.bounds_at(i, sw2_min);
                        (1.0 - w) * neg.max(pos) * (1.0 + 1e-12)
                    }
                }
            };
            dev = dev.max(d);
        }
        dev
    }

    /// The product of recipe `i`'s node-driver trapezoids at a node with drivers `nd` (all drivers, point drivers ignored), per recipe (GEN-231).
    pub fn node_products(&self, nd: &[f64; DRIVERS]) -> [f64; MAX_RECIPES] {
        self.node_products_with(nd, 0.5)
    }

    /// [`Self::node_products`] with `GEN-222` break-up `breakup` in `[0, 1]` at the node direction (`GEN-239`).
    pub fn node_products_with(&self, nd: &[f64; DRIVERS], breakup: f64) -> [f64; MAX_RECIPES] {
        let mut out = [0.0; MAX_RECIPES];
        for (o, r) in out.iter_mut().zip(self.plan.recipes()) {
            let mut p = 1.0;
            for ((t, k), x) in r.when[FIRST_NODE_DRIVER..].iter().zip(&r.when_breakup[FIRST_NODE_DRIVER..]).zip(&nd[FIRST_NODE_DRIVER..]) {
                if t.is_some() {
                    p *= trap(*t, perturb(*x, *k, breakup));
                }
            }
            *o = p;
        }
        out
    }

    /// The weights `w_i` (GEN-232): each recipe's lattice read times its point-driver trapezoids; where the non-fallback sum `S` exceeds 1 each is
    /// divided by it; the fallback's is `max(0, 1 - S)` times its own.
    pub fn weights(&self, lattice: &[f64; MAX_RECIPES], slope_deg: f64, curvature: f64) -> [f64; MAX_RECIPES] {
        self.weights_with_breakup(lattice, slope_deg, curvature, 0.5)
    }

    /// [`Self::weights`] with `GEN-222` break-up `breakup` in `[0, 1]` at the point direction (`GEN-239`).
    pub fn weights_with_breakup(&self, lattice: &[f64; MAX_RECIPES], slope_deg: f64, curvature: f64, breakup: f64) -> [f64; MAX_RECIPES] {
        let mut w = [0.0; MAX_RECIPES];
        let fb = self.plan.fallback();
        let mut s = 0.0;
        for (i, r) in self.plan.recipes().iter().enumerate() {
            let s_in = perturb(slope_deg, r.when_breakup[0], breakup);
            let c_in = perturb(curvature, r.when_breakup[1], breakup);
            w[i] = lattice[i] * trap(r.when[0], s_in) * trap(r.when[1], c_in);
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
        self.response_with_breakup(i, slope_deg, height_over_sea_m, 0.5)
    }

    /// [`Self::response`] with `GEN-222` break-up `breakup` in `[0, 1]` at the point direction (`GEN-239`).
    pub fn response_with_breakup(&self, i: usize, slope_deg: f64, height_over_sea_m: f64, breakup: f64) -> f64 {
        let r = &self.plan.recipes()[i];
        let s = match r.response_slope_deg {
            Some(t) => {
                r.slope_floor
                    + (1.0 - r.slope_floor) * crate::surface_material::trapezoid(t, perturb(slope_deg, r.response_slope_breakup, breakup))
            }
            None => 1.0,
        };
        s * trap(r.response_height_over_sea_m, perturb(height_over_sea_m, r.response_height_breakup, breakup))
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
        self.range_for_cap(mask, sw2_min, height_over_sea_range, None, None)
    }

    /// Monotone per-cap relief range `(neg, pos)` (both `>= 0`, enclosing `0` so shore/fallback attenuation and band limiting stay sound, GEN-203, LOD-012):
    /// prunes recipes whose `height_over_sea_m` response or `slope_deg` weight (`when[0]`) is identically 0 over the cap, scales by monotone upper
    /// `response_slope_deg`, and uses per-cap Taylor noise bounds on small caps (`cap = Some((centre, angular_radius, radius_m))`).
    pub fn range_for_cap(
        &self,
        mask: u8,
        sw2_min: f64,
        height_over_sea_range: Option<(f64, f64)>,
        slope_max_deg: Option<f64>,
        cap: Option<([f64; 3], f64, f64)>,
    ) -> (f64, f64) {
        let drv = slope_max_deg.map(|smax| CapDrivers { slope_deg: (0.0, smax), ..CapDrivers::unbounded() });
        self.range_for_cap_with_fall(mask, sw2_min, height_over_sea_range, drv.as_ref(), cap, None)
    }

    /// [`Self::range_for_cap`] with signed driver intervals and an optional hex-vertex fall-line callback so interior caps (`sw2_min >= 1.0`) also
    /// tighten stamp recipes using [`stamps::stamp_cap_bounds`] and bound the fallback share on steep slopes (GEN-203, LOD-012).
    pub fn range_for_cap_with_fall(
        &self,
        mask: u8,
        sw2_min: f64,
        height_over_sea_range: Option<(f64, f64)>,
        drivers: Option<&CapDrivers>,
        cap: Option<([f64; 3], f64, f64)>,
        fall: Option<&dyn Fn(u8, f64, i64, i64) -> [f64; 2]>,
    ) -> (f64, f64) {
        let recipes = self.plan.recipes();
        let fb = self.plan.fallback();
        let fb_unconditional = recipes[fb].when.iter().all(|t| t.is_none());
        let mut w_max = [0.0f64; MAX_RECIPES];
        let mut w_min = [0.0f64; MAX_RECIPES];
        let mut active = [false; MAX_RECIPES];
        let mut resp_active = [false; MAX_RECIPES];
        let mut s_nonfb_max = 0.0f64;
        let mut s_nonfb_min = 0.0f64;
        for (i, r) in recipes.iter().enumerate() {
            if (mask & (1u8 << i)) == 0 {
                continue;
            }
            let (s_lo, s_hi) = match (drivers, r.when[0]) {
                (Some(d), Some(tr)) => trap_interval(tr, d.slope_deg.0, d.slope_deg.1, r.when_breakup[0]),
                _ => (1.0, 1.0),
            };
            let (c_lo, c_hi) = match (drivers, r.when[1]) {
                (Some(d), Some(tr)) => trap_interval(tr, d.curvature.0, d.curvature.1, r.when_breakup[1]),
                _ => (1.0, 1.0),
            };
            if s_hi <= 0.0 || c_hi <= 0.0 {
                continue;
            }
            active[i] = true;
            resp_active[i] = match (height_over_sea_range, r.response_height_over_sea_m) {
                (Some((hlo, hhi)), Some(tr)) => {
                    // Strict inequalities: step trapezoids (tr[0] == tr[1] or tr[2] == tr[3]) evaluate to 1.0 at the boundary.
                    // Widen by +-0.5 * response_height_breakup since b(d) - 0.5 lies in [-0.5, +0.5] (GEN-239).
                    let pad = 0.5 * r.response_height_breakup;
                    !(hhi + pad < tr[0] || hlo - pad > tr[3])
                }
                _ => true,
            };
            if i != fb {
                let wm = s_hi * c_hi;
                let wlo = drivers.map_or(0.0, |d| d.lattice_min[i]) * s_lo * c_lo;
                w_max[i] = wm;
                w_min[i] = wlo;
                s_nonfb_max += wm;
                s_nonfb_min += wlo;
            }
        }
        // Monotone blend_power share upper bounds when fallback is unconditional.
        let mut s_max = [1.0f64; MAX_RECIPES];
        if fb_unconditional {
            let p = self.plan.blend_power();
            let pow_p = |mut x: f64| -> f64 {
                let base = x;
                for _ in 1..p {
                    x *= base;
                }
                x
            };
            let s_nonfb_max_safe = s_nonfb_max * (1.0 + 1e-12) + 1e-12;
            if active[fb] && s_nonfb_max_safe < 1.0 {
                let fb_p = pow_p(1.0 - s_nonfb_max_safe);
                for i in 0..recipes.len() {
                    if i != fb && active[i] {
                        let wi_p = pow_p(w_max[i]);
                        s_max[i] = (wi_p / (wi_p + fb_p)).min(1.0);
                    }
                }
            }
            if active[fb] {
                let s_nonfb_min_safe = (s_nonfb_min - 1e-12).max(0.0);
                if s_nonfb_min_safe >= 1.0 {
                    s_max[fb] = 0.0;
                    resp_active[fb] = false;
                } else {
                    let nonfb_min_p: f64 = (0..recipes.len()).filter(|&i| i != fb && active[i]).map(|i| pow_p(w_min[i])).sum();
                    if nonfb_min_p > 0.0 {
                        let fb_max_p = pow_p(1.0 - s_nonfb_min_safe);
                        s_max[fb] = (fb_max_p / (fb_max_p + nonfb_min_p)).min(1.0);
                    }
                }
            }
        }
        // Compute exact face-coordinate projection rectangle once when any active stamp recipe needs it.
        let stamp_rect = if sw2_min >= 1.0 && fall.is_some() {
            cap.and_then(|(c, ang, rad_m)| {
                if !ang.is_finite() || ang < 0.0 || ang >= 0.5 {
                    return None;
                }
                let c_vec = planet_core::Vec3::new(c[0], c[1], c[2]).normalized();
                let (face, s, t) = planet_core::cube::direction_to_face(&planet_core::cube::TangentWarp, c_vec);
                let c_x = c_vec.dot(face.u_axis());
                let c_y = c_vec.dot(face.v_axis());
                let c_z = c_vec.dot(face.normal());
                let r_xz = libm::hypot(c_x, c_z);
                let r_yz = libm::hypot(c_y, c_z);
                let sin_a = libm::sin(ang);
                if c_z <= 0.0 || sin_a >= r_xz || sin_a >= r_yz {
                    return None;
                }
                let k = rad_m * core::f64::consts::FRAC_PI_4;
                let px_c = s * k;
                let py_c = t * k;
                let hx = rad_m * libm::asin((sin_a / r_xz).min(1.0)) * (1.0 + 1e-9) + 1e-6;
                let hy = rad_m * libm::asin((sin_a / r_yz).min(1.0)) * (1.0 + 1e-9) + 1e-6;
                Some((face.0, px_c, py_c, hx, hy))
            })
        } else {
            None
        };
        let mut neg_terms = [(0.0f64, 0.0f64); MAX_RECIPES];
        let mut pos_terms = [(0.0f64, 0.0f64); MAX_RECIPES];
        let mut count = 0usize;
        for (i, r) in recipes.iter().enumerate() {
            if !active[i] || !resp_active[i] {
                continue;
            }
            let r_max = match (drivers, r.response_slope_deg) {
                (Some(d), Some(tr)) => {
                    r.slope_floor + (1.0 - r.slope_floor) * trap_interval(tr, d.slope_deg.0, d.slope_deg.1, r.response_slope_breakup).1
                }
                _ => 1.0,
            };
            let (n, p) = match (&r.method, cap, stamp_rect, fall) {
                (CompiledMethod::Noise(nr), Some((c, ang, rad_m)), _, _) => {
                    let (lo, hi) = noise::noise_cap_bounds(nr, c, ang, rad_m);
                    ((-lo).max(0.0), hi.max(0.0))
                }
                (
                    CompiledMethod::Stamps { pack, family, cell_m, texel_m, salt, .. },
                    _,
                    Some((face, px_c, py_c, hx, hy)),
                    Some(fall_fn),
                ) => {
                    let fam = &self.packs[*pack].families()[*family];
                    let eb = self.packs[*pack].family_bounds(*family);
                    let (lo, hi) = stamps::stamp_cap_bounds(
                        fam,
                        eb,
                        *cell_m,
                        *texel_m,
                        *salt,
                        r.amplitude_m,
                        face,
                        px_c,
                        py_c,
                        hx,
                        hy,
                        &|vi, vj| fall_fn(face, *cell_m, vi, vj),
                        (r.neg, r.pos),
                    );
                    ((-lo).max(0.0), hi.max(0.0))
                }
                _ => self.bounds_at(i, sw2_min),
            };
            neg_terms[count] = (r_max * n, s_max[i]);
            pos_terms[count] = (r_max * p, s_max[i]);
            count += 1;
        }
        // Exact fractional-knapsack simplex bound over `{ 0 <= s_i <= s_max[i], sum s_i <= 1 }`.
        let knapsack_max = |terms: &mut [(f64, f64)]| -> f64 {
            terms.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut rem = 1.0f64;
            let mut acc = 0.0f64;
            for &(c, sm) in terms.iter() {
                if rem <= 0.0 {
                    break;
                }
                let take = sm.min(rem);
                acc += take * c;
                rem -= take;
            }
            acc
        };
        (knapsack_max(&mut neg_terms[..count]), knapsack_max(&mut pos_terms[..count]))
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
        let w = self.weights_with_breakup(&pt.lattice, pt.slope_deg, pt.curvature, pt.breakup);
        let shares = self.shares(&w);
        let sw2: f64 = pt.faces[..pt.nfaces].iter().map(|f| f.2 * f.2).sum();
        let (mut r, mut a_neg, mut a_pos) = (0.0, 0.0, 0.0);
        for (i, &s) in shares.iter().enumerate().take(self.plan.recipes().len()) {
            if s <= 0.0 {
                continue;
            }
            let k = s * self.response_with_breakup(i, pt.slope_deg, pt.height_over_sea_m, pt.breakup);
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

    /// SPIKE-169 (throwaway): the recipes' material weights `b_i` of the prototype: `stamps` for a stamp recipe, `noise` for a noise recipe (the
    /// production form would carry `b_i` in the recipe text, GEN-232).
    pub fn spike_carried(&self, stamps: f64, noise: f64) -> [f64; MAX_RECIPES] {
        let mut b = [0.0; MAX_RECIPES];
        for (i, r) in self.plan.recipes().iter().enumerate() {
            b[i] = match r.method {
                CompiledMethod::Stamps { .. } => stamps,
                CompiledMethod::Noise(_) => noise,
            };
        }
        b
    }

    /// SPIKE-169 (throwaway, `spike/material-relief-term`): the recipe-carried material term at a point,
    /// `u = sum_i s_i r_i b_i (c + mean_3x3(v_i / A_i))`: `b_i` the recipe's material weight (`carried[i]`, 0 for one that carries none), `c` a
    /// constant presence part, the mean a 3 x 3 box of the recipe's unit value (stamps: `sum w_f e_f / sqrt(sum w_f^2)`, unit RMS) at face-plane
    /// offsets of `step_m` (a fixed physical scale); a noise recipe's unit value `v / A` boxed on the tangent plane. Reads neither the drawn slope nor the surface material (ADR 0144 point 2).
    pub fn spike_material_term(
        &self,
        pt: &PointIn,
        fall: &dyn Fn(u8, f64, i64, i64) -> [f64; 2],
        step_m: f64,
        carried: &[f64; MAX_RECIPES],
        c: f64,
    ) -> f64 {
        let w = self.weights_with_breakup(&pt.lattice, pt.slope_deg, pt.curvature, pt.breakup);
        let shares = self.shares(&w);
        let mut u = 0.0;
        for (i, &s) in shares.iter().enumerate().take(self.plan.recipes().len()) {
            if s <= 0.0 || carried[i] == 0.0 {
                continue;
            }
            let k = s * self.response_with_breakup(i, pt.slope_deg, pt.height_over_sea_m, pt.breakup);
            if k <= 0.0 {
                continue;
            }
            let rec = &self.plan.recipes()[i];
            let mean = match &rec.method {
                CompiledMethod::Noise(nr) => {
                    // The same 3 x 3 box on the tangent plane at `p` (the up direction and the fall gradient kept; the offsets are metres).
                    let d = pt.d;
                    let a = if d[2].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
                    let c1 = [a[1] * d[2] - a[2] * d[1], a[2] * d[0] - a[0] * d[2], a[0] * d[1] - a[1] * d[0]];
                    let n1 = libm::sqrt(c1[0] * c1[0] + c1[1] * c1[1] + c1[2] * c1[2]);
                    let t1 = [c1[0] / n1, c1[1] / n1, c1[2] / n1];
                    let t2 = [d[1] * t1[2] - d[2] * t1[1], d[2] * t1[0] - d[0] * t1[2], d[0] * t1[1] - d[1] * t1[0]];
                    let mut sum = 0.0;
                    for oy in -1i32..=1 {
                        for ox in -1i32..=1 {
                            let (x, y) = (f64::from(ox) * step_m, f64::from(oy) * step_m);
                            let q = [pt.p[0] + x * t1[0] + y * t2[0], pt.p[1] + x * t1[1] + y * t2[1], pt.p[2] + x * t1[2] + y * t2[2]];
                            sum += noise::noise_value(nr, q, d, pt.grad);
                        }
                    }
                    sum / 9.0 / rec.amplitude_m
                }
                CompiledMethod::Stamps { pack, family, cell_m, texel_m, salt, .. } => {
                    let fam = &self.packs[*pack].families()[*family];
                    let mut sum = 0.0;
                    for oy in -1i32..=1 {
                        for ox in -1i32..=1 {
                            let (mut acc, mut w2) = (0.0, 0.0);
                            for &(face, plane, wf) in &pt.faces[..pt.nfaces] {
                                if wf > 0.0 {
                                    let q = [plane[0] + f64::from(ox) * step_m, plane[1] + f64::from(oy) * step_m];
                                    let x = stamps::stamp_value(fam, *cell_m, *texel_m, *salt, face, q, &|a, b| fall(face, *cell_m, a, b));
                                    acc += wf * x;
                                    w2 += wf * wf;
                                }
                            }
                            sum += acc / libm::sqrt(w2);
                        }
                    }
                    sum / 9.0
                }
            };
            u += k * carried[i] * (c + mean);
        }
        u
    }

    /// Band-limited `v_i` at response 1 for spacing `spacing_m`, returning `(own, parent)` in one pass (GEN-236).
    /// When `want_parent` is false, the second element is `0.0`.
    pub fn value_band(
        &self,
        i: usize,
        pt: &PointIn,
        fall: &dyn Fn(u8, f64, i64, i64) -> [f64; 2],
        spacing_m: f64,
        want_parent: bool,
    ) -> (f64, f64) {
        let r = &self.plan.recipes()[i];
        match &r.method {
            CompiledMethod::Noise(nr) => noise::noise_value_band(nr, pt.p, pt.d, pt.grad, spacing_m, want_parent),
            CompiledMethod::Stamps { pack, family, cell_m, texel_m, salt, .. } => {
                let lambda = STAMP_WAVELENGTH_FACTOR * *cell_m;
                let wc = band_weight(lambda, spacing_m);
                if wc <= 0.0 {
                    return (0.0, 0.0);
                }
                let wp = if want_parent { band_weight(lambda, 2.0 * spacing_m) } else { 0.0 };
                let fam = &self.packs[*pack].families()[*family];
                let (mut acc, mut w2) = (0.0, 0.0);
                for &(face, plane, wf) in &pt.faces[..pt.nfaces] {
                    if wf > 0.0 {
                        let x = stamps::stamp_value(fam, *cell_m, *texel_m, *salt, face, plane, &|a, b| fall(face, *cell_m, a, b));
                        acc += wf * x;
                        w2 += wf * wf;
                    }
                }
                let v = r.amplitude_m * acc / libm::sqrt(w2);
                let vc = if wc >= 1.0 { v } else { wc * v };
                let vp = if !want_parent || wp <= 0.0 {
                    0.0
                } else if wp >= 1.0 {
                    v
                } else {
                    wp * v
                };
                (vc, vp)
            }
        }
    }

    /// Band-limited blended relief at `spacing_m` with single-pass parent band `2 * spacing_m` (GEN-236):
    /// `a_neg` and `a_pos` stay unfiltered so `band` matches between child and parent.
    pub fn relief_band(
        &self,
        pt: &PointIn,
        fall: &dyn Fn(u8, f64, i64, i64) -> [f64; 2],
        spacing_m: f64,
        want_parent: bool,
    ) -> (ReliefAt, f64) {
        let w = self.weights_with_breakup(&pt.lattice, pt.slope_deg, pt.curvature, pt.breakup);
        let shares = self.shares(&w);
        let sw2: f64 = pt.faces[..pt.nfaces].iter().map(|f| f.2 * f.2).sum();
        let (mut r_c, mut r_p, mut a_neg, mut a_pos) = (0.0, 0.0, 0.0, 0.0);
        for (i, &s) in shares.iter().enumerate().take(self.plan.recipes().len()) {
            if s <= 0.0 {
                continue;
            }
            let k = s * self.response_with_breakup(i, pt.slope_deg, pt.height_over_sea_m, pt.breakup);
            if k <= 0.0 {
                continue;
            }
            let (neg, pos) = self.bounds_at(i, sw2);
            let (vc, vp) = self.value_band(i, pt, fall, spacing_m, want_parent);
            r_c += k * vc;
            if want_parent {
                r_p += k * vp;
            }
            a_neg += k * neg;
            a_pos += k * pos;
        }
        (ReliefAt { r: r_c, a_neg, a_pos, shares }, r_p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_world_def::BodyId;

    // spec: GEN-203, LOD-012
    #[test]
    fn height_pruned_nonfallback_still_bounds_other_recipe_share_and_nests() {
        let radius_m = 6_371_000.0;
        let no_fall = |_f: u8, _c: f64, _i: i64, _j: i64| [0.0, 0.0];
        for blend_power in [2u32, 3u32, 4u32] {
            let toml = format!(
                r#"
schema_version = 5

[world]
seed = 14

[body.0]
radius_m = 6371000

[relief.0]
blend_power = {blend_power}

[[relief.0.recipe]]
name = "fb"
method = "noise"
fallback = true
amplitude_m = 0.000001
basis = "perlin"
wavelength_m = 48
min_wavelength_m = 12
lacunarity = 2.0
gain = 0.5
damping = 0.0
warp_m = 0.0
warp_wavelength_m = 100
gully_m = 0.0
gully_wavelength_m = 56
gully_octaves = 1
gully_slope_deg = [6, 25]

[[relief.0.recipe]]
name = "high_only"
method = "noise"
when = {{ slope_deg = [10, 20, 40, 50] }}
response_height_over_sea_m = [1000, 1000, 5000, 5000]
amplitude_m = 0.000001
basis = "perlin"
wavelength_m = 48
min_wavelength_m = 12
lacunarity = 2.0
gain = 0.5
damping = 0.0
warp_m = 0.0
warp_wavelength_m = 100
gully_m = 0.0
gully_wavelength_m = 56
gully_octaves = 1
gully_slope_deg = [6, 25]

[[relief.0.recipe]]
name = "active_mid"
method = "noise"
when = {{ slope_deg = [10, 22.5, 40, 50] }}
amplitude_m = 10.0
basis = "perlin"
wavelength_m = 48
min_wavelength_m = 12
lacunarity = 2.0
gain = 0.5
damping = 0.0
warp_m = 0.0
warp_wavelength_m = 100
gully_m = 0.0
gully_wavelength_m = 56
gully_octaves = 1
gully_slope_deg = [6, 25]
"#
            );
            let def = planet_world_def::toml_io::parse_definition(&toml).expect("test relief parses");
            let table = def.relief(BodyId(0)).expect("relief table");
            let lr = LocalRelief::compile(table, "0", 14, radius_m, &[]).expect("compile");

            let drivers = CapDrivers { slope_deg: (15.0, 15.0), curvature: (0.0, 0.0), lattice_min: [1.0; MAX_RECIPES] };
            let child = lr.range_for_cap_with_fall(0b111, 1.0, Some((0.0, 100.0)), Some(&drivers), None, None);
            let parent = lr.range_for_cap_with_fall(0b111, 1.0, Some((500.0, 1500.0)), Some(&drivers), None, None);
            let without_pruned = lr.range_for_cap_with_fall(0b101, 1.0, Some((0.0, 100.0)), Some(&drivers), None, None);

            // Height-pruned non-fallback recipe 1 still reduces fallback share and must raise recipe 2's bound.
            assert!(
                child.0 > without_pruned.0 && child.1 > without_pruned.1,
                "blend_power={blend_power}: child {child:?} must exceed without_pruned {without_pruned:?}"
            );
            // Parent height range encloses child height range (LOD-012 nesting).
            assert!(
                parent.0 >= child.0 && parent.1 >= child.1,
                "blend_power={blend_power}: parent {parent:?} must enclose child {child:?}"
            );

            // Verify point enclosure against true runtime evaluation.
            for k in 0..16 {
                let ang = 0.1 + 0.03 * f64::from(k);
                let d = [libm::cos(ang), libm::sin(ang) * 0.6, libm::sin(ang) * 0.8];
                let pt = PointIn {
                    p: [d[0] * radius_m, d[1] * radius_m, d[2] * radius_m],
                    d,
                    grad: [0.0, 0.0, 0.0],
                    slope_deg: 15.0,
                    curvature: 0.0,
                    height_over_sea_m: 50.0,
                    breakup: 0.5,
                    lattice: [1.0; MAX_RECIPES],
                    faces: [(0, [0.0, 0.0], 1.0), (0, [0.0, 0.0], 0.0), (0, [0.0, 0.0], 0.0)],
                    nfaces: 1,
                };
                let at = lr.relief(&pt, &no_fall);
                assert!(
                    at.r >= -child.0 && at.r <= child.1,
                    "blend_power={blend_power} k={k}: relief {} outside [{}, {}] (shares={:?})",
                    at.r,
                    -child.0,
                    child.1,
                    at.shares
                );
            }
        }
    }
}
