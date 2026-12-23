//! SPIKE-168 (S-Instancing-2 P2, `spike/cover-distribution`): the owner-signed cover-distribution model on top of the X2
//! prototype (`cover_suitability::place_cell_with`). Spike code, off by default, no schema step (CON-10), no render path.
//!
//! Model (proposal `lanes/digest/review/2026-12-22-instancing-clustering-proposal.md` section 4, F3/F4 fixes of the ADR 0145 r3
//! challenge):
//! - clump mask: a 3D sparse-convolution union of smooth bumps `(1 - rho^2)^2` sliced at `R d`; `m = 1 - prod(1 - K_j)`,
//!   `E[m] = 1 - exp(-lambda E[V]) = phi`; factor `c = 1 - g + g m / phi` multiplies `u_k`;
//! - affinity ring around higher-tier footprints with the Poisson normaliser `(1 + alpha Q)(1 - F)`, `Q`, `F` from the higher
//!   tier's suitability (F4: the read set names it);
//! - ceiling: the stencil holds `M_tier` times the spacing's candidates; keep iff `rank_i < S' / M_tier`, stored rank
//!   `rank_i / (S' / M_tier)` (F3: `N`, keep test and stored rank change together; `M_tier = 1` gives ADR 0145 point 3);
//! - salted marks: scale from centred jitter, mask and ring terms; footprints follow scale;
//! - stencil: R2 (X2) or a precomputed rank-ordered toroidal blue-noise table (weighted sample elimination, Yuksel 2015) mapped
//!   per cell by a hashed toroidal offset and one of 8 square symmetries.
//!
//! All arithmetic f64; transcendentals via `libm`; hashing integer (CON-14). Every function is pure; caches are memos.

use std::collections::{BinaryHeap, HashMap};

use planet_core::cube::face_to_direction;
use planet_core::hash::hash_u64s;
use planet_core::Face;
use planet_core::{TangentWarp, TileId, Vec3};
use planet_world_def::surface_material::SurfaceMaterialTable;

use crate::cover_suitability::placement_level_for_edge;
use crate::cover_suitability::{
    canonical_surface_normal, cell_face_bounds, cell_spherical_area_m2, progressive_stencil_uv, CellDensityLattice, CoverClass, CoverKind,
    CoverKindTable, PlacedInstance, PlacementCellResult, MAX_CELL_CANDIDATES,
};

/// Blob radius range relative to the mask scale `L` (proposal section 5: uniform in `[0.5 L, 1.5 L]`).
pub const BLOB_R_LO: f64 = 0.5;
pub const BLOB_R_HI: f64 = 1.5;
/// Cap on blob centres per 3D cell (inverse-CDF Poisson draw stops here).
pub const BLOB_COUNT_CAP: u32 = 32;
/// Footprint share clip of the affinity normaliser (`F_max`, proposal section 5).
pub const F_MAX: f64 = 0.25;
/// Rank-ordered blue-noise table size (points per unit square): `MAX_CELL_CANDIDATES`, so the table never binds before the
/// candidate cap (challenge F2, 2026-12-23).
pub const BLUE_TABLE_SIZE: usize = 65_536;
/// Largest mask coverage a kind table may set (`phi` in `(0, PHI_MAX]`).
pub const PHI_MAX: f64 = 0.9;
/// Largest count-cap tail probability a mask may have (the cap's mean-bias bound).
pub const CAP_TAIL_MAX: f64 = 1e-9;
/// Smallest effective mask coverage a kind may read (`phi` of its source, complement products included): the mask factor's
/// peak `1 - g + g / phi` stays at most 20.
pub const PHI_MIN_EFFECTIVE: f64 = 0.05;
/// Committed rank-ordered blue-noise table: `BLUE_TABLE_SIZE` points, each two little-endian u16 `q` with coordinate
/// `(q + 0.5) / 65536`. Constant data of the placement version, never built at run time.
/// v2 (65,536 points) replaces v1 (16,384 points, FNV-1a 64 `0x9d59dd15e7d5e045`); same generator, larger size.
pub static BLUE_TABLE_BYTES: &[u8] = include_bytes!("../data/blue_table_v2.bin");
/// FNV-1a 64 of [`BLUE_TABLE_BYTES`]: the stencil identity folded into the placement version.
pub const BLUE_TABLE_HASH: u64 = 0xeb54_7811_795c_ef16;

const MASK_TAG: u64 = 0x6d61_736b;
const SCALE_TAG: u64 = 0x7363_616c;
const TABLE_TAG: u64 = 0x7462_6c65;
const BLUE_TAG: u64 = 0x626c_7565;
const CELL_HASH_TAG: u64 = 0x706c_6365;
const DIST_HASH_TAG: u64 = 0x6469_7374;

fn unit(h: u64) -> f64 {
    ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

// ---------------------------------------------------------------------------------------------------------------------------
// Clump mask
// ---------------------------------------------------------------------------------------------------------------------------

/// Parameters of one clump mask: scale `L` in metres, mean coverage `phi` in `(0, 1)`, and a salt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskParams {
    pub scale_m: f64,
    pub phi: f64,
    pub salt: u64,
}

/// A 3D sparse-convolution clump mask. Cells of edge `r_hi` (the largest blob radius), so every blob that reaches a point has
/// its centre in the point's cell or one of its 26 neighbours (27 cells per evaluation). Blob hash inputs: placement seed,
/// mask salt, 3D cell.
#[derive(Clone, Debug)]
pub struct ClumpMask {
    pub params: MaskParams,
    pub seed: u64,
    pub cell_m: f64,
    pub r_lo: f64,
    pub r_hi: f64,
    /// Blob centres per unit volume.
    pub lambda: f64,
    /// Mean blob count per cell.
    pub mu: f64,
}

/// One blob: centre in planet-fixed metres and radius.
#[derive(Clone, Copy, Debug)]
pub struct Blob {
    pub c: Vec3,
    pub r: f64,
}

/// `int (1 - (1 - K)^j) dV / r^3` for the bump `K = (1 - rho^2)^2`, `j` = 1..3 (`int K^n dV = 4 pi r^3 int_0^1 (1-x^2)^(2n) x^2 dx`:
/// 32 pi / 105, 512 pi / 3465, 4096 pi / 45045 for n = 1, 2, 3).
fn bump_union_integral(j: u32) -> f64 {
    let pi = core::f64::consts::PI;
    let (k1, k2, k3) = (32.0 * pi / 105.0, 512.0 * pi / 3465.0, 4096.0 * pi / 45045.0);
    match j {
        1 => k1,
        2 => 2.0 * k1 - k2,
        3 => 3.0 * k1 - 3.0 * k2 + k3,
        _ => panic!("moment order {j}"),
    }
}

impl ClumpMask {
    pub fn new(params: MaskParams, seed: u64) -> Self {
        let l = params.scale_m;
        let (r_lo, r_hi) = (BLOB_R_LO * l, BLOB_R_HI * l);
        // E[r^3] for r uniform in [r_lo, r_hi]; bump volume 32 pi r^3 / 105.
        let e_r3 = (r_hi * r_hi * r_hi * r_hi - r_lo * r_lo * r_lo * r_lo) / (4.0 * (r_hi - r_lo));
        let e_v = 32.0 * core::f64::consts::PI * e_r3 / 105.0;
        let lambda = -libm::log(1.0 - params.phi) / e_v;
        let cell_m = r_hi;
        Self { params, seed, cell_m, r_lo, r_hi, lambda, mu: lambda * cell_m * cell_m * cell_m }
    }

    /// `E[P^j]` of the keep product `P = 1 - m`: `exp(-lambda E[r^3] I_j)` (uncapped count).
    pub fn keep_moment(&self, j: u32) -> f64 {
        if j == 0 {
            return 1.0;
        }
        let (lo, hi) = (self.r_lo, self.r_hi);
        let e_r3 = (hi * hi * hi * hi - lo * lo * lo * lo) / (4.0 * (hi - lo));
        libm::exp(-self.lambda * e_r3 * bump_union_integral(j))
    }

    /// `E[m^j]`, `j` = 0..3, from the keep moments (`m = 1 - P`).
    pub fn moment(&self, j: u32) -> f64 {
        let p = |k| self.keep_moment(k);
        match j {
            0 => 1.0,
            1 => 1.0 - p(1),
            2 => 1.0 - 2.0 * p(1) + p(2),
            3 => 1.0 - 3.0 * p(1) + 3.0 * p(2) - p(3),
            _ => panic!("moment order {j}"),
        }
    }

    /// `E[m^2] = 2 phi - 1 + exp(-lambda E[int (2K - K^2) dV])`.
    pub fn mean_sq(&self) -> f64 {
        self.moment(2)
    }

    /// Probability that the count cap truncates a cell's Poisson draw (the cap's mean-bias bound).
    pub fn cap_tail(&self) -> f64 {
        let mut p = libm::exp(-self.mu);
        let mut cdf = p;
        for n in 1..=BLOB_COUNT_CAP {
            p *= self.mu / f64::from(n);
            cdf += p;
        }
        (1.0 - cdf).max(0.0)
    }

