//! The compiled relief plan (GEN-232): a flat versioned buffer of `u32` words that the CPU evaluates and the oracle twin reads (GEN-235), and the
//! recipes decoded from it. The plan's bytes are a pure function of the recipe table, the world seed, the body radius and the stamp packs' manifests;
//! the CPU reads its terms from the decoded plan, never from the table's text.
//!
//! Layout (little-endian `u32` words): a header of [`HEADER_WORDS`] (magic, [`PLAN_VERSION`], recipe count, blend power, fallback index, pack count,
//! two reserved words), then [`MAX_RECIPES`] slots of [`SLOT_WORDS`] (unused slots and the gap before [`BREAKUP_SLOT_OFFSET`] are 0; words
//! `486..512` hold the 13 optional `f64` break-up gains of `GEN-239`, all 0 when absent), then 8 words of SHA-256 per pack slot.
//! An `f64` takes two words (low, high). The recipe slot holds, in order: method, basis, fallback flag, the 11 driver trapezoids (a presence word and four
//! `f64` each, the drivers in `planet_world_def::relief::driver_names` order), the two response trapezoids (the same form), the slope floor, the
//! amplitude, the slope limit, the proven slope bound `S_i`, the bounds `neg` and `pos` at response 1 (stamps: inside a face), then the method's terms.

use super::noise::{self, NoiseRecipe, Term};
use super::stamps::StampPack;
use planet_world_def::relief::{self, Basis, Method, ReliefTable};
use std::sync::Arc;

/// The plan buffer's version (GEN-232): a change of the header or existing field layout steps it.
/// `GEN-239` extends the previously zero tail words `486..512` backward-compatibly (all 0 when absent/0, leaving `k = 0` plan bytes unchanged).
pub const PLAN_VERSION: u32 = 1;
/// The plan's magic word ("RLF1").
pub const PLAN_MAGIC: u32 = 0x3146_4c52;
/// The words of the plan's header.
pub const HEADER_WORDS: usize = 8;
/// The words of one recipe slot.
pub const SLOT_WORDS: usize = 512;
/// Word offset within each recipe slot where the 13 `f64` break-up gains live (`when_breakup[0..11]`,
/// `response_slope_breakup`, `response_height_breakup`; exact tail `486..512`, `GEN-239`).
pub const BREAKUP_SLOT_OFFSET: usize = 486;
/// The recipe slots of a plan (WDEF-023's limit).
pub const MAX_RECIPES: usize = relief::MAX_RECIPES;
/// The drivers a weight may read: the point drivers, then the node drivers (WDEF-023's canonical order).
pub const DRIVERS: usize = relief::POINT_DRIVERS.len() + relief::NODE_DRIVERS.len();
/// The most octaves of a noise recipe (the term loop's limit).
pub const MAX_OCTAVES: usize = 24;
/// The most gully octaves (WDEF-023: 1 to 4).
pub const MAX_GULLY: usize = 4;

/// `G_N`: the proven bound of the gradient noise's gradient per lattice unit before [`noise::PERLIN_SCALE`] (interval branch and bound, `results/e1-step0c.md` 3.1).
pub const GRADIENT_NOISE_GRADIENT_RAW: f64 = 3.80;
/// `H`: the Hessian bound of the gradient noise per lattice unit squared before the scale (maximal row sum, `results/e1-step0c.md` 3.2).
pub const GRADIENT_NOISE_HESSIAN_RAW: f64 = 30.5941 + 2.0 * 35.625;
/// The largest `|B''|` of the billow and ridged bases (`0.02 / 0.01^1.5`, at `n = 0`).
pub const BASIS_SECOND_DERIVATIVE: f64 = 20.0;
/// `max_x 2 x / (1 + x^2)^2 = 9 / (8 sqrt 3)`: the damping's derivative factor.
pub const DAMPING_DERIVATIVE: f64 = 0.649_519_052_838_329;
/// The largest `|profile'|` of the gully profile: `1 / (2 sqrt(1.03) sqrt(0.03))`.
pub const GULLY_PROFILE_SLOPE: f64 = 2.844_400_272_336_3;
/// The gully wave's gradient per lattice unit: `2 sqrt 3 x 1.875 + 2 pi x 1.3`.
pub const GULLY_WAVE_SLOPE: f64 = 14.663_365_744_451_7;
/// The stamps' hex-weight factor `12 sqrt 3` (per `1 / hh`, at the triangle's centroid) with a stated margin of 1 %.
pub const HEX_WEIGHT_SLOPE: f64 = 20.784_609_690_826_5 * 1.01;
/// The face plane's stretch per ground metre (1.5 at a face corner, 1 at its centre) with a stated margin of 1 %.
pub const FACE_PLANE_STRETCH: f64 = 1.5 * 1.01;