    fn cell_blobs(&self, c: (i64, i64, i64)) -> Vec<Blob> {
        let key = [c.0 as u64, c.1 as u64, c.2 as u64];
        let salt = MASK_TAG ^ self.params.salt;
        let seed = self.seed;
        let u = unit(hash_u64s(salt, &[seed, key[0], key[1], key[2], 0]));
        // Inverse CDF of Poisson(mu), capped.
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

    /// Mask value at planet-fixed point `p` (metres, `R d`), with a memo of per-cell blobs (pure; the memo changes nothing).
    pub fn eval_with(&self, p: Vec3, memo: &mut HashMap<(i64, i64, i64), Vec<Blob>>) -> f64 {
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

// ---------------------------------------------------------------------------------------------------------------------------
// Distribution table
// ---------------------------------------------------------------------------------------------------------------------------

/// Which mask a kind reads.
#[derive(Clone, Debug, PartialEq)]
pub enum MaskSource {
    /// No mask (factor 1 whatever `g`).
    None,
    /// The kind's own mask.
    Own(MaskParams),
    /// A shared group mask (index into [`DistTable::groups`]).
    Group(usize),
    /// The complement of a group's mask times the kind's own mask: `m = (1 - m_group) m_own`, `phi = (1 - phi_group) phi_own`
    /// (independent salts, so the mean is exact).
    ComplementTimesOwn { group: usize, own: MaskParams },
}

/// Affinity of a kind to the footprints of its target classes (challenge F3.1: named per kind; every target ranks above the
/// kind's class).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affinity {
    pub alpha: f64,
    pub width_m: f64,
    /// Target classes, one bit per class ([`class_bit`]); not empty.
    pub targets: u8,
}

/// The bit of a class in [`Affinity::targets`].
pub const fn class_bit(class: CoverClass) -> u8 {
    match class {
        CoverClass::Rock => 1,
        CoverClass::Shrub => 2,
        CoverClass::GroundCover => 4,
    }
}

/// Rank of a class (0 ranks highest: rock > shrub > ground cover, ADR 0145 point 6).
pub const fn class_rank(class: CoverClass) -> u8 {
    match class {
        CoverClass::Rock => 0,
        CoverClass::Shrub => 1,
        CoverClass::GroundCover => 2,
    }
}

/// Centred scale-mark coefficients: `s = clamp(1 + kj (2h - 1) + km (m - phi) + kq (q - Q), lo, hi)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleMarks {
    pub k_jitter: f64,
    pub k_mask: f64,
    pub k_ring: f64,
    pub lo: f64,
    pub hi: f64,
}

impl ScaleMarks {
    pub const NONE: ScaleMarks = ScaleMarks { k_jitter: 0.0, k_mask: 0.0, k_ring: 0.0, lo: 1.0, hi: 1.0 };
}

/// Distribution terms of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct KindDist {
    pub kind_id: u16,
    pub g: f64,
    pub mask: MaskSource,
    pub affinity: Option<Affinity>,
    pub scale: ScaleMarks,
    /// Mean, mean square and maximum of the base footprint radius (the higher tier's normaliser and footprint reach).
    pub foot_r_mean: f64,
    pub foot_r_sq: f64,
    pub foot_r_max: f64,
}

/// Point set of the class stencil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stencil {
    /// X2's progressive R2 with cell-hashed shift, quarter turn and flip.
    R2,
    /// The precomputed rank-ordered toroidal blue-noise table.
    BlueTable,
}

/// The distribution table: per-kind terms, group masks, stencil.
#[derive(Clone, Debug, PartialEq)]
pub struct DistTable {
    pub kinds: Vec<KindDist>,
    pub groups: Vec<MaskParams>,
    pub stencil: Stencil,
    /// Border rule factor `beta` of the table stencil (0: off): a candidate is dropped if a neighbour cell's stencil point of
    /// lower rank lies within `beta r_max(i + 1)`.
    pub border_beta: f64,
}

impl DistTable {
    /// Neutral terms on the X2 stencil: ADR 0145 r3 point 3 bit for bit.
    pub fn neutral(table: &CoverKindTable) -> Self {
        Self {
            kinds: table
                .kinds
                .iter()
                .map(|k| KindDist {
                    kind_id: k.id,
                    g: 0.0,
                    mask: MaskSource::None,
                    affinity: None,
                    scale: ScaleMarks::NONE,
                    foot_r_mean: 0.0,
                    foot_r_sq: 0.0,
                    foot_r_max: 0.0,
                })
                .collect(),
            groups: Vec::new(),
            stencil: Stencil::R2,
            border_beta: 0.0,
        }
    }

    pub fn kind(&self, id: u16) -> Option<&KindDist> {
        self.kinds.iter().find(|k| k.kind_id == id)
    }

    /// Mean coverage of a kind's mask.
    pub fn phi_of(&self, k: &KindDist) -> f64 {
        match &k.mask {
            MaskSource::None => 1.0,
            MaskSource::Own(p) => p.phi,
            MaskSource::Group(i) => self.groups[*i].phi,
            MaskSource::ComplementTimesOwn { group, own } => (1.0 - self.groups[*group].phi) * own.phi,
        }
    }

    /// `E[m^j]` of a kind's mask, `j` = 0..3 (independent salts for complement products: `E[(1 - m_g)^j] E[m_o^j]`).
    pub fn mask_moment_of(&self, k: &KindDist, j: u32) -> f64 {
        match &k.mask {
            MaskSource::None => 1.0,
            MaskSource::Own(p) => ClumpMask::new(*p, 0).moment(j),
            MaskSource::Group(i) => ClumpMask::new(self.groups[*i], 0).moment(j),
            MaskSource::ComplementTimesOwn { group, own } => {
                ClumpMask::new(self.groups[*group], 0).keep_moment(j) * ClumpMask::new(*own, 0).moment(j)
            }
        }
    }

    pub fn mean_sq_of(&self, k: &KindDist) -> f64 {
        self.mask_moment_of(k, 2)
    }

    /// The mask mean seen by the kind's instances: `E[m c] / E[c] = (1 - g) phi + g E[m^2] / phi` (the scale's centre).
    pub fn mask_centre_of(&self, k: &KindDist) -> f64 {
        if matches!(k.mask, MaskSource::None) {
            return 1.0;
        }
        let phi = self.phi_of(k);
        (1.0 - k.g) * phi + k.g * self.mean_sq_of(k) / phi
    }

    /// Instance-weighted mean square of a kind's scale mark (clamp ignored; mask and ring terms taken independent):
    /// `1 + kj^2 / 3 + km^2 Var_c(m) + kq^2 Var_a(q)`, with `Var_c(m) = E[c m^2] - centre^2`,
    /// `E[c m^2] = (1 - g) E[m^2] + g E[m^3] / phi`, and the ring variance under the instance weight `a` from `ring`.
    pub fn scale_sq_of(&self, k: &KindDist, ring: Option<&RingMoments>) -> f64 {
        let s = &k.scale;
        let var_m = if matches!(k.mask, MaskSource::None) {
            0.0
        } else {
            let phi = self.phi_of(k);
            let ecm2 = (1.0 - k.g) * self.mask_moment_of(k, 2) + k.g * self.mask_moment_of(k, 3) / phi;
            let c = self.mask_centre_of(k);
            (ecm2 - c * c).max(0.0)
        };
        let var_q = match (ring, k.affinity) {
            (Some(r), Some(a)) => {
                let c = r.centre(a.alpha);
                ((r.eq2 + a.alpha * r.eq3) / (1.0 + a.alpha * r.q) - c * c).max(0.0)
            }
            _ => 0.0,
        };
        1.0 + s.k_jitter * s.k_jitter / 3.0 + s.k_mask * s.k_mask * var_m + s.k_ring * s.k_ring * var_q
    }

    /// Upper bound of a kind's instance-weighted footprint mean square `E_w[s^2]` for the footprint-share refusal (challenge
    /// F3.3): the closed form `1 + kj^2 / 3 + km^2 Var_c(m) + delta_lo` when the kind's instance weight is its mask factor alone
    /// (`exact`: a kind of the top tier without affinity), else `hi^2`; never above `hi^2`. `delta_lo` bounds the lower clamp:
    /// `lo^2 - max(s_min, 0)^2` when the smallest unclamped scale `s_min` lies below `lo`, else 0.
    pub fn scale_sq_bound(&self, k: &KindDist, exact: bool) -> f64 {
        let s = &k.scale;
        let hi2 = s.hi * s.hi;
        if !exact || k.affinity.is_some() {
            return hi2;
        }
        let c = self.mask_centre_of(k);
        let m_low = if matches!(k.mask, MaskSource::None) {
            0.0
        } else if s.k_mask >= 0.0 {
            s.k_mask * c
        } else {
            -s.k_mask * (1.0 - c)
        };
        let s_min = 1.0 - s.k_jitter.abs() - m_low;
        let delta_lo = if s_min < s.lo { s.lo * s.lo - s_min.max(0.0) * s_min.max(0.0) } else { 0.0 };
        (self.scale_sq_of(k, None) + delta_lo).min(hi2)
    }

    /// Largest factor `c a` a kind can reach: `(1 - g + g / phi)(1 + alpha) / (1 - F_max)`; the last factor for a suppressed
    /// kind (every kind of a tier that has a higher tier).
    pub fn peak_of(&self, k: &KindDist, suppressed: bool) -> f64 {
        let c = if matches!(k.mask, MaskSource::None) { 1.0 } else { 1.0 - k.g + k.g / self.phi_of(k) };
        let a = k.affinity.map_or(1.0, |a| 1.0 + a.alpha);
        let f = if suppressed { 1.0 / (1.0 - F_MAX) } else { 1.0 };
        c * a * f
    }

    /// `M_tier`: the largest peak among the tier's kinds, at least 1 (the stencil's candidate multiplier).
    pub fn m_tier(&self, class_kinds: &[&CoverKind], suppressed: bool) -> f64 {
        class_kinds.iter().filter_map(|k| self.kind(k.id)).map(|k| self.peak_of(k, suppressed)).fold(1.0, f64::max)
    }

    pub fn is_neutral_for(&self, class_kinds: &[&CoverKind]) -> bool {
        self.stencil == Stencil::R2
            && class_kinds
                .iter()
                .all(|k| self.kind(k.id).is_none_or(|d| (d.g == 0.0 || matches!(d.mask, MaskSource::None)) && d.affinity.is_none()))
    }

    /// Maximum footprint reach of a tier: the largest `foot_r_max * scale hi` over its kinds (point evaluation and ring reads
    /// search this plus the reading kind's ring width).
    pub fn footprint_reach(&self, class_kinds: &[&CoverKind]) -> f64 {
        class_kinds.iter().filter_map(|k| self.kind(k.id)).map(|d| d.foot_r_max * d.scale.hi.max(1.0)).fold(0.0, f64::max)
    }

    /// Kind-table refusal (the loader's checks): every field finite; `g` in `[0, 1]`; each mask's `phi` in `(0, PHI_MAX]`, scale
    /// positive, count-cap tail at most `CAP_TAIL_MAX`; pairwise distinct mask salts (challenge F5.1: the complement product's
    /// mean needs independent masks); a kind's effective `phi` at least `PHI_MIN_EFFECTIVE` (F5.3); scale bounds around 1;
    /// affinity targets not empty and all ranking above the kind's class; per tier: `M_tier N_max` within the table size and the
    /// candidate cap, and the footprint share summed over every higher tier (F3.2)
    /// `F = 1 - exp(-sum_t max_{k in t} pi E[r_k^2] E_w[s_k^2] / s_t^2)` at most `F_MAX`, `E_w[s^2]` from [`Self::scale_sq_bound`].
    pub fn validate(&self, tiers: &[TierCheck]) -> Result<(), String> {
        let fin = |v: f64| v.is_finite();
        let mask_ok = |p: &MaskParams| -> Result<(), String> {
            if !(fin(p.phi) && p.phi > 0.0 && p.phi <= PHI_MAX) || !(fin(p.scale_m) && p.scale_m > 0.0) {
                return Err(format!("mask {p:?}: phi outside (0, {PHI_MAX}] or scale not positive and finite"));
            }
            let t = ClumpMask::new(*p, 0).cap_tail();
            if t > CAP_TAIL_MAX {
                return Err(format!("mask {p:?}: count-cap tail {t:e} above {CAP_TAIL_MAX:e}"));
            }
            Ok(())
        };
        let mut salts: Vec<u64> = Vec::new();
        for p in &self.groups {
            mask_ok(p)?;
            salts.push(p.salt);
        }
        if !(fin(self.border_beta) && self.border_beta >= 0.0) {
            return Err(format!("border beta {} not finite and non-negative", self.border_beta));
        }
        let class_of = |id: u16| tiers.iter().flat_map(|t| t.kinds.iter()).find(|k| k.id == id).map(|k| k.class);
        for k in &self.kinds {
            if !(fin(k.g) && (0.0..=1.0).contains(&k.g)) {
                return Err(format!("kind {}: g {} outside [0, 1]", k.kind_id, k.g));
            }
            if let MaskSource::Own(p) | MaskSource::ComplementTimesOwn { own: p, .. } = &k.mask {
                mask_ok(p)?;
                salts.push(p.salt);
            }
            if let MaskSource::Group(i) | MaskSource::ComplementTimesOwn { group: i, .. } = &k.mask {
                if *i >= self.groups.len() {
                    return Err(format!("kind {}: group {i} missing", k.kind_id));
                }
            }
            if !matches!(k.mask, MaskSource::None) && k.g > 0.0 && self.phi_of(k) < PHI_MIN_EFFECTIVE {
                return Err(format!("kind {}: effective phi {:.4} below {PHI_MIN_EFFECTIVE}", k.kind_id, self.phi_of(k)));
            }
            let sc = &k.scale;
            if ![sc.k_jitter, sc.k_mask, sc.k_ring, sc.lo, sc.hi].into_iter().all(fin) || !(sc.lo <= 1.0 && sc.hi >= 1.0 && sc.lo > 0.0) {
                return Err(format!("kind {}: scale marks {:?}", k.kind_id, k.scale));
            }
            if ![k.foot_r_mean, k.foot_r_sq, k.foot_r_max].into_iter().all(|v| fin(v) && v >= 0.0) {
                return Err(format!("kind {}: footprint moments not finite and non-negative", k.kind_id));
            }
            if let Some(a) = k.affinity {
                if !(fin(a.alpha) && a.alpha >= 0.0 && fin(a.width_m) && a.width_m >= 0.0) || a.targets == 0 || a.targets & !7 != 0 {
                    return Err(format!("kind {}: affinity {a:?}", k.kind_id));
                }
                if let Some(c) = class_of(k.kind_id) {
                    for t in [CoverClass::Rock, CoverClass::Shrub, CoverClass::GroundCover] {
                        if a.targets & class_bit(t) != 0 && class_rank(t) >= class_rank(c) {
                            return Err(format!("kind {}: affinity target {t:?} does not rank above {c:?}", k.kind_id));
                        }
                    }
                }
            }
        }
        let mut sorted = salts.clone();
        sorted.sort_unstable();
        if sorted.windows(2).any(|w| w[0] == w[1]) {
            return Err(format!("two masks share a salt (salts {salts:?})"));
        }
        // The top tier among every tier and higher tier listed: its kinds' instance weight is their mask factor alone.
        let top_rank =
            tiers.iter().flat_map(|t| std::iter::once(t.class).chain(t.higher.iter().map(|h| h.class))).map(class_rank).min().unwrap_or(0);
        for t in tiers {
            let suppressed = !t.higher.is_empty();
            let m = self.m_tier(&t.kinds, suppressed);
            let n = m * t.n_max as f64;
            if n > BLUE_TABLE_SIZE as f64 && self.stencil == Stencil::BlueTable {
                return Err(format!("M_tier {m:.3} x N_max {} = {n:.0} exceeds the table size {BLUE_TABLE_SIZE}", t.n_max));
            }
            if n > MAX_CELL_CANDIDATES as f64 {
                return Err(format!("M_tier {m:.3} x N_max {} = {n:.0} exceeds the candidate cap {MAX_CELL_CANDIDATES}", t.n_max));
            }
            if suppressed {
                // Each higher tier realises at most `S = 1` (density at most 1 / spacing^2), so its share is bounded by its largest
                // weighted footprint area per spacing square; the tiers' Poisson shares combine as `1 - prod(1 - F_t)`.
                let mut sum = 0.0f64;
                for h in &t.higher {
                    let exact = class_rank(h.class) == top_rank;
                    let a = h
                        .kinds
                        .iter()
                        .filter_map(|k| self.kind(k.id).map(|d| core::f64::consts::PI * d.foot_r_sq * self.scale_sq_bound(d, exact)))
                        .fold(0.0, f64::max);
                    sum += a / (h.spacing_m * h.spacing_m);
                }
                let f = 1.0 - libm::exp(-sum);
                if f.is_nan() || f > F_MAX {
                    return Err(format!("footprint share {f:.3} summed over {} higher tiers can exceed F_max {F_MAX}", t.higher.len()));
                }
            }
        }
        Ok(())
    }

    /// Identity of the distribution terms (challenge F7): every field of every kind (in kind-id order), the group masks, the
    /// stencil (with the table's pinned hash) and the border factor. Production folds these into `CoverKindTable::content_hash`.
    pub fn content_hash(&self) -> u64 {
        let b = |v: f64| if v == 0.0 { 0u64 } else { v.to_bits() };
        let mask_words = |p: &MaskParams| [b(p.scale_m), b(p.phi), p.salt];
        let mut w: Vec<u64> = vec![self.kinds.len() as u64, self.groups.len() as u64];
        for g in &self.groups {
            w.extend(mask_words(g));
        }
        let mut kinds: Vec<&KindDist> = self.kinds.iter().collect();
        kinds.sort_by_key(|k| k.kind_id);
        for k in kinds {
            w.extend([u64::from(k.kind_id), b(k.g)]);
            match &k.mask {
                MaskSource::None => w.push(0),
                MaskSource::Own(p) => {
                    w.push(1);
                    w.extend(mask_words(p));
                }
                MaskSource::Group(i) => w.extend([2, *i as u64]),
                MaskSource::ComplementTimesOwn { group, own } => {
                    w.extend([3, *group as u64]);
                    w.extend(mask_words(own));
                }
            }
            match k.affinity {
                None => w.push(0),
                Some(a) => w.extend([1, b(a.alpha), b(a.width_m), u64::from(a.targets)]),
            }
            let s = &k.scale;
            w.extend([b(s.k_jitter), b(s.k_mask), b(s.k_ring), b(s.lo), b(s.hi), b(k.foot_r_mean), b(k.foot_r_sq), b(k.foot_r_max)]);
        }
        match self.stencil {
            Stencil::R2 => w.push(0),
            Stencil::BlueTable => w.extend([1, BLUE_TABLE_HASH]),
        }
        w.push(b(self.border_beta));
        hash_u64s(DIST_HASH_TAG, &w)
    }
}