/// A recipe's method, decoded from the plan.
#[derive(Clone, Debug, PartialEq)]
pub enum CompiledMethod {
    Noise(NoiseRecipe),
    /// A stamp recipe: the pack slot and family that supply its stamp id, the tiling's cell and texel in metres, the salt, and the family's manifest range.
    Stamps {
        pack: usize,
        family: usize,
        cell_m: f64,
        texel_m: f64,
        salt: u32,
        min: f32,
        max: f32,
    },
}

/// One recipe decoded from the plan.
#[derive(Clone, Debug, PartialEq)]
pub struct CompiledRecipe {
    pub fallback: bool,
    /// The weight's trapezoid per driver (point drivers first), `None` where the recipe does not read the driver.
    pub when: [Option<[f64; 4]>; DRIVERS],
    /// Optional break-up gains `k >= 0` (`GEN-239`) for `when` drivers (canonical order; `0.0` = absent).
    pub when_breakup: [f64; DRIVERS],
    pub response_slope_deg: Option<[f64; 4]>,
    pub response_height_over_sea_m: Option<[f64; 4]>,
    /// Optional break-up gains `k >= 0` (`GEN-239`) for `response_slope_deg` and `response_height_over_sea_m`.
    pub response_slope_breakup: f64,
    pub response_height_breakup: f64,
    pub slope_floor: f64,
    pub amplitude_m: f64,
    pub slope_max_deg: f64,
    /// The proven slope bound `S_i` of `v_i` at response 1 (GEN-232).
    pub slope_bound: f64,
    /// The proven bounds `[-neg, pos]` of `v_i` at response 1 (GEN-203; stamps: inside a face, the factor `sqrt 3`).
    pub neg: f64,
    pub pos: f64,
    pub method: CompiledMethod,
}

/// The compiled plan: its words and the recipes decoded from them.
#[derive(Clone, Debug, PartialEq)]
pub struct ReliefPlan {
    words: Vec<u32>,
    recipes: Vec<CompiledRecipe>,
    blend_power: u32,
    fallback: usize,
    pack_hashes: Vec<[u8; 32]>,
    has_point_breakup: bool,
    has_node_breakup: bool,
}

struct Writer {
    words: Vec<u32>,
}

impl Writer {
    fn u32(&mut self, v: u32) {
        self.words.push(v);
    }
    fn f64(&mut self, v: f64) {
        let b = v.to_bits();
        self.words.push(b as u32);
        self.words.push((b >> 32) as u32);
    }
    fn trap(&mut self, t: Option<[f64; 4]>) {
        self.u32(u32::from(t.is_some()));
        for v in t.unwrap_or([0.0; 4]) {
            self.f64(v);
        }
    }
    fn term(&mut self, t: &Term) {
        self.f64(t.cell_m);
        self.f64(t.a);
        self.u32(t.rot);
        self.u32(t.salt);
    }
}

struct Reader<'a> {
    words: &'a [u32],
    at: usize,
}