/// A placement cell's key words of the distribution spike: the kind table's hash, the distribution terms' identity and the
/// placement seed (ADR 0145 point 7(a); X1's `placement_identity_words` already folds the seed).
pub fn dist_cell_key(kind_table_hash: u64, dist: &DistTable, seed: u64) -> u64 {
    hash_u64s(DIST_HASH_TAG ^ 1, &[kind_table_hash, dist.content_hash(), seed])
}

/// One higher tier of a [`TierCheck`].
pub struct HigherCheck<'a> {
    pub class: CoverClass,
    pub kinds: Vec<&'a CoverKind>,
    pub spacing_m: f64,
}

/// One tier for [`DistTable::validate`].
pub struct TierCheck<'a> {
    pub class: CoverClass,
    pub kinds: Vec<&'a CoverKind>,
    /// Neutral candidate count of the largest cell of the tier's level ([`largest_cell_count`]).
    pub n_max: usize,
    /// Every tier ranking above this one (empty for the top tier).
    pub higher: Vec<HigherCheck<'a>>,
}

/// Neutral candidate count of the largest cell of a class's placement level on a body (challenge F2): the face-centre cell's
/// spherical area over the spacing squared, as X1's `check_params` refuses it (`place.rs`).
pub fn largest_cell_count(radius_m: f64, class: CoverClass, spacing_m: f64) -> usize {
    let lvl = placement_level_for_edge(radius_m, class.default_cell_edge_m());
    let n = 1u32 << lvl;
    let centre = TileId::new(Face(0), lvl, n / 2, n / 2).expect("a cell of the face");
    libm::round(cell_spherical_area_m2(centre, radius_m) / (spacing_m * spacing_m)).max(0.0) as usize
}

/// Evaluated masks for one placement call (memoised per mask).
/// Per-cell blob memo of one mask.
type BlobMemo = HashMap<(i64, i64, i64), Vec<Blob>>;

pub struct MaskSet {
    own: HashMap<u16, (ClumpMask, BlobMemo)>,
    groups: Vec<(ClumpMask, BlobMemo)>,
}

impl MaskSet {
    pub fn new(dist: &DistTable, seed: u64) -> Self {
        let mut own = HashMap::new();
        for k in &dist.kinds {
            match &k.mask {
                MaskSource::Own(p) | MaskSource::ComplementTimesOwn { own: p, .. } => {
                    own.insert(k.kind_id, (ClumpMask::new(*p, seed), HashMap::new()));
                }
                _ => {}
            }
        }
        let groups = dist.groups.iter().map(|p| (ClumpMask::new(*p, seed), HashMap::new())).collect();
        Self { own, groups }
    }

    /// The kind's mask value at planet-fixed point `p`.
    pub fn value(&mut self, k: &KindDist, p: Vec3) -> f64 {
        match &k.mask {
            MaskSource::None => 1.0,
            MaskSource::Own(_) => {
                let (m, memo) = self.own.get_mut(&k.kind_id).expect("own mask");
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
                let (m, memo) = self.own.get_mut(&k.kind_id).expect("own mask");
                (1.0 - mg) * m.eval_with(p, memo)
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------
// Affinity ring
// ---------------------------------------------------------------------------------------------------------------------------

/// One higher-tier instance as the ring sees it: planet-fixed position (`R d`, metres), footprint radius and class.
#[derive(Clone, Copy, Debug)]
pub struct Footprint {
    pub p: Vec3,
    pub r: f64,
    pub class: CoverClass,
}

/// Expected density of one higher-ranked kind at a direction: `lambda = u / s^2`, `E[r]`, and the instance-weighted footprint
/// mean square `E[r^2] E_w[s^2]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HigherDensity {
    pub class: CoverClass,
    pub lambda: f64,
    pub er: f64,
    pub er2: f64,
}

/// Point evaluation of the higher tier near a direction: inside a footprint, ring value `q`, and the normaliser terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingRead {
    pub inside: bool,
    pub q: f64,
    pub m: RingMoments,
}

/// Poisson moments of the ring outside footprints: `q = E[q | out] = 1 - exp(-sum lambda A1)`, `f` the footprint share
/// `1 - exp(-sum lambda pi E[r^2])`, `eq2`, `eq3` = `E[q^2 | out]`, `E[q^3 | out]` from
/// `E[(1 - q)^j | out] = exp(-sum lambda int (1 - (1 - q_1)^j) dA)`, with `A_n = int q_1^n dA` for the linear ring:
/// `A1 = pi w (E[r] + w/3)`, `A2 = pi w (2 E[r]/3 + w/6)`, `A3 = pi w (E[r]/2 + w/10)`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct RingMoments {
    pub q: f64,
    pub f: f64,
    pub eq2: f64,
    pub eq3: f64,
}

impl RingMoments {
    /// The ring mean seen by the kind's instances (weight `1 + alpha q`): `(Q + alpha E[q^2]) / (1 + alpha Q)`.
    pub fn centre(&self, alpha: f64) -> f64 {
        (self.q + alpha * self.eq2) / (1.0 + alpha * self.q)
    }
}

/// [`RingMoments`] of Poisson higher tiers for ring width `w`: the ring terms `Q`, `E[q^2]`, `E[q^3]` over the target classes
/// (`targets`, [`class_bit`]), the footprint share `F` over every higher kind given.
pub fn ring_normaliser(tiers: &[HigherDensity], width_m: f64, targets: u8) -> RingMoments {
    let pi = core::f64::consts::PI;
    let w = width_m;
    let (mut a1, mut a2, mut a3, mut a_fp) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for t in tiers {
        let (lambda, er) = (t.lambda, t.er);
        if targets & class_bit(t.class) != 0 {
            a1 += lambda * pi * w * (er + w / 3.0);
            a2 += lambda * pi * w * (2.0 * er / 3.0 + w / 6.0);
            a3 += lambda * pi * w * (er / 2.0 + w / 10.0);
        }
        a_fp += lambda * pi * t.er2;
    }
    let p1 = libm::exp(-a1);
    let p2 = libm::exp(-(2.0 * a1 - a2));
    let p3 = libm::exp(-(3.0 * a1 - 3.0 * a2 + a3));
    RingMoments { q: 1.0 - p1, f: 1.0 - libm::exp(-a_fp), eq2: 1.0 - 2.0 * p1 + p2, eq3: 1.0 - 3.0 * p1 + 3.0 * p2 - p3 }
}

/// Higher-tier footprints with a bucket index (3D cells of `bucket_m`), plus the tier's expected density.
pub struct HigherTier<'a> {
    pub items: Vec<Footprint>,
    bucket_m: f64,
    map: HashMap<(i64, i64, i64), Vec<usize>>,
    /// Per direction: the expected density of every higher-ranked kind from its suitability (ADR 0145 r3 F4: the read set
    /// names it).
    pub density: &'a (dyn Fn(Vec3) -> Vec<HigherDensity> + Sync),
    pub radius_m: f64,
    /// The higher tier's maximum footprint reach ([`DistTable::footprint_reach`]).
    pub reach_m: f64,
}

impl<'a> HigherTier<'a> {
    pub fn new(
        items: Vec<Footprint>,
        bucket_m: f64,
        radius_m: f64,
        reach_m: f64,
        density: &'a (dyn Fn(Vec3) -> Vec<HigherDensity> + Sync),
    ) -> Self {
        let mut map: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        for (i, f) in items.iter().enumerate() {
            let k = (libm::floor(f.p.x / bucket_m) as i64, libm::floor(f.p.y / bucket_m) as i64, libm::floor(f.p.z / bucket_m) as i64);
            map.entry(k).or_default().push(i);
        }
        // Buckets hold indices in item order; item order is the caller's canonical order (cell id, then rank).
        for f in &items {
            assert!(f.r <= reach_m, "footprint {} m beyond the tier's reach {reach_m} m", f.r);
        }
        Self { items, bucket_m, map, density, radius_m, reach_m }
    }

    /// Ring read at `dir` for width `w` and target classes `targets`: inside any higher footprint (suppression), the ring
    /// value over the targets' footprints within `r + w` in canonical index order, and the normaliser terms.
    pub fn read(&self, dir: Vec3, width_m: f64, targets: u8) -> RingRead {
        let p = dir * self.radius_m;
        let reach = width_m + self.reach_m;
        let n = (reach / self.bucket_m).ceil() as i64;
        let (ix, iy, iz) =
            (libm::floor(p.x / self.bucket_m) as i64, libm::floor(p.y / self.bucket_m) as i64, libm::floor(p.z / self.bucket_m) as i64);
        let mut idx: Vec<usize> = Vec::new();
        for dz in -n..=n {
            for dy in -n..=n {
                for dx in -n..=n {
                    if let Some(v) = self.map.get(&(ix + dx, iy + dy, iz + dz)) {
                        idx.extend_from_slice(v);
                    }
                }
            }
        }
        idx.sort_unstable();
        let mut inside = false;
        let mut keep = 1.0f64;
        for i in idx {
            let f = self.items[i];
            let d = (p - f.p).length();
            if d < f.r {
                inside = true;
            } else if width_m > 0.0 && d < f.r + width_m && targets & class_bit(f.class) != 0 {
                keep *= (d - f.r) / width_m;
            }
        }
        let tiers = (self.density)(dir);
        RingRead { inside, q: 1.0 - keep, m: ring_normaliser(&tiers, width_m, targets) }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------
// Blue-noise table (weighted sample elimination, progressive)
// ---------------------------------------------------------------------------------------------------------------------------

fn torus_d2(a: (f64, f64), b: (f64, f64)) -> f64 {
    let mut dx = (a.0 - b.0).abs();
    let mut dy = (a.1 - b.1).abs();
    if dx > 0.5 {
        dx = 1.0 - dx;
    }
    if dy > 0.5 {
        dy = 1.0 - dy;
    }
    dx * dx + dy * dy
}

#[derive(PartialEq)]
struct HeapItem(f64, usize, u32);
impl Eq for HeapItem {}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, o: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, o: &Self) -> core::cmp::Ordering {
        // Max weight first; ties: lower index first (deterministic).
        self.0.total_cmp(&o.0).then_with(|| o.1.cmp(&self.1))
    }
}

/// Eliminates `pts[alive]` down to `target` points with Yuksel's weights for `target` points on the unit torus; returns the
/// eliminated indices in elimination order. `first` applies the `r_min` lower bound (beta 0.65, gamma 1.5).
fn eliminate(pts: &[(f64, f64)], alive: &mut Vec<usize>, target: usize, first: bool) -> Vec<usize> {
    let m = alive.len();
    let r_max = libm::sqrt(1.0 / (2.0 * libm::sqrt(3.0) * target as f64));
    let r_min = if first { r_max * (1.0 - libm::pow(target as f64 / m as f64, 1.5)) * 0.65 } else { 0.0 };
    let reach = 2.0 * r_max;
    let g = (libm::floor(1.0 / reach) as usize).max(1);
    let cell = |p: (f64, f64)| (((p.0 * g as f64) as usize).min(g - 1), ((p.1 * g as f64) as usize).min(g - 1));
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); g * g];
    for &i in alive.iter() {
        let (cx, cy) = cell(pts[i]);
        grid[cy * g + cx].push(i);
    }
    let weight = |d2: f64| {
        let d = libm::sqrt(d2).max(r_min);
        let t = 1.0 - d / reach;
        let t2 = t * t;
        let t4 = t2 * t2;
        t4 * t4
    };
    let neighbours = |i: usize, grid: &Vec<Vec<usize>>| -> Vec<usize> {
        let (cx, cy) = cell(pts[i]);
        let mut v = Vec::new();
        let span = if g < 3 { 0..g as i64 } else { -1..2 };
        for dy in span.clone() {
            for dx in span.clone() {
                let (x, y) = if g < 3 {
                    (dx as usize, dy as usize)
                } else {
                    (((cx as i64 + dx).rem_euclid(g as i64)) as usize, ((cy as i64 + dy).rem_euclid(g as i64)) as usize)
                };
                for &j in &grid[y * g + x] {
                    if j != i && torus_d2(pts[i], pts[j]) < reach * reach {
                        v.push(j);
                    }
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    };
    let n = pts.len();
    let mut w = vec![0.0f64; n];
    let mut ver = vec![0u32; n];
    let mut dead = vec![true; n];
    for &i in alive.iter() {
        dead[i] = false;
    }
    let mut nb: HashMap<usize, Vec<usize>> = HashMap::new();
    for &i in alive.iter() {
        let v = neighbours(i, &grid);
        let mut s = 0.0;
        for &j in &v {
            s += weight(torus_d2(pts[i], pts[j]));
        }
        w[i] = s;
        nb.insert(i, v);
    }
    let mut heap: BinaryHeap<HeapItem> = alive.iter().map(|&i| HeapItem(w[i], i, 0)).collect();
    let mut out = Vec::with_capacity(m - target);
    let mut left = m;
    while left > target {
        let HeapItem(_, i, v) = heap.pop().expect("heap");
        if dead[i] || v != ver[i] {
            continue;
        }
        dead[i] = true;
        left -= 1;
        out.push(i);
        for &j in &nb[&i] {
            if !dead[j] {
                w[j] -= weight(torus_d2(pts[i], pts[j]));
                ver[j] += 1;
                heap.push(HeapItem(w[j], j, ver[j]));
            }
        }
    }
    alive.retain(|&i| !dead[i]);
    out
}

/// Generates the rank-ordered toroidal blue-noise table: `BLUE_TABLE_SIZE` points in `[0, 1)^2`; every prefix is a blue-noise
/// set. 4x random points (integer hash), weighted sample elimination to the size, then progressive halvings (each stage's
/// eliminated points take the upper ranks in reverse elimination order). Offline only: its quantised output is committed as
/// [`BLUE_TABLE_BYTES`] (regenerate with the ignored test `p2_blue_table_regenerates`).
pub fn generate_blue_table() -> Vec<(f64, f64)> {
    {
        let n0 = 4 * BLUE_TABLE_SIZE;
        let pts: Vec<(f64, f64)> =
            (0..n0 as u64).map(|i| (unit(hash_u64s(BLUE_TAG, &[i, 0])), unit(hash_u64s(BLUE_TAG, &[i, 1])))).collect();
        let mut alive: Vec<usize> = (0..n0).collect();
        eliminate(&pts, &mut alive, BLUE_TABLE_SIZE, true);
        let mut ranks: Vec<usize> = vec![usize::MAX; n0];
        let mut size = BLUE_TABLE_SIZE;
        while size > 1 {
            let target = size / 2;
            let gone = eliminate(&pts, &mut alive, target, false);
            // gone.len() == size - target; the last eliminated gets rank `target`.
            for (k, &i) in gone.iter().enumerate() {
                ranks[i] = size - 1 - k;
            }
            size = target;
        }
        ranks[alive[0]] = 0;
        let mut table = vec![(0.0, 0.0); BLUE_TABLE_SIZE];
        for (i, &r) in ranks.iter().enumerate() {
            if r != usize::MAX {
                table[r] = pts[i];
            }
        }
        table
    }
}

/// Quantises a table to the committed format: per point two little-endian u16 `floor(x * 65536)`.
pub fn quantise_blue_table(t: &[(f64, f64)]) -> Vec<u8> {
    let q = |x: f64| (libm::floor(x * 65_536.0).clamp(0.0, 65_535.0)) as u16;
    t.iter().flat_map(|&(u, v)| q(u).to_le_bytes().into_iter().chain(q(v).to_le_bytes())).collect()
}

/// FNV-1a 64 over bytes (the table's identity hash).
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Point `index` of the committed table, `((q + 0.5) / 65536)` per coordinate. Refuses an index beyond the table (no wrap).
pub fn blue_point(index: usize) -> (f64, f64) {
    assert!(index < BLUE_TABLE_SIZE, "table index {index} beyond the table size {BLUE_TABLE_SIZE}");
    let b = &BLUE_TABLE_BYTES[4 * index..4 * index + 4];
    let d = |lo: u8, hi: u8| (f64::from(u16::from_le_bytes([lo, hi])) + 0.5) / 65_536.0;
    (d(b[0], b[1]), d(b[2], b[3]))
}

/// All points of the committed table (tests and statistics).
pub fn blue_table_points() -> Vec<(f64, f64)> {
    (0..BLUE_TABLE_SIZE).map(blue_point).collect()
}

/// The table stencil's per-cell map: hashed toroidal offset and one of the 8 square symmetries.
#[derive(Clone, Copy, Debug)]
pub struct TableMap {
    h: u64,
    ox: f64,
    oy: f64,
}

impl TableMap {
    pub fn new(cell: TileId, class: CoverClass, seed: u64) -> Self {
        Self {
            h: hash_u64s(TABLE_TAG, &[seed, cell.raw(), class_tag(class)]),
            ox: unit(hash_u64s(TABLE_TAG, &[seed, cell.raw(), class_tag(class), 1])),
            oy: unit(hash_u64s(TABLE_TAG, &[seed, cell.raw(), class_tag(class), 2])),
        }
    }

    pub fn uv(&self, index: usize) -> (f64, f64) {
        let (mut u, mut v) = blue_point(index);
        u += self.ox;
        v += self.oy;
        u -= libm::floor(u);
        v -= libm::floor(v);
        if (self.h >> 2) & 1 == 1 {
            core::mem::swap(&mut u, &mut v);
        }
        match self.h & 3 {
            0 => (u, v),
            1 => (1.0 - v, u),
            2 => (1.0 - u, 1.0 - v),
            _ => (v, 1.0 - u),
        }
    }
}

/// The table stencil in a cell (one point; see [`TableMap`]).
pub fn table_stencil_uv(cell: TileId, class: CoverClass, seed: u64, index: usize) -> (f64, f64) {
    TableMap::new(cell, class, seed).uv(index)
}

/// Exclusion radius of the border rule at stencil point count `n` in a cell of area `a`: `beta r_max(n)`,
/// `r_max(n) = sqrt(a / (2 sqrt(3) n))` (the hexagonal packing radius of `n` points).
fn border_radius(beta: f64, area_m2: f64, n: f64) -> f64 {
    beta * libm::sqrt(area_m2 / (2.0 * libm::sqrt(3.0) * n))
}

/// Distance in metres from `dir` to the nearest edge of a cell (challenge F4.3): the smallest distance to the four planes
/// through the centre of the body and each edge's end corners (each edge is an arc of a great circle under the tangent warp, so
/// the value is the distance to the edge's great circle up to `O(d^3 / R^2)`; no tangent shear). `planes` from
/// [`cell_edge_planes`].
pub fn edge_distance_m(planes: &[Vec3; 4], dir: Vec3, radius_m: f64) -> f64 {
    planes.iter().map(|n| n.dot(dir).abs()).fold(f64::INFINITY, f64::min) * radius_m
}

/// Unit normals of the four edge planes of a cell (see [`edge_distance_m`]).
pub fn cell_edge_planes(cell: TileId) -> [Vec3; 4] {
    let (f, s0, s1, t0, t1) = cell_face_bounds(cell);
    let c = |s: f64, t: f64| face_to_direction(&TangentWarp, f, s, t);
    let (a, b, cc, d) = (c(s0, t0), c(s1, t0), c(s1, t1), c(s0, t1));
    [a.cross(b).normalized(), b.cross(cc).normalized(), cc.cross(d).normalized(), d.cross(a).normalized()]
}

/// The border rule's order (challenge F4.3): a neighbour point `(other_rank, other_cell)` beats candidate `(rank, cell)` iff
/// its rank is lower, or equal with a lower cell id; of two close points of different cells exactly one loses.
pub fn border_beats(other_rank: f64, other_cell: u64, rank: f64, cell: u64) -> bool {
    other_rank < rank || (other_rank == rank && other_cell < cell)
}

/// The candidate count of a cell under the distribution terms; refuses a count beyond the table or the candidate cap.
pub fn dist_candidate_count(dist: &DistTable, m_tier: f64, area_m2: f64, spacing_m: f64) -> usize {
    let raw = libm::round(m_tier * (area_m2 / (spacing_m * spacing_m))).max(0.0) as usize;
    assert!(raw <= MAX_CELL_CANDIDATES, "candidate count {raw} beyond the cap {MAX_CELL_CANDIDATES} (M_tier {m_tier})");
    if dist.stencil == Stencil::BlueTable {
        assert!(raw <= BLUE_TABLE_SIZE, "candidate count {raw} beyond the table size {BLUE_TABLE_SIZE} (M_tier {m_tier})");
    }
    raw
}

/// The neighbours' stencil points the border rule can reach, as `(rank, cell raw, index, direction)` sorted by rank: point `j`
/// of neighbour `b` is listed iff its distance to `b`'s edge is below `1.1 beta r_max(j + 1)` (it can drop no candidate
/// otherwise). Reads only the neighbour's stencil, never its density.
#[allow(clippy::too_many_arguments)]
fn border_points(
    cell: TileId,
    class: CoverClass,
    seed: u64,
    radius_m: f64,
    dist: &DistTable,
    m_tier: f64,
    spacing_m: f64,
) -> Vec<(f64, u64, usize, Vec3)> {
    let mut nb = cell.neighbors8();
    nb.sort_by_key(|c| c.raw());
    nb.dedup();
    let mut out = Vec::new();
    for b in nb {
        let (bf, bs0, bs1, bt0, bt1) = cell_face_bounds(b);
        let area_b = cell_spherical_area_m2(b, radius_m);
        let n_b = dist_candidate_count(dist, m_tier, area_b, spacing_m);
        let planes_b = cell_edge_planes(b);
        let map = TableMap::new(b, class, seed);
        for j in 0..n_b {
            let (u, v) = map.uv(j);
            let dir = face_to_direction(&TangentWarp, bf, bs0 + (bs1 - bs0) * u, bt0 + (bt1 - bt0) * v);
            let e = edge_distance_m(&planes_b, dir, radius_m);
            if e < 1.1 * border_radius(dist.border_beta, area_b, (j + 1) as f64) {
                out.push(((j as f64 + 0.5) / n_b as f64, b.raw(), j, dir));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    out
}

// ---------------------------------------------------------------------------------------------------------------------------
// Placement
// ---------------------------------------------------------------------------------------------------------------------------

/// Per-instance cover marks (index-aligned with the result's instances).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistMark {
    pub mask: f64,
    pub ring_q: f64,
    pub scale: f64,
}

/// [`crate::cover_suitability::place_cell_with`] with the distribution terms. With neutral terms on the R2 stencil the
/// result is bit-identical to it (tested).
#[allow(clippy::too_many_arguments)]
pub fn place_cell_dist(
    cell: TileId,
    class: CoverClass,
    radius_m: f64,
    seed: u64,
    mat_table: &SurfaceMaterialTable,
    cover_table: &CoverKindTable,
    dist: &DistTable,
    sample_drivers: &dyn Fn(Vec3) -> ([f64; 11], Option<usize>),
    sample_height: &dyn Fn(Vec3) -> f64,
    sample_liquid_depth: &dyn Fn(Vec3) -> f64,
    normal_baseline_m: f64,
    higher: Option<&HigherTier>,
) -> (PlacementCellResult, Vec<DistMark>) {
    let (face, s0, s1, t0, t1) = cell_face_bounds(cell);
    let centre_dir = face_to_direction(&TangentWarp, face, (s0 + s1) * 0.5, (t0 + t1) * 0.5);
    let centre_h = sample_height(centre_dir);
    let anchor_h = if centre_h.is_finite() { centre_h } else { 0.0 };
    let cell_anchor_m = centre_dir * (radius_m + anchor_h);
    let area_m2 = cell_spherical_area_m2(cell, radius_m);

    let class_kinds: Vec<&CoverKind> = cover_table.kinds.iter().filter(|k| k.class == class).collect();
    if class_kinds.is_empty() || area_m2 <= 0.0 {
        return (PlacementCellResult { cell, class, area_m2, candidate_count: 0, cell_anchor_m, instances: Vec::new() }, Vec::new());
    }
    // Every kind of a tier with a higher tier is suppressed inside its footprints (ADR 0145 point 6), with the `1 / (1 - F)`
    // normaliser; the caller passes `higher` iff the tier has one.
    let suppressed = higher.is_some();
    let neutral = dist.is_neutral_for(&class_kinds) && !suppressed;
    let kd: Vec<Option<&KindDist>> = class_kinds.iter().map(|k| dist.kind(k.id)).collect();
    let bare = if suppressed { 1.0 / (1.0 - F_MAX) } else { 1.0 };
    let peaks: Vec<f64> = kd.iter().map(|d| d.map_or(bare, |d| dist.peak_of(d, suppressed))).collect();
    let phis: Vec<f64> = kd.iter().map(|d| d.map_or(1.0, |d| dist.phi_of(d))).collect();
    let centres: Vec<f64> = kd.iter().map(|d| d.map_or(1.0, |d| dist.mask_centre_of(d))).collect();
    let m_tier = if neutral { 1.0 } else { peaks.iter().copied().fold(1.0, f64::max) };

    let class_spacing_m = class_kinds.iter().map(|k| k.spacing_m).fold(f64::INFINITY, f64::min).max(0.1);
    // The stencil holds M_tier times the spacing's candidates (M_tier = 1: ADR 0145 point 3's N). Neutral terms keep X2's
    // count bit for bit; the distribution terms refuse a count beyond the table or the cap.
    let candidate_count = if neutral {
        let raw_count = libm::round(area_m2 / (class_spacing_m * class_spacing_m)).max(0.0);
        (raw_count as usize).min(MAX_CELL_CANDIDATES)
    } else {
        dist_candidate_count(dist, m_tier, area_m2, class_spacing_m)
    };
    if candidate_count == 0 {
        return (PlacementCellResult { cell, class, area_m2, candidate_count: 0, cell_anchor_m, instances: Vec::new() }, Vec::new());
    }
    let lattice = CellDensityLattice::build(cell, class, mat_table, cover_table, sample_drivers);
    let mut masks = MaskSet::new(dist, seed);
    let mut instances = Vec::new();
    let mut marks = Vec::new();
    let table_map = TableMap::new(cell, class, seed);
    let border = if dist.stencil == Stencil::BlueTable && dist.border_beta > 0.0 {
        border_points(cell, class, seed, radius_m, dist, m_tier, class_spacing_m)
    } else {
        Vec::new()
    };
    let planes = cell_edge_planes(cell);
    let no_ring = RingRead { inside: false, q: 0.0, m: RingMoments::default() };
    // Per kind: the ring read key `(width, targets)` (challenge F5.4: each kind reads its own ring).
    let ring_keys: Vec<(f64, u8)> = kd.iter().map(|d| d.and_then(|d| d.affinity).map_or((0.0, 0u8), |a| (a.width_m, a.targets))).collect();

    for i in 0..candidate_count {
        let rank_i = (i as f64 + 0.5) / candidate_count as f64;
        let (u, v) = match dist.stencil {
            Stencil::R2 => progressive_stencil_uv(cell, class, seed, i),
            Stencil::BlueTable => table_map.uv(i),
        };
        let s = s0 + (s1 - s0) * u;
        let t = t0 + (t1 - t0) * v;
        let dir = face_to_direction(&TangentWarp, face, s, t);

        let mut weights = lattice.sample_uv(u, v);
        let mut mark = DistMark { mask: 1.0, ring_q: 0.0, scale: 1.0 };
        let mut rings: Vec<Option<RingRead>> = vec![None; kd.len()];
        let mut mvals: Vec<Option<f64>> = vec![None; kd.len()];
        if !neutral {
            // Cheap bound first: S' <= sum u_k peak_k.
            let bound: f64 = weights.iter().zip(peaks.iter()).map(|(w, p)| w * p).sum();
            if rank_i * m_tier >= bound {
                continue;
            }
            let p_m = dir * radius_m;
            for (k, w) in weights.iter_mut().enumerate() {
                if *w <= 0.0 {
                    continue;
                }
                let d = kd[k];
                let mut f = 1.0;
                if let Some(d) = d.filter(|d| d.g != 0.0 && !matches!(d.mask, MaskSource::None)) {
                    let m = masks.value(d, p_m);
                    mvals[k] = Some(m);
                    f = 1.0 - d.g + d.g * m / phis[k];
                }
                let affinity = d.and_then(|d| d.affinity);
                if affinity.is_some() || suppressed {
                    let key = ring_keys[k];
                    let cached = (0..k).find(|&j| rings[j].is_some() && ring_keys[j] == key).and_then(|j| rings[j]);
                    let rr = match (cached, higher) {
                        (Some(r), _) => r,
                        (None, Some(h)) => h.read(dir, key.0, key.1),
                        (None, None) => no_ring,
                    };
                    rings[k] = Some(rr);
                    // A kind table whose summed footprint share can pass `F_MAX` is refused (`validate`, challenge F3.2); the
                    // runtime share never exceeds the refusal's bound, so no clip.
                    assert!(!suppressed || rr.m.f <= F_MAX + 1e-12, "footprint share {} above F_max {F_MAX}: table not validated", rr.m.f);
                    let fc = if suppressed { rr.m.f } else { 0.0 };
                    let alpha = affinity.map_or(0.0, |a| a.alpha);
                    f *= if suppressed && rr.inside { 0.0 } else { (1.0 + alpha * rr.q) / ((1.0 + alpha * rr.m.q) * (1.0 - fc)) };
                }
                *w *= f;
            }
        }
        let pre_sum: f64 = weights.iter().sum();
        if rank_i * m_tier >= pre_sum {
            continue;
        }

        // Liquid after the rank bounds (pure skips, result unchanged; fewer probes).
        let liq = sample_liquid_depth(dir);
        if !liq.is_finite() || liq > 0.0 {
            continue;
        }

        let height_m = sample_height(dir);
        let (normal, slope_deg) = canonical_surface_normal(dir, radius_m, normal_baseline_m, sample_height);
        let mut s_class = 0.0f64;
        for (w, kind) in weights.iter_mut().zip(class_kinds.iter()) {
            if !slope_deg.is_finite() || slope_deg > kind.slope_max_deg {
                *w = 0.0;
            } else {
                s_class += *w;
            }
        }
        s_class = s_class.min(m_tier);
        let thresh = s_class / m_tier;
        if s_class <= 0.0 || rank_i >= thresh {
            continue;
        }

        // Border rule (table stencil): drop the candidate if a neighbour's stencil point of lower rank lies within
        // `beta r_max(i + 1)`.
        if !border.is_empty() {
            let e = edge_distance_m(&planes, dir, radius_m);
            let d_rule = border_radius(dist.border_beta, area_m2, (i + 1) as f64);
            if e < 1.1 * d_rule {
                let d2 = (d_rule / radius_m) * (d_rule / radius_m);
                let hit = border.iter().take_while(|b| b.0 <= rank_i).any(|b| {
                    let x = b.3 - dir;
                    border_beats(b.0, b.1, rank_i, cell.raw()) && x.dot(x) < d2
                });
                if hit {
                    continue;
                }
            }
        }

        let pick_h = hash_u64s(CELL_HASH_TAG, &[seed, cell.raw(), class_tag(class), i as u64, 0x7069_636b]);
        let pick_u = unit(pick_h) * s_class;
        let mut acc = 0.0f64;
        let mut chosen: Option<(usize, &CoverKind)> = None;
        for (k, (&w, &kind)) in weights.iter().zip(class_kinds.iter()).enumerate() {
            if w <= 0.0 {
                continue;
            }
            chosen = Some((k, kind));
            acc += w;
            if pick_u < acc {
                break;
            }
        }
        let Some((ck, chosen)) = chosen else {
            continue;
        };

        let thin_rank = (rank_i / thresh).clamp(0.0, 1.0 - f64::EPSILON);
        let thin_rank_u16 = (libm::floor(thin_rank * 65_536.0).clamp(0.0, 65_535.0)) as u16;
        let yaw_h = hash_u64s(CELL_HASH_TAG, &[seed, cell.raw(), class_tag(class), i as u64, 0x7961_7700]);
        let yaw_rad = (unit(yaw_h) * core::f64::consts::TAU) as f32;
        let world_pos = dir * (radius_m + height_m);
        let rel = world_pos - cell_anchor_m;
        let cell_local_offset_m = [rel.x as f32, rel.y as f32, rel.z as f32];

        // Marks of the chosen kind (challenge F5.4): its own mask value and ring read.
        let rr = rings[ck].unwrap_or(no_ring);
        mark.ring_q = rr.q;
        if let Some(m) = mvals[ck] {
            mark.mask = m;
        }
        // Scale mark: own salt; centred terms of jitter, the chosen kind's mask and ring.
        if let Some(d) = kd[ck] {
            if d.scale != ScaleMarks::NONE {
                let p_m = dir * radius_m;
                let m = if matches!(d.mask, MaskSource::None) { centres[ck] } else { mvals[ck].unwrap_or_else(|| masks.value(d, p_m)) };
                mark.mask = m;
                let h = unit(hash_u64s(SCALE_TAG, &[seed, cell.raw(), class_tag(class), i as u64]));
                let sc = &d.scale;
                // Ring term centred on its mean over the kind's instances (weight `1 + alpha q`).
                let q_centre = d.affinity.map_or(0.0, |a| rr.m.centre(a.alpha));
                let ring_term = if d.affinity.is_some() { sc.k_ring * (rr.q - q_centre) } else { 0.0 };
                mark.scale = (1.0 + sc.k_jitter * (2.0 * h - 1.0) + sc.k_mask * (m - centres[ck]) + ring_term).clamp(sc.lo, sc.hi);
            }
        }

        instances.push(PlacedInstance {
            kind_id: chosen.id,
            class,
            dir,
            height_m,
            cell_local_offset_m,
            normal,
            yaw_rad,
            thin_rank,
            thin_rank_u16,
        });
        marks.push(mark);
    }

    (PlacementCellResult { cell, class, area_m2, candidate_count, cell_anchor_m, instances }, marks)
}

const fn class_tag(class: CoverClass) -> u64 {
    match class {
        CoverClass::Rock => 1,
        CoverClass::GroundCover => 2,
        CoverClass::Shrub => 3,
    }
}

// ---------------------------------------------------------------------------------------------------------------------------
// The P2 first-value table for the X2 kinds (proposal section 5)
// ---------------------------------------------------------------------------------------------------------------------------

/// Group index of the rock-shrub group in [`p2_first_values`].
pub const GROUP_ROCK_SHRUB: usize = 0;

/// Section 5's first values on X2's three kinds: boulder (rock-shrub group: L 25, phi 0.35, g 0.8), scree (own: L 15,
/// phi 0.40, g 0.7), grass as meadow_grass (complement of rock-shrub times own L 6, phi 0.60; g 0.2; affinity rock 1.5,
/// 2.5 m; suppressed in rock footprints as the lower-ranked tier). Scale marks on. Stencil: the blue-noise table with the
/// border rule.
pub fn p2_first_values() -> DistTable {
    use crate::cover_patch::{BOULDER, GRASS, SCREE};
    let rs = MaskParams { scale_m: 25.0, phi: 0.35, salt: 0x7273 };
    DistTable {
        groups: vec![rs],
        kinds: vec![
            KindDist {
                kind_id: BOULDER,
                g: 0.8,
                mask: MaskSource::Group(GROUP_ROCK_SHRUB),
                affinity: None,
                scale: ScaleMarks { k_jitter: 0.25, k_mask: 0.5, k_ring: 0.0, lo: 0.5, hi: 1.6 },
                foot_r_mean: 1.5,
                foot_r_sq: (2.2 * 2.2 * 2.2 - 0.8 * 0.8 * 0.8) / (3.0 * 1.4),
                foot_r_max: 2.2,
            },
            KindDist {
                kind_id: SCREE,
                g: 0.7,
                mask: MaskSource::Own(MaskParams { scale_m: 15.0, phi: 0.40, salt: 0x7363 }),
                affinity: None,
                scale: ScaleMarks { k_jitter: 0.25, k_mask: 0.5, k_ring: 0.0, lo: 0.5, hi: 1.6 },
                foot_r_mean: 0.55,
                foot_r_sq: (0.8 * 0.8 * 0.8 - 0.3 * 0.3 * 0.3) / (3.0 * 0.5),
                foot_r_max: 0.8,
            },
            KindDist {
                kind_id: GRASS,
                g: 0.2,
                mask: MaskSource::ComplementTimesOwn { group: GROUP_ROCK_SHRUB, own: MaskParams { scale_m: 6.0, phi: 0.60, salt: 0x6d67 } },
                affinity: Some(Affinity { alpha: 1.5, width_m: 2.5, targets: class_bit(CoverClass::Rock) }),
                scale: ScaleMarks { k_jitter: 0.25, k_mask: 0.3, k_ring: 0.4, lo: 0.5, hi: 1.6 },
                foot_r_mean: 0.25,
                foot_r_sq: 0.0625,
                foot_r_max: 0.25,
            },
        ],
        stencil: Stencil::BlueTable,
        border_beta: P2_BORDER_BETA,
    }
}

/// Kind id of the synthetic shrub of the three-tier table ([`p2_three_tier_kind_table`]).
pub const SHRUB: u16 = 4;

/// X2's kind table plus a synthetic low shrub (spacing 4 m, footprint 0.2-0.5 m, suitable on X2's meadow and rock materials)
/// for the three-tier rock > shrub > grass measurements (challenge F3, F6, F8.2).
pub fn p2_three_tier_kind_table() -> CoverKindTable {
    let mut t = crate::cover_patch::x2_kind_table();
    let mut shrub = t.kinds.iter().find(|k| k.id == crate::cover_patch::GRASS).expect("grass").clone();
    shrub.id = SHRUB;
    shrub.name = "low_shrub".into();
    shrub.class = CoverClass::Shrub;
    shrub.spacing_m = 4.0;
    shrub.slope_max_deg = 32.0;
    shrub.compat = [(4u16, 0.45), (10, 0.4), (3, 0.3), (1, 0.1)].into_iter().collect();
    t.kinds.push(shrub);
    t
}

/// Footprint radius of an instance in metres: X2's kinds, and the synthetic shrub uniform in `[0.2, 0.5]` m.
pub fn p2_footprint_radius_m(kind_id: u16, dir: Vec3) -> f64 {
    if kind_id == SHRUB {
        let h = hash_u64s(0x7368_7262, &[dir.x.to_bits(), dir.y.to_bits(), dir.z.to_bits()]);
        0.2 + 0.3 * unit(h)
    } else {
        crate::cover_patch::footprint_radius_m(kind_id, dir)
    }
}

/// The retuned values (revision 2026-12-23, challenge F8.2): scree and grass clump visibly (`g` 0.9 and 0.55), the synthetic
/// shrub reads the rock-shrub group mask and an affinity ring around rocks, grass is the complement of the rock-shrub group
/// times its own mask (effective `phi` 0.26) with an affinity ring around rocks only. Boulder as the first values.
pub fn p2_retuned_values() -> DistTable {
    use crate::cover_patch::{GRASS, SCREE};
    let mut d = p2_first_values();
    for k in &mut d.kinds {
        if k.kind_id == SCREE {
            k.g = 0.9;
            k.mask = MaskSource::Own(MaskParams { scale_m: 15.0, phi: 0.30, salt: 0x7363 });
        }
        if k.kind_id == GRASS {
            k.g = 0.55;
            k.mask = MaskSource::ComplementTimesOwn { group: GROUP_ROCK_SHRUB, own: MaskParams { scale_m: 6.0, phi: 0.40, salt: 0x6d67 } };
        }
    }
    d.kinds.push(KindDist {
        kind_id: SHRUB,
        g: 0.6,
        mask: MaskSource::Group(GROUP_ROCK_SHRUB),
        affinity: Some(Affinity { alpha: 1.0, width_m: 1.5, targets: class_bit(CoverClass::Rock) }),
        scale: ScaleMarks { k_jitter: 0.2, k_mask: 0.3, k_ring: 0.3, lo: 0.6, hi: 1.4 },
        foot_r_mean: 0.35,
        foot_r_sq: (0.5 * 0.5 * 0.5 - 0.2 * 0.2 * 0.2) / (3.0 * 0.3),
        foot_r_max: 0.5,
    });
    d
}

/// Border-rule factor of the first-value table (chosen by `p2_table_stencil_border_at_keep_fraction_one`).
pub const P2_BORDER_BETA: f64 = 0.6;

// ---------------------------------------------------------------------------------------------------------------------------
// Point-pattern statistics (census only; never part of the field)
// ---------------------------------------------------------------------------------------------------------------------------

/// Variance-to-mean ratio of quadrat counts (`q` metre squares tiling `[-half, half]^2`; 1: Poisson, < 1: even, > 1: clumped).
pub fn quadrat_vmr(pts: &[(f64, f64)], half: f64, q: f64) -> f64 {
    let n = libm::floor(2.0 * half / q) as i64;
    if n < 2 {
        return f64::NAN;
    }
    let mut c = vec![0f64; (n * n) as usize];
    for &(x, y) in pts {
        let (i, j) = (libm::floor((x + half) / q) as i64, libm::floor((y + half) / q) as i64);
        if i >= 0 && j >= 0 && i < n && j < n {
            c[(j * n + i) as usize] += 1.0;
        }
    }
    let m = c.iter().sum::<f64>() / c.len() as f64;
    let v = c.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (c.len() as f64 - 1.0);
    if m > 0.0 {
        v / m
    } else {
        f64::NAN
    }
}

/// Pair correlation `g(r)` on annuli `[edges[i], edges[i + 1])` for points in `[-half, half]^2` (reference points at least
/// `edges.last()` from the window edge; density from all points). 1: no correlation at that distance.
pub fn pair_correlation(pts: &[(f64, f64)], half: f64, edges: &[f64]) -> Vec<f64> {
    let rmax = *edges.last().expect("edges");
    let inside: Vec<(f64, f64)> = pts.iter().copied().filter(|p| p.0.abs() <= half && p.1.abs() <= half).collect();
    let density = inside.len() as f64 / (4.0 * half * half);
    let b = rmax.max(1e-3);
    let mut map: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in inside.iter().enumerate() {
        map.entry((libm::floor(p.0 / b) as i64, libm::floor(p.1 / b) as i64)).or_default().push(i);
    }
    let mut counts = vec![0f64; edges.len() - 1];
    let mut n_ref = 0f64;
    for (i, p) in inside.iter().enumerate() {
        if p.0.abs() > half - rmax || p.1.abs() > half - rmax {
            continue;
        }
        n_ref += 1.0;
        let (bx, by) = (libm::floor(p.0 / b) as i64, libm::floor(p.1 / b) as i64);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(v) = map.get(&(bx + dx, by + dy)) {
                    for &j in v {
                        if j == i {
                            continue;
                        }
                        let d = libm::hypot(p.0 - inside[j].0, p.1 - inside[j].1);
                        if d < rmax {
                            if let Some(k) = edges.windows(2).position(|w| d >= w[0] && d < w[1]) {
                                counts[k] += 1.0;
                            }
                        }
                    }
                }
            }
        }
    }
    edges
        .windows(2)
        .zip(counts.iter())
        .map(|(w, c)| c / (n_ref * density * core::f64::consts::PI * (w[1] * w[1] - w[0] * w[0])).max(1e-12))
        .collect()
}

/// One higher-ranked kind for [`higher_density_at`]: id, class, suitability `u` at the direction, its tier's spacing.
#[derive(Clone, Copy, Debug)]
pub struct HigherKindU {
    pub id: u16,
    pub class: CoverClass,
    pub u: f64,
    pub spacing_m: f64,
}

/// The higher tiers' expected density at `dir` per kind from their suitability `u_k` (lattice value at `dir`) and stencil
/// spacing, over every higher class (rock, then shrub). Per class an over-full suitability sum is scaled down to `S = 1`
/// (ADR 0145 point 5). The footprint mean square is `E[r^2] min(hi^2, E_w[s^2])`, with the ring variance of a kind that has an
/// affinity from the classes above it, transitively (challenge F3.3). `local`: each `u_k` times the kind's own mask factor
/// `c_k(dir)` (pure, no world read); otherwise the regional mean (the chosen form).
pub fn higher_density_at(dist: &DistTable, kinds: &[HigherKindU], dir: Vec3, radius_m: f64, seed: u64, local: bool) -> Vec<HigherDensity> {
    let mut order: Vec<HigherKindU> = kinds.to_vec();
    order.sort_by_key(|k| (class_rank(k.class), k.id));
    let sum_of = |c: CoverClass| kinds.iter().filter(|k| k.class == c).map(|k| k.u).sum::<f64>();
    let mut out: Vec<HigherDensity> = Vec::new();
    for k in order {
        let Some(d) = dist.kind(k.id) else { continue };
        let sum = sum_of(k.class);
        let norm = if sum > 1.0 { 1.0 / sum } else { 1.0 };
        let mut c = 1.0;
        if local && d.g != 0.0 && !matches!(d.mask, MaskSource::None) {
            let p = dir * radius_m;
            let m = match &d.mask {
                MaskSource::None => 1.0,
                MaskSource::Own(mp) => ClumpMask::new(*mp, seed).eval(p),
                MaskSource::Group(i) => ClumpMask::new(dist.groups[*i], seed).eval(p),
                MaskSource::ComplementTimesOwn { group, own } => {
                    (1.0 - ClumpMask::new(dist.groups[*group], seed).eval(p)) * ClumpMask::new(*own, seed).eval(p)
                }
            };
            c = 1.0 - d.g + d.g * m / dist.phi_of(d);
        }
        let ring = d.affinity.map(|a| {
            let above: Vec<HigherDensity> = out.iter().copied().filter(|h| class_rank(h.class) < class_rank(k.class)).collect();
            ring_normaliser(&above, a.width_m, a.targets)
        });
        let es2 = dist.scale_sq_of(d, ring.as_ref()).min(d.scale.hi * d.scale.hi);
        out.push(HigherDensity {
            class: k.class,
            lambda: k.u * norm * c / (k.spacing_m * k.spacing_m),
            er: d.foot_r_mean,
            er2: d.foot_r_sq * es2,
        });
    }
    out
}