impl Reader<'_> {
    fn u32(&mut self) -> u32 {
        let v = self.words[self.at];
        self.at += 1;
        v
    }
    fn f64(&mut self) -> f64 {
        let lo = u64::from(self.u32());
        let hi = u64::from(self.u32());
        f64::from_bits(lo | (hi << 32))
    }
    fn trap(&mut self) -> Option<[f64; 4]> {
        let on = self.u32() != 0;
        let t = [self.f64(), self.f64(), self.f64(), self.f64()];
        on.then_some(t)
    }
    fn term(&mut self) -> Term {
        Term { cell_m: self.f64(), a: self.f64(), rot: self.u32(), salt: self.u32() }
    }
}

fn basis_word(b: Basis) -> u32 {
    match b {
        Basis::Perlin => 0,
        Basis::Billow => 1,
        Basis::Ridged => 2,
    }
}

fn basis_of(w: u32) -> Basis {
    match w {
        1 => Basis::Billow,
        2 => Basis::Ridged,
        _ => Basis::Perlin,
    }
}

/// The proven slope bound `S_i` of a noise recipe at response 1 (GEN-232; `results/e1-step0c.md` section 3 with the numerics review's `B''` term),
/// over every octave of the compiled recipe: `|J| (fBm + damping derivative + gullies)`.
pub fn noise_slope_bound(r: &NoiseRecipe, radius_m: f64) -> f64 {
    let g = GRADIENT_NOISE_GRADIENT_RAW * noise::PERLIN_SCALE;
    let h = GRADIENT_NOISE_HESSIAN_RAW * noise::PERLIN_SCALE;
    let n = noise::PERLIN_VALUE_BOUND;
    let (basis_d, bdd) = match r.basis {
        Basis::Perlin => (1.0, 0.0),
        Basis::Billow | Basis::Ridged => (2.0, BASIS_SECOND_DERIVATIVE),
    };
    let (lo, hi) = noise::basis_bounds(r.basis);
    let nb = (-lo).max(hi);
    let s3 = libm::sqrt(3.0);
    // the three warp terms share one wavelength (`noise_terms`)
    let j = match r.warp.first() {
        Some(w) if r.warp_m > 0.0 => 1.0 + r.warp_m * (s3 * g / w.cell_m + 2.0 * s3 * n / radius_m),
        _ => 1.0,
    };
    let (mut plain, mut damp_term, mut d_slope, mut damp_grad) = (0.0, 0.0, 0.0, 0.0);
    for (o, t) in r.octaves.iter().enumerate() {
        if o > 0 {
            damp_grad = DAMPING_DERIVATIVE * libm::sqrt(r.damping) * d_slope;
        }
        let g_v = basis_d * g / t.cell_m;
        plain += t.a * g_v;
        damp_term += t.a * nb * damp_grad;
        d_slope += r.amplitude_m * t.a * (basis_d * h / (t.cell_m * t.cell_m) + bdd * (g / t.cell_m) * (g / t.cell_m) + g_v * damp_grad);
    }
    let fbm = r.amplitude_m * 2.0 * r.inv_norm * (plain + damp_term);
    let gully: f64 = if r.gully_m > 0.0 {
        r.gully_m * r.inv_gully_norm * r.gully.iter().map(|t| t.a * GULLY_PROFILE_SLOPE * GULLY_WAVE_SLOPE / t.cell_m).sum::<f64>()
    } else {
        0.0
    };
    j * (fbm + gully)
}

/// The proven slope bound `S_i` of a stamp recipe at response 1 inside one face's tiling (GEN-232): `A L_face (sqrt 3 |(D_u, D_v)| / texel + E 12 sqrt 3 / hh)`,
/// `D_u`, `D_v` the largest adjacent differences of the family's exemplars along each axis, `E` the largest magnitude, `hh = cell sqrt 3 / 2`.
pub fn stamp_slope_bound(family: &super::stamps::Family, amplitude_m: f64, cell_m: f64, texel_m: f64) -> f64 {
    let (mut du, mut dv) = (0.0f64, 0.0f64);
    for e in &family.exemplars {
        let n = e.n;
        for y in 0..n {
            for x in 0..n {
                let v = f64::from(e.h[y * n + x]);
                if x + 1 < n {
                    du = du.max((f64::from(e.h[y * n + x + 1]) - v).abs());
                }
                if y + 1 < n {
                    dv = dv.max((f64::from(e.h[(y + 1) * n + x]) - v).abs());
                }
            }
        }
    }
    let big = f64::from(family.min).abs().max(f64::from(family.max).abs());
    let hh = cell_m * libm::sqrt(3.0) * 0.5;
    amplitude_m * FACE_PLANE_STRETCH * (libm::sqrt(3.0) * libm::sqrt(du * du + dv * dv) / texel_m + big * HEX_WEIGHT_SLOPE / hh)
}

impl ReliefPlan {
    /// Compiles `table` of body `body` (GEN-232) for a world of `seed` on a body of radius `radius_m`, with the stamp ids supplied by `packs` in order.
    /// Refuses a stamp id no pack supplies, and a recipe whose proven slope bound exceeds `tan(slope_max_deg)` (naming the recipe, `S_i` and the limit).
    pub fn compile(table: &ReliefTable, body: &str, seed: u64, radius_m: f64, packs: &[Arc<StampPack>]) -> Result<ReliefPlan, String> {
        if table.recipes.is_empty() || table.recipes.len() > MAX_RECIPES {
            return Err(format!("relief.{body}: {} recipes, the plan holds 1 to {MAX_RECIPES}", table.recipes.len()));
        }
        let fallback = table.recipes.iter().position(|r| r.fallback).ok_or_else(|| format!("relief.{body}: no fallback recipe"))?;
        let mut w = Writer { words: Vec::with_capacity(HEADER_WORDS + MAX_RECIPES * SLOT_WORDS + 8 * packs.len()) };
        for v in [PLAN_MAGIC, PLAN_VERSION, table.recipes.len() as u32, table.blend_power, fallback as u32, packs.len() as u32, 0, 0] {
            w.u32(v);
        }
        for (i, r) in table.recipes.iter().enumerate() {
            let start = w.words.len();
            let mut when: [Option<[f64; 4]>; DRIVERS] = [None; DRIVERS];
            for (name, t) in &r.when {
                let k = relief::driver_names()
                    .position(|d| d == *name)
                    .ok_or_else(|| format!("relief.{body}.{}: unknown driver `{name}`", r.name))?;
                when[k] = Some(*t);
            }
            let mut when_breakup = [0.0f64; DRIVERS];
            for (name, gain) in &r.when_breakup {
                let k = relief::driver_names()
                    .position(|d| d == *name)
                    .ok_or_else(|| format!("relief.{body}.{}: unknown driver `{name}` in when_breakup", r.name))?;
                if when[k].is_none() {
                    return Err(format!("relief.{body}.{}: when_breakup.`{name}` names a driver not present in when", r.name));
                }
                if !gain.is_finite() || *gain < 0.0 {
                    return Err(format!("relief.{body}.{}: when_breakup.`{name}` must be finite and >= 0", r.name));
                }
                when_breakup[k] = if *gain == 0.0 { 0.0 } else { *gain };
            }
            if !r.response_slope_breakup.is_finite() || r.response_slope_breakup < 0.0 {
                return Err(format!("relief.{body}.{}: response_slope_breakup must be finite and >= 0", r.name));
            }
            if r.response_slope_breakup > 0.0 && r.response_slope_deg.is_none() {
                return Err(format!("relief.{body}.{}: response_slope_breakup requires response_slope_deg", r.name));
            }
            if !r.response_height_breakup.is_finite() || r.response_height_breakup < 0.0 {
                return Err(format!("relief.{body}.{}: response_height_breakup must be finite and >= 0", r.name));
            }
            if r.response_height_breakup > 0.0 && r.response_height_over_sea_m.is_none() {
                return Err(format!("relief.{body}.{}: response_height_breakup requires response_height_over_sea_m", r.name));
            }
            let response_slope_breakup = if r.response_slope_breakup == 0.0 { 0.0 } else { r.response_slope_breakup };
            let response_height_breakup = if r.response_height_breakup == 0.0 { 0.0 } else { r.response_height_breakup };
            let recipe_has_breakup = when_breakup.iter().any(|&g| g > 0.0) || response_slope_breakup > 0.0 || response_height_breakup > 0.0;
            if recipe_has_breakup && (!radius_m.is_finite() || radius_m > crate::surface_material::MAX_BREAKUP_RADIUS_M) {
                return Err(format!(
                    "relief.{body}.{}: break-up requires finite body radius_m <= {} (GEN-222), got {radius_m}",
                    r.name,
                    crate::surface_material::MAX_BREAKUP_RADIUS_M
                ));
            }
            let (method_word, basis, slope_bound, neg, pos, body_words) = match &r.method {
                Method::Noise(t) => {
                    let nr = noise::noise_terms(seed, i, t, r.amplitude_m);
                    if nr.octaves.len() > MAX_OCTAVES || nr.gully.len() > MAX_GULLY {
                        return Err(format!("relief.{body}.{}: more than {MAX_OCTAVES} octaves or {MAX_GULLY} gully octaves", r.name));
                    }
                    let (neg, pos) = noise::noise_bounds(&nr);
                    let mut b = Writer { words: Vec::new() };
                    b.f64(nr.amplitude_m);
                    b.f64(nr.damping);
                    b.f64(nr.warp_m);
                    b.f64(nr.inv_norm);
                    b.f64(nr.gully_m);
                    b.f64(nr.gully_slope_deg[0]);
                    b.f64(nr.gully_slope_deg[1]);
                    b.f64(nr.inv_gully_norm);
                    b.u32(nr.warp.len() as u32);
                    b.u32(nr.octaves.len() as u32);
                    b.u32(nr.gully.len() as u32);
                    for t in nr.warp.iter().chain(&nr.octaves).chain(&nr.gully) {
                        b.term(t);
                    }
                    (0u32, basis_word(t.basis), noise_slope_bound(&nr, radius_m), neg, pos, b.words)
                }
                Method::Stamps(t) => {
                    let (pack, family, fam) = packs
                        .iter()
                        .enumerate()
                        .find_map(|(p, pk)| pk.family(&t.stamp).map(|(f, fam)| (p, f, fam)))
                        .ok_or_else(|| format!("relief.{body}.{}: stamp `{}`: no stamp pack supplies it", r.name, t.stamp))?;
                    let s3 = libm::sqrt(3.0);
                    let neg = (-f64::from(fam.min)).max(0.0) * s3 * r.amplitude_m;
                    let pos = f64::from(fam.max).max(0.0) * s3 * r.amplitude_m;
                    let mut b = Writer { words: Vec::new() };
                    b.u32(pack as u32);
                    b.u32(family as u32);
                    b.f64(t.cell_m);
                    b.f64(t.texel_m);
                    b.u32(noise::salt(seed, i, 300));
                    b.u32(fam.min.to_bits());
                    b.u32(fam.max.to_bits());
                    (1u32, 0, stamp_slope_bound(fam, r.amplitude_m, t.cell_m, t.texel_m), neg, pos, b.words)
                }
            };
            if r.slope_max_deg < 90.0 {
                let limit = libm::tan(r.slope_max_deg.to_radians());
                if slope_bound > limit {
                    return Err(format!(
                        "relief.{body}.{}: slope_max_deg: the proven slope bound S_i = {slope_bound:.4} ({:.2} deg) exceeds the limit tan({} deg) = {limit:.4}",
                        r.name,
                        libm::atan(slope_bound).to_degrees(),
                        r.slope_max_deg
                    ));
                }
            }
            w.u32(method_word);
            w.u32(basis);
            w.u32(u32::from(r.fallback));
            for t in when {
                w.trap(t);
            }
            w.trap(r.response_slope_deg);
            w.trap(r.response_height_over_sea_m);
            w.f64(r.slope_floor);
            w.f64(r.amplitude_m);
            w.f64(r.slope_max_deg);
            w.f64(slope_bound);
            w.f64(neg);
            w.f64(pos);
            w.words.extend(body_words);
            let used = w.words.len() - start;
            assert!(used <= BREAKUP_SLOT_OFFSET, "a recipe slot reserves {BREAKUP_SLOT_OFFSET} words before break-up tail, {used} written");
            w.words.resize(start + BREAKUP_SLOT_OFFSET, 0);
            for &g in &when_breakup {
                w.f64(g);
            }
            w.f64(response_slope_breakup);
            w.f64(response_height_breakup);
            debug_assert_eq!(w.words.len() - start, SLOT_WORDS);
        }
        w.words.resize(HEADER_WORDS + MAX_RECIPES * SLOT_WORDS, 0);
        for p in packs {
            for c in p.hash().chunks(4) {
                w.u32(u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
        }
        ReliefPlan::from_words(w.words)
    }

    /// Decodes a plan buffer (the CPU's terms come from here, not from the table).
    pub fn from_words(words: Vec<u32>) -> Result<ReliefPlan, String> {
        if words.len() < HEADER_WORDS + MAX_RECIPES * SLOT_WORDS || words[0] != PLAN_MAGIC || words[1] != PLAN_VERSION {
            return Err("not a relief plan of this version".into());
        }
        let (count, blend_power, fallback, npacks) = (words[2] as usize, words[3], words[4] as usize, words[5] as usize);
        if count == 0 || count > MAX_RECIPES || fallback >= count || !(1..=4).contains(&blend_power) {
            return Err("a relief plan with a bad header".into());
        }
        if words.len() != HEADER_WORDS + MAX_RECIPES * SLOT_WORDS + 8 * npacks {
            return Err("a relief plan of the wrong length".into());
        }
        let mut recipes = Vec::with_capacity(count);
        for i in 0..count {
            let mut r = Reader { words: &words, at: HEADER_WORDS + i * SLOT_WORDS };
            let method_word = r.u32();
            let basis = basis_of(r.u32());
            let fallback_flag = r.u32() != 0;
            let mut when: [Option<[f64; 4]>; DRIVERS] = [None; DRIVERS];
            for t in when.iter_mut() {
                *t = r.trap();
            }
            let response_slope_deg = r.trap();
            let response_height_over_sea_m = r.trap();
            let (slope_floor, amplitude_m, slope_max_deg, slope_bound, neg, pos) = (r.f64(), r.f64(), r.f64(), r.f64(), r.f64(), r.f64());
            let method = if method_word == 0 {
                let (amplitude, damping, warp_m, inv_norm, gully_m, gs0, gs1, inv_gully_norm) =
                    (r.f64(), r.f64(), r.f64(), r.f64(), r.f64(), r.f64(), r.f64(), r.f64());
                let (nw, no, ng) = (r.u32() as usize, r.u32() as usize, r.u32() as usize);
                if nw > 3 || no > MAX_OCTAVES || ng > MAX_GULLY {
                    return Err("a relief plan with too many terms".into());
                }
                let warp = (0..nw).map(|_| r.term()).collect();
                let octaves = (0..no).map(|_| r.term()).collect();
                let gully = (0..ng).map(|_| r.term()).collect();
                CompiledMethod::Noise(NoiseRecipe {
                    basis,
                    amplitude_m: amplitude,
                    damping,
                    warp_m,
                    warp,
                    octaves,
                    inv_norm,
                    gully_m,
                    gully_slope_deg: [gs0, gs1],
                    gully,
                    inv_gully_norm,
                })
            } else {
                let (pack, family) = (r.u32() as usize, r.u32() as usize);
                let (cell_m, texel_m) = (r.f64(), r.f64());
                let salt = r.u32();
                let (min, max) = (f32::from_bits(r.u32()), f32::from_bits(r.u32()));
                if pack >= npacks {
                    return Err("a relief plan naming a pack it does not hold".into());
                }
                CompiledMethod::Stamps { pack, family, cell_m, texel_m, salt, min, max }
            };
            let mut tail = Reader { words: &words, at: HEADER_WORDS + i * SLOT_WORDS + BREAKUP_SLOT_OFFSET };
            let mut when_breakup = [0.0f64; DRIVERS];
            for (k, g) in when_breakup.iter_mut().enumerate() {
                let v = tail.f64();
                if !v.is_finite() || v < 0.0 {
                    return Err("a relief plan with an invalid break-up gain".into());
                }
                if v > 0.0 && when[k].is_none() {
                    return Err("a relief plan with a break-up gain on an absent driver".into());
                }
                *g = if v == 0.0 { 0.0 } else { v };
            }
            let response_slope_breakup = {
                let v = tail.f64();
                if !v.is_finite() || v < 0.0 {
                    return Err("a relief plan with an invalid response_slope_breakup".into());
                }
                if v > 0.0 && response_slope_deg.is_none() {
                    return Err("a relief plan with response_slope_breakup without response_slope_deg".into());
                }
                if v == 0.0 {
                    0.0
                } else {
                    v
                }
            };
            let response_height_breakup = {
                let v = tail.f64();
                if !v.is_finite() || v < 0.0 {
                    return Err("a relief plan with an invalid response_height_breakup".into());
                }
                if v > 0.0 && response_height_over_sea_m.is_none() {
                    return Err("a relief plan with response_height_breakup without response_height_over_sea_m".into());
                }
                if v == 0.0 {
                    0.0
                } else {
                    v
                }
            };
            recipes.push(CompiledRecipe {
                fallback: fallback_flag,
                when,
                when_breakup,
                response_slope_deg,
                response_height_over_sea_m,
                response_slope_breakup,
                response_height_breakup,
                slope_floor,
                amplitude_m,
                slope_max_deg,
                slope_bound,
                neg,
                pos,
                method,
            });
        }
        let has_point_breakup = recipes.iter().any(|r| {
            r.when_breakup[0] > 0.0 || r.when_breakup[1] > 0.0 || r.response_slope_breakup > 0.0 || r.response_height_breakup > 0.0
        });
        let has_node_breakup = recipes.iter().any(|r| r.when_breakup[2..].iter().any(|&g| g > 0.0));
        let base = HEADER_WORDS + MAX_RECIPES * SLOT_WORDS;
        let pack_hashes = (0..npacks)
            .map(|p| {
                let mut h = [0u8; 32];
                for k in 0..8 {
                    h[4 * k..4 * k + 4].copy_from_slice(&words[base + 8 * p + k].to_le_bytes());
                }
                h
            })
            .collect();
        Ok(ReliefPlan { words, recipes, blend_power, fallback, pack_hashes, has_point_breakup, has_node_breakup })
    }

    /// The plan's words (the twin's buffer).
    pub fn words(&self) -> &[u32] {
        &self.words
    }

    /// The plan's bytes, little-endian.
    pub fn bytes(&self) -> Vec<u8> {
        self.words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    pub fn recipes(&self) -> &[CompiledRecipe] {
        &self.recipes
    }

    pub fn blend_power(&self) -> u32 {
        self.blend_power
    }

    pub fn fallback(&self) -> usize {
        self.fallback
    }

    pub fn pack_hashes(&self) -> &[[u8; 32]] {
        &self.pack_hashes
    }

    pub fn has_point_breakup(&self) -> bool {
        self.has_point_breakup
    }

    pub fn has_node_breakup(&self) -> bool {
        self.has_node_breakup
    }

    pub fn has_breakup(&self) -> bool {
        self.has_point_breakup || self.has_node_breakup
    }
}
