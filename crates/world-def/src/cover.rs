//! The cover kind table of a body (WDEF-024, ADR 0145 point 4, ADR 0147): classes, tiers, kinds with their suitability, and the distribution terms of ADR 0147 per
//! kind (clump mask source, affinity ring, scale marks), the group masks, the refusals and the canonical words. World data held beside the nodes (it enters no node
//! hash, so no height key); the placement field `place(cell)` of `planet-generators` reads it. A body without a table places no cover.

use std::collections::{BTreeMap, BTreeSet};

use planet_core::hash::{hash_u64s, HASH_VERSION};

use crate::region::SURFACE_TYPES;
use crate::surface_material::{Response, SurfaceMaterialTable, DRIVER_CHANNELS, MAX_RESPONSES};

/// The most kinds one table holds.
pub const MAX_COVER_KINDS: usize = 32;
/// The most mask groups one table holds.
pub const MAX_MASK_GROUPS: usize = 8;
/// The largest suitability scale a surface-type rule may give a kind (ADR 0145 point 4).
pub const MAX_REGION_KIND_SCALE: f64 = 4.0;
/// The largest footprint reach in metres a kind may have (its footprint radius times its largest scale): it bounds the reach of point evaluation (ADR 0145 point 6).
pub const MAX_FOOTPRINT_M: f64 = 8.0;
/// The most sub-tiers one class holds.
pub const MAX_SUB_TIERS: u8 = 4;
/// The largest footprint share a kind table may let the higher tiers take of a lower tier's ground (ADR 0147 point 5).
pub const F_MAX: f64 = 0.25;
/// The largest mask coverage `phi` of a mask (ADR 0147).
pub const PHI_MAX: f64 = 0.9;
/// The smallest effective mask coverage a kind may read (`phi` of its source, complement products included): the mask factor's peak `1 - g + g / phi` stays at most 20.
pub const PHI_MIN_EFFECTIVE: f64 = 0.05;
/// The largest probability that the blob count cap truncates a cell's Poisson draw (the cap's mean-bias bound).
pub const CAP_TAIL_MAX: f64 = 1e-9;
/// The smallest and largest mask scale `L` in metres.
pub const MIN_MASK_SCALE_M: f64 = 0.1;
pub const MAX_MASK_SCALE_M: f64 = 10_000.0;
/// The most blob centres one 3D mask cell holds.
pub const BLOB_COUNT_CAP: u32 = 32;

const TABLE_HASH_TAG: u64 = 0x636f_7672;

/// A cover class (ADR 0145 point 4). The declaration order is the class rank of point 6: rock above shrub above ground cover (`Ord`: the smaller ranks higher).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CoverClass {
    Rock,
    Shrub,
    GroundCover,
}

impl CoverClass {
    pub const ALL: [CoverClass; 3] = [CoverClass::Rock, CoverClass::Shrub, CoverClass::GroundCover];

    pub const fn name(self) -> &'static str {
        match self {
            CoverClass::Rock => "rock",
            CoverClass::Shrub => "shrub",
            CoverClass::GroundCover => "ground_cover",
        }
    }

    pub fn from_name(s: &str) -> Option<CoverClass> {
        Self::ALL.into_iter().find(|c| c.name() == s)
    }

    /// The target edge in metres of the class's placement cells (ADR 0145 point 2; the realised edge varies with the body's radius).
    pub const fn target_cell_edge_m(self) -> f64 {
        match self {
            CoverClass::Rock => 128.0,
            CoverClass::Shrub => 64.0,
            CoverClass::GroundCover => 32.0,
        }
    }

    /// A stable word of the class for hashes (never reordered).
    pub const fn tag(self) -> u64 {
        match self {
            CoverClass::Rock => 1,
            CoverClass::GroundCover => 2,
            CoverClass::Shrub => 3,
        }
    }

    /// The bit of the class in [`Affinity::targets`].
    pub const fn bit(self) -> u8 {
        match self {
            CoverClass::Rock => 1,
            CoverClass::Shrub => 2,
            CoverClass::GroundCover => 4,
        }
    }

    /// The rank of the class: 0 ranks highest.
    pub const fn rank(self) -> u8 {
        match self {
            CoverClass::Rock => 0,
            CoverClass::Shrub => 1,
            CoverClass::GroundCover => 2,
        }
    }
}

/// A placement tier: a class, or a class's sub-tier (ADR 0145 point 3). A tier has one stencil. `Ord` is the rank order of point 6: a smaller tier ranks higher
/// (a class above the next; within a class a smaller `sub` is the coarser sub-tier and ranks above a finer one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tier {
    pub class: CoverClass,
    pub sub: u8,
}

/// The parameters of one clump mask (ADR 0147 point 2): scale `L` in metres, mean coverage `phi` in `(0, PHI_MAX]` and a salt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskParams {
    pub scale_m: f64,
    pub phi: f64,
    pub salt: u64,
}

fn bump_integral(n: u32) -> f64 {
    // `int K^n dV / r^3` for `K = (1 - rho^2)^2`: 4 pi int_0^1 (1 - x^2)^(2 n) x^2 dx.
    let pi = core::f64::consts::PI;
    match n {
        1 => 32.0 * pi / 105.0,
        2 => 512.0 * pi / 3465.0,
        3 => 4096.0 * pi / 45045.0,
        _ => panic!("moment order {n}"),
    }
}

impl MaskParams {
    /// The smallest and largest blob radius: uniform in `[0.5 L, 1.5 L]`.
    pub fn radii(&self) -> (f64, f64) {
        (0.5 * self.scale_m, 1.5 * self.scale_m)
    }

    /// `E[r^3]` of the blob radius (`1.25 L^3`).
    pub fn e_r3(&self) -> f64 {
        let (lo, hi) = self.radii();
        (hi * hi * hi * hi - lo * lo * lo * lo) / (4.0 * (hi - lo))
    }

    /// Blob centres per unit volume: `-ln(1 - phi) / E[V]`, `E[V] = 32 pi E[r^3] / 105`.
    pub fn lambda(&self) -> f64 {
        -libm::log(1.0 - self.phi) / (bump_integral(1) * self.e_r3())
    }

    /// Mean blob count of a mask cell (the cube of the largest radius).
    pub fn mu(&self) -> f64 {
        let (_, hi) = self.radii();
        self.lambda() * hi * hi * hi
    }

    /// `E[P^j]` of the keep product `P = 1 - m` (uncapped count): `exp(-lambda E[r^3] I_j)`, `I_1 = int K`, `I_2 = int (1 - (1 - K)^2)`, `I_3 = int (1 - (1 - K)^3)`.
    pub fn keep_moment(&self, j: u32) -> f64 {
        let i = match j {
            0 => return 1.0,
            1 => bump_integral(1),
            2 => 2.0 * bump_integral(1) - bump_integral(2),
            3 => 3.0 * bump_integral(1) - 3.0 * bump_integral(2) + bump_integral(3),
            _ => panic!("moment order {j}"),
        };
        libm::exp(-self.lambda() * self.e_r3() * i)
    }

    /// `E[m^j]`, `j` = 0..3.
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

    /// The probability that the count cap truncates a cell's Poisson draw.
    pub fn cap_tail(&self) -> f64 {
        let mu = self.mu();
        let mut p = libm::exp(-mu);
        let mut cdf = p;
        for n in 1..=BLOB_COUNT_CAP {
            p *= mu / f64::from(n);
            cdf += p;
        }
        if cdf.is_nan() {
            return f64::NAN;
        }
        (1.0 - cdf).max(0.0)
    }
}

/// Which mask a kind reads (ADR 0147 point 3).
#[derive(Clone, Debug, PartialEq)]
pub enum MaskSource {
    /// No mask: the factor is 1 whatever `g`.
    None,
    /// The kind's own mask.
    Own(MaskParams),
    /// A group mask shared by several kinds (an index into [`CoverKindTable::groups`]).
    Group(usize),
    /// The complement of a group's mask times the kind's own mask: `m = (1 - m_group) m_own`, `phi = (1 - phi_group) phi_own` (independent salts, so the mean is exact).
    ComplementTimesOwn { group: usize, own: MaskParams },
}

/// The affinity of a kind to the footprints of its target classes (ADR 0147 point 4): every target ranks above the kind's class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affinity {
    pub alpha: f64,
    pub width_m: f64,
    /// Target classes, one bit per class ([`CoverClass::bit`]); not empty.
    pub targets: u8,
}

/// The scale mark of a kind (ADR 0147 point 7): `s = clamp(1 + kj (2h - 1) + km (m - c_m) + kq (q - c_q), lo, hi)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleMarks {
    pub k_jitter: f64,
    pub k_mask: f64,
    pub k_ring: f64,
    pub lo: f64,
    pub hi: f64,
}

impl ScaleMarks {
    /// No scale mark: every instance has scale exactly 1.
    pub const NONE: ScaleMarks = ScaleMarks { k_jitter: 0.0, k_mask: 0.0, k_ring: 0.0, lo: 1.0, hi: 1.0 };
}

/// The distribution terms of one kind (ADR 0147). The default is neutral: ADR 0145's placement, bit for bit.
#[derive(Clone, Debug, PartialEq)]
pub struct KindDist {
    /// The mask gain in `[0, 1]`: the kind's factor is `c = 1 - g + g m / phi`.
    pub g: f64,
    pub mask: MaskSource,
    pub affinity: Option<Affinity>,
    pub scale: ScaleMarks,
}

impl Default for KindDist {
    fn default() -> Self {
        Self { g: 0.0, mask: MaskSource::None, affinity: None, scale: ScaleMarks::NONE }
    }
}

/// One kind of the table (ADR 0145 point 4).
#[derive(Clone, Debug, PartialEq)]
pub struct CoverKind {
    /// Stable id, at least 1; the table is sorted by it and a stencil picks its kinds in this order.
    pub id: u16,
    pub name: String,
    pub class: CoverClass,
    /// The kind's sub-tier of its class: 0 is the coarsest.
    pub sub_tier: u8,
    /// The kind's own spacing in metres; its tier's stencil takes the finest of its kinds.
    pub spacing_m: f64,
    /// The kind's base cover footprint radius in metres: no lower-ranked instance stands inside it (point 6); an instance's footprint is this times its scale.
    pub footprint_m: f64,
    /// The candidate slope cutoff in degrees, in `(0, 90]` (ADR 0145 point 5, option (d)): a candidate whose physical slope is above it is not this kind.
    pub slope_max_k: f64,
    /// The compatibility in `[0, 1]` per surface material id.
    pub compat: BTreeMap<u16, f64>,
    /// Trapezoid responses over GEN-221's driver vector.
    pub responses: Vec<Response>,
    /// The distribution terms (ADR 0147); neutral by default.
    pub dist: KindDist,
}

impl CoverKind {
    pub fn tier(&self) -> Tier {
        Tier { class: self.class, sub: self.sub_tier }
    }

    /// `cos(slope_max_k)`: a candidate with `slope_cos` below it is above the cutoff (so the cutoff needs no `acos`).
    pub fn cutoff_cos(&self) -> f64 {
        libm::cos(self.slope_max_k * (core::f64::consts::PI / 180.0))
    }

    /// The footprint reach of the kind: its footprint radius at its largest scale.
    pub fn reach_m(&self) -> f64 {
        self.footprint_m * self.dist.scale.hi.max(1.0)
    }
}

/// The Poisson moments of the ring outside footprints (ADR 0147 point 4): `q = Q`, `f` the footprint share `F`, `eq2`, `eq3` = `E[q^2]`, `E[q^3]`.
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

/// The expected density of one higher-ranked kind at a direction: `lambda = u / s^2`, `E[r]`, and `E[r^2] E_w[s^2]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HigherDensity {
    pub class: CoverClass,
    pub lambda: f64,
    pub er: f64,
    pub er2: f64,
}

/// [`RingMoments`] of Poisson higher tiers for the ring width `w`: the ring terms over the target classes (`targets`, [`CoverClass::bit`]) and the footprint share
/// over every higher kind given (ADR 0147 point 4, the spec's ring integrals).
pub fn ring_normaliser(higher: &[HigherDensity], width_m: f64, targets: u8) -> RingMoments {
    let pi = core::f64::consts::PI;
    let w = width_m;
    let (mut a1, mut a2, mut a3, mut a_fp) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for t in higher {
        if targets & t.class.bit() != 0 {
            a1 += t.lambda * pi * w * (t.er + w / 3.0);
            a2 += t.lambda * pi * w * (2.0 * t.er / 3.0 + w / 6.0);
            a3 += t.lambda * pi * w * (t.er / 2.0 + w / 10.0);
        }
        a_fp += t.lambda * pi * t.er2;
    }
    let p1 = libm::exp(-a1);
    let p2 = libm::exp(-(2.0 * a1 - a2));
    let p3 = libm::exp(-(3.0 * a1 - 3.0 * a2 + a3));
    RingMoments { q: 1.0 - p1, f: 1.0 - libm::exp(-a_fp), eq2: 1.0 - 2.0 * p1 + p2, eq3: 1.0 - 3.0 * p1 + 3.0 * p2 - p3 }
}

/// A body's cover kind table (ADR 0145 point 4): a body without one places no cover and never inherits another's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverKindTable {
    /// Sorted by id.
    pub kinds: Vec<CoverKind>,
    /// Per surface type (WDEF-012's index): kind id to suitability scale in `[0, MAX_REGION_KIND_SCALE]` (WDEF-021's pattern).
    pub rules: BTreeMap<usize, BTreeMap<u16, f64>>,
    /// The group masks (ADR 0147 point 3): `(name, parameters)`; a kind names one by its index.
    pub groups: Vec<(String, MaskParams)>,
}

fn bits(v: f64) -> u64 {
    if v == 0.0 {
        0.0f64.to_bits()
    } else {
        v.to_bits()
    }
}

fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

impl CoverKindTable {
    /// The table of a body without cover.
    pub fn barren() -> Self {
        Self::default()
    }

    pub fn is_barren(&self) -> bool {
        self.kinds.is_empty()
    }

    pub fn kind(&self, id: u16) -> Option<&CoverKind> {
        self.kinds.iter().find(|k| k.id == id)
    }

    /// The tiers of the table, highest rank first.
    pub fn tiers(&self) -> Vec<Tier> {
        let set: BTreeSet<Tier> = self.kinds.iter().map(CoverKind::tier).collect();
        set.into_iter().collect()
    }

    /// The kinds of `tier`, in id order.
    pub fn kinds_of(&self, tier: Tier) -> Vec<&CoverKind> {
        self.kinds.iter().filter(|k| k.tier() == tier).collect()
    }

    /// The spacing of `tier`'s stencil: the finest of its kinds' spacings (at least 0.1 m).
    pub fn tier_spacing_m(&self, tier: Tier) -> f64 {
        self.kinds_of(tier).iter().map(|k| k.spacing_m).fold(f64::INFINITY, f64::min).max(0.1)
    }

    /// Whether a tier ranks below another tier of the table: its kinds are suppressed inside the footprints of every higher tier (ADR 0147 point 5).
    pub fn is_suppressed(&self, tier: Tier) -> bool {
        self.kinds.iter().any(|k| k.tier() < tier)
    }

    /// The largest footprint reach among the kinds of every tier that ranks above `tier`, plus the widest affinity ring among the kinds of `tier`: how far a higher-ranked
    /// instance can matter to a candidate of `tier` (ADR 0147's support row).
    pub fn reach_above_m(&self, tier: Tier) -> f64 {
        let foot = self.kinds.iter().filter(|k| k.tier() < tier).map(CoverKind::reach_m).fold(0.0, f64::max);
        let ring = self.kinds_of(tier).iter().filter_map(|k| k.dist.affinity).map(|a| a.width_m).fold(0.0, f64::max);
        foot + ring
    }

    /// The mean coverage of a kind's mask (1 without a mask).
    pub fn phi_of(&self, k: &CoverKind) -> f64 {
        match &k.dist.mask {
            MaskSource::None => 1.0,
            MaskSource::Own(p) => p.phi,
            MaskSource::Group(i) => self.groups[*i].1.phi,
            MaskSource::ComplementTimesOwn { group, own } => (1.0 - self.groups[*group].1.phi) * own.phi,
        }
    }

    /// `E[m^j]` of a kind's mask, `j` = 0..3 (independent salts for a complement product: `E[(1 - m_g)^j] E[m_o^j]`).
    pub fn mask_moment_of(&self, k: &CoverKind, j: u32) -> f64 {
        match &k.dist.mask {
            MaskSource::None => 1.0,
            MaskSource::Own(p) => p.moment(j),
            MaskSource::Group(i) => self.groups[*i].1.moment(j),
            MaskSource::ComplementTimesOwn { group, own } => self.groups[*group].1.keep_moment(j) * own.moment(j),
        }
    }

    /// The mask mean seen by the kind's instances: `E[m c] / E[c] = (1 - g) phi + g E[m^2] / phi` (the scale's centre `c_m`).
    pub fn mask_centre_of(&self, k: &CoverKind) -> f64 {
        if matches!(k.dist.mask, MaskSource::None) {
            return 1.0;
        }
        let phi = self.phi_of(k);
        (1.0 - k.dist.g) * phi + k.dist.g * self.mask_moment_of(k, 2) / phi
    }

    /// Instance-weighted mean square of a kind's scale mark (clamp ignored; mask and ring terms taken independent): `1 + kj^2 / 3 + km^2 Var_c(m) + kq^2 Var_a(q)`.
    pub fn scale_sq_of(&self, k: &CoverKind, ring: Option<&RingMoments>) -> f64 {
        let s = &k.dist.scale;
        let var_m = if matches!(k.dist.mask, MaskSource::None) {
            0.0
        } else {
            let phi = self.phi_of(k);
            let ecm2 = (1.0 - k.dist.g) * self.mask_moment_of(k, 2) + k.dist.g * self.mask_moment_of(k, 3) / phi;
            let c = self.mask_centre_of(k);
            (ecm2 - c * c).max(0.0)
        };
        let var_q = match (ring, k.dist.affinity) {
            (Some(r), Some(a)) => {
                let c = r.centre(a.alpha);
                ((r.eq2 + a.alpha * r.eq3) / (1.0 + a.alpha * r.q) - c * c).max(0.0)
            }
            _ => 0.0,
        };
        1.0 + s.k_jitter * s.k_jitter / 3.0 + s.k_mask * s.k_mask * var_m + s.k_ring * s.k_ring * var_q
    }

    /// An upper bound of a kind's instance-weighted footprint mean square for the footprint-share refusal: the closed form where the weight is the mask factor alone (`exact`: a
    /// kind of the top tier without affinity), else `hi^2`; never above `hi^2`.
    pub fn scale_sq_bound(&self, k: &CoverKind, exact: bool) -> f64 {
        let s = &k.dist.scale;
        let hi2 = s.hi * s.hi;
        if !exact || k.dist.affinity.is_some() {
            return hi2;
        }
        let c = self.mask_centre_of(k);
        let m_low = if matches!(k.dist.mask, MaskSource::None) {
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

    /// The largest factor `c a` a kind can reach: `(1 - g + g / phi)(1 + alpha) / (1 - F_max)`; the last factor for a kind of a tier with a higher tier.
    pub fn peak_of(&self, k: &CoverKind, suppressed: bool) -> f64 {
        let c = if matches!(k.dist.mask, MaskSource::None) { 1.0 } else { 1.0 - k.dist.g + k.dist.g / self.phi_of(k) };
        let a = k.dist.affinity.map_or(1.0, |a| 1.0 + a.alpha);
        let f = if suppressed { 1.0 / (1.0 - F_MAX) } else { 1.0 };
        c * a * f
    }

    /// `M_tier` (ADR 0147 point 6): the largest peak among the tier's kinds, at least 1: the stencil holds this many times the spacing's candidates.
    pub fn m_tier(&self, tier: Tier) -> f64 {
        let suppressed = self.is_suppressed(tier);
        self.kinds_of(tier).iter().map(|k| self.peak_of(k, suppressed)).fold(1.0, f64::max)
    }

    /// Whether every kind of `tier` is neutral (no mask gain, no affinity) and no higher tier suppresses it: ADR 0145's placement, bit for bit.
    pub fn is_neutral_tier(&self, tier: Tier) -> bool {
        !self.is_suppressed(tier)
            && self.kinds_of(tier).iter().all(|k| (k.dist.g == 0.0 || matches!(k.dist.mask, MaskSource::None)) && k.dist.affinity.is_none())
    }

    /// The first fault of the table, if any; `materials` also checks that every compatibility names a material of it.
    pub fn refusal(&self, materials: Option<&SurfaceMaterialTable>) -> Option<String> {
        if self.kinds.len() > MAX_COVER_KINDS {
            return Some(format!("at most {MAX_COVER_KINDS} cover kinds are allowed, got {}", self.kinds.len()));
        }
        if self.groups.len() > MAX_MASK_GROUPS {
            return Some(format!("at most {MAX_MASK_GROUPS} mask groups are allowed, got {}", self.groups.len()));
        }
        let fin = |v: f64| v.is_finite();
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut prev = 0u16;
        for k in &self.kinds {
            if k.id == 0 || k.id <= prev {
                return Some(format!("kind '{}' (id {}): ids must be at least 1 and strictly increasing", k.name, k.id));
            }
            prev = k.id;
            ids.insert(k.id);
            if !valid_name(&k.name) {
                return Some(format!("kind id {}: the name '{}' is not lowercase ASCII, digits, '_' or '-'", k.id, k.name));
            }
            if !names.insert(k.name.as_str()) {
                return Some(format!("duplicate cover kind name '{}'", k.name));
            }
            if k.sub_tier >= MAX_SUB_TIERS {
                return Some(format!("kind '{}': sub_tier {} is at least {MAX_SUB_TIERS}", k.name, k.sub_tier));
            }
            if !(k.spacing_m.is_finite() && k.spacing_m > 0.0) {
                return Some(format!("kind '{}': spacing_m must be finite and above 0, got {}", k.name, k.spacing_m));
            }
            if !(k.footprint_m.is_finite() && (0.0..=MAX_FOOTPRINT_M).contains(&k.footprint_m)) {
                return Some(format!("kind '{}': footprint_m must be in [0, {MAX_FOOTPRINT_M}], got {}", k.name, k.footprint_m));
            }
            if !(k.slope_max_k.is_finite() && k.slope_max_k > 0.0 && k.slope_max_k <= 90.0) {
                return Some(format!("kind '{}': slope_max_k must be in (0, 90], got {}", k.name, k.slope_max_k));
            }
            if k.responses.len() > MAX_RESPONSES {
                return Some(format!("kind '{}': at most {MAX_RESPONSES} responses, got {}", k.name, k.responses.len()));
            }
            for (&m, &f) in &k.compat {
                if !(f.is_finite() && (0.0..=1.0).contains(&f)) {
                    return Some(format!("kind '{}': compat[{m}] must be in [0, 1], got {f}", k.name));
                }
                if materials.is_some_and(|t| t.name(m).is_none()) {
                    return Some(format!("kind '{}': compat names the unknown surface material {m}", k.name));
                }
            }
            for (i, r) in k.responses.iter().enumerate() {
                if r.channel >= DRIVER_CHANNELS.len() {
                    return Some(format!("kind '{}': response {i} channel {} is out of range", k.name, r.channel));
                }
                if !(r.breakup.is_finite() && r.breakup >= 0.0) {
                    return Some(format!("kind '{}': response {i} breakup must be finite and at least 0, got {}", k.name, r.breakup));
                }
                let [a, b, c, d] = r.at;
                let left = (a == f64::NEG_INFINITY && b == f64::NEG_INFINITY) || (a.is_finite() && b.is_finite());
                let right = (c == f64::INFINITY && d == f64::INFINITY) || (c.is_finite() && d.is_finite());
                if !(left && right && a <= b && b <= c && c <= d) {
                    return Some(format!("kind '{}': response {i} needs paired open ends and a <= b <= c <= d, got {:?}", k.name, r.at));
                }
            }
        }
        for (&st, scales) in &self.rules {
            if st >= SURFACE_TYPES.len() {
                return Some(format!("rule surface type {st} is out of range (0..{})", SURFACE_TYPES.len()));
            }
            for (&id, &s) in scales {
                if !ids.contains(&id) {
                    return Some(format!("rule for surface type {st} names the unknown kind {id}"));
                }
                if !(s.is_finite() && (0.0..=MAX_REGION_KIND_SCALE).contains(&s)) {
                    return Some(format!("rule for surface type {st} kind {id}: scale must be in [0, {MAX_REGION_KIND_SCALE}], got {s}"));
                }
            }
        }
        self.distribution_refusal(fin)
    }

    /// The distribution faults of ADR 0147 that do not depend on the body's radius: fields, masks, salts, targets, footprints and the summed footprint share.
    fn distribution_refusal(&self, fin: impl Fn(f64) -> bool) -> Option<String> {
        let mask_ok = |p: &MaskParams| -> Option<String> {
            if !(fin(p.phi) && p.phi > 0.0 && p.phi <= PHI_MAX)
                || !(fin(p.scale_m) && (MIN_MASK_SCALE_M..=MAX_MASK_SCALE_M).contains(&p.scale_m))
            {
                return Some(format!("mask {p:?}: phi outside (0, {PHI_MAX}] or scale outside [{MIN_MASK_SCALE_M}, {MAX_MASK_SCALE_M}] m"));
            }
            if p.salt > i64::MAX as u64 {
                return Some(format!("mask {p:?}: the salt is above {} (a file holds signed 64-bit integers)", i64::MAX));
            }
            if !(p.lambda().is_finite() && p.mu().is_finite()) {
                return Some(format!("mask {p:?}: the blob density is not finite"));
            }
            let t = p.cap_tail();
            if t.is_nan() || t > CAP_TAIL_MAX {
                return Some(format!("mask {p:?}: count-cap tail {t:e} above {CAP_TAIL_MAX:e}"));
            }
            None
        };
        let mut salts: Vec<u64> = Vec::new();
        let mut group_names = BTreeSet::new();
        for (name, p) in &self.groups {
            if !valid_name(name) || !group_names.insert(name.as_str()) {
                return Some(format!("mask group '{name}': the name is not lowercase ASCII, digits, '_' or '-', or is repeated"));
            }
            if let Some(why) = mask_ok(p) {
                return Some(format!("mask group '{name}': {why}"));
            }
            salts.push(p.salt);
        }
        for k in &self.kinds {
            let d = &k.dist;
            let at = |what: String| format!("kind '{}': {what}", k.name);
            if !(fin(d.g) && (0.0..=1.0).contains(&d.g)) {
                return Some(at(format!("g {} is outside [0, 1]", d.g)));
            }
            if let MaskSource::Own(p) | MaskSource::ComplementTimesOwn { own: p, .. } = &d.mask {
                if let Some(why) = mask_ok(p) {
                    return Some(at(why));
                }
                salts.push(p.salt);
            }
            if let MaskSource::Group(i) | MaskSource::ComplementTimesOwn { group: i, .. } = &d.mask {
                if *i >= self.groups.len() {
                    return Some(at(format!("the mask group {i} is not in the table")));
                }
            }
            if !matches!(d.mask, MaskSource::None) && d.g > 0.0 && self.phi_of(k) < PHI_MIN_EFFECTIVE {
                return Some(at(format!("the effective mask coverage {:.4} is below {PHI_MIN_EFFECTIVE}", self.phi_of(k))));
            }
            let sc = &d.scale;
            if ![sc.k_jitter, sc.k_mask, sc.k_ring, sc.lo, sc.hi].into_iter().all(&fin) || !(sc.lo <= 1.0 && sc.hi >= 1.0 && sc.lo > 0.0) {
                return Some(at(format!("scale marks {sc:?} are not finite with 0 < lo <= 1 <= hi")));
            }
            if k.footprint_m * sc.hi > MAX_FOOTPRINT_M {
                return Some(at(format!(
                    "the footprint reach {} m (footprint_m times the largest scale) is above {MAX_FOOTPRINT_M} m",
                    k.footprint_m * sc.hi
                )));
            }
            if let Some(a) = d.affinity {
                if a.width_m > MAX_FOOTPRINT_M {
                    return Some(at(format!(
                        "the affinity width {} m is above {MAX_FOOTPRINT_M} m (it bounds the point evaluation's reach)",
                        a.width_m
                    )));
                }
                if !(fin(a.alpha) && a.alpha >= 0.0 && fin(a.width_m) && a.width_m >= 0.0) || a.targets == 0 || a.targets & !7 != 0 {
                    return Some(at(format!(
                        "the affinity {a:?} needs a finite alpha and width of at least 0 and a non-empty set of classes"
                    )));
                }
                for t in CoverClass::ALL {
                    if a.targets & t.bit() != 0 && t.rank() >= k.class.rank() {
                        return Some(at(format!("the affinity target {} does not rank above {}", t.name(), k.class.name())));
                    }
                }
            }
        }
        let mut sorted = salts.clone();
        sorted.sort_unstable();
        if sorted.windows(2).any(|w| w[0] == w[1]) {
            return Some(format!("two masks of the table share a salt (salts {salts:?})"));
        }
        // The footprint share summed over every higher tier (ADR 0147 point 5): the top tier's kinds weigh by their mask factor alone, the others by `hi^2`.
        let tiers = self.tiers();
        let top = tiers.first().copied();
        for (i, t) in tiers.iter().enumerate() {
            if i == 0 {
                continue;
            }
            let mut sum = 0.0f64;
            for h in &tiers[..i] {
                let exact = Some(*h) == top;
                let a = self
                    .kinds_of(*h)
                    .iter()
                    .map(|k| core::f64::consts::PI * k.footprint_m * k.footprint_m * self.scale_sq_bound(k, exact))
                    .fold(0.0, f64::max);
                let s = self.tier_spacing_m(*h);
                sum += a / (s * s);
            }
            let f = 1.0 - libm::exp(-sum);
            if f.is_nan() || f > F_MAX {
                return Some(format!("the footprint share {f:.3} of the {i} higher tier(s) can exceed {F_MAX} over the tier {:?}", t));
            }
        }
        None
    }

    /// The canonical words of the table (an empty rule does not change them): every field of every kind, the distribution terms and the group masks.
    pub fn words(&self) -> Vec<u64> {
        let mut w = vec![u64::from(HASH_VERSION), self.kinds.len() as u64];
        for k in &self.kinds {
            w.extend([u64::from(k.id), k.class.tag(), u64::from(k.sub_tier), k.name.len() as u64]);
            w.extend(k.name.bytes().map(u64::from));
            w.extend([bits(k.spacing_m), bits(k.footprint_m), bits(k.slope_max_k), k.compat.len() as u64]);
            for (&m, &f) in &k.compat {
                w.extend([u64::from(m), bits(f)]);
            }
            w.push(k.responses.len() as u64);
            for r in &k.responses {
                w.push(r.channel as u64);
                w.extend(r.at.into_iter().map(bits));
                w.push(bits(r.breakup));
            }
        }
        let rules: Vec<_> = self.rules.iter().filter(|(_, s)| !s.is_empty()).collect();
        w.push(rules.len() as u64);
        for (&st, scales) in rules {
            w.extend([st as u64, scales.len() as u64]);
            for (&id, &s) in scales {
                w.extend([u64::from(id), bits(s)]);
            }
        }
        // The distribution terms (ADR 0147): the group masks, then per kind its terms.
        let mask_words = |p: &MaskParams| [bits(p.scale_m), bits(p.phi), p.salt];
        w.extend([0x6469_7374, self.groups.len() as u64]);
        for (name, p) in &self.groups {
            w.extend([name.len() as u64]);
            w.extend(name.bytes().map(u64::from));
            w.extend(mask_words(p));
        }
        for k in &self.kinds {
            let d = &k.dist;
            w.extend([u64::from(k.id), bits(d.g)]);
            match &d.mask {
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
            match d.affinity {
                None => w.push(0),
                Some(a) => w.extend([1, bits(a.alpha), bits(a.width_m), u64::from(a.targets)]),
            }
            let s = &d.scale;
            w.extend([bits(s.k_jitter), bits(s.k_mask), bits(s.k_ring), bits(s.lo), bits(s.hi)]);
        }
        w
    }

    /// The table's hash (ADR 0145 point 7(a): it enters a cell's key and every repro bundle).
    pub fn content_hash(&self) -> u64 {
        hash_u64s(TABLE_HASH_TAG, &self.words())
    }
}

impl CoverKindTable {
    /// The Earth preset of the cover kind table (ADR 0145 point 4, ADR 0147): boulders, scree and a grass clump on the Earth surface material preset, with the retuned
    /// distribution terms of SPIKE-168 (boulders on the rock-shrub group mask, scree on its own mask, grass on the complement of the group mask times its own mask with an
    /// affinity ring around rocks, scale marks on). A body that holds no table of its own places no cover; this is the table the schema step from 5 to 6 writes into a
    /// file's bodies and what a new Earth-like world starts from.
    pub fn earth() -> CoverKindTable {
        use crate::surface_material::channel_index;
        let ni = f64::NEG_INFINITY;
        let pi = f64::INFINITY;
        let resp = |channel: &str, at: [f64; 4], breakup: f64| Response {
            channel: channel_index(channel).expect("a driver channel"),
            at,
            breakup,
        };
        let dry = resp("liquid_depth_m", [ni, ni, 0.0, 0.05], 0.0);
        let cos = |d: f64| libm::cos(d.to_radians());
        let marks = ScaleMarks { k_jitter: 0.25, k_mask: 0.5, k_ring: 0.0, lo: 0.5, hi: 1.6 };
        let kind = |id: u16,
                    name: &str,
                    class: CoverClass,
                    spacing_m: f64,
                    footprint_m: f64,
                    slope_max_k: f64,
                    compat: &[(u16, f64)],
                    responses: Vec<Response>,
                    dist: KindDist| {
            CoverKind {
                id,
                name: name.into(),
                class,
                sub_tier: 0,
                spacing_m,
                footprint_m,
                slope_max_k,
                compat: compat.iter().copied().collect(),
                responses,
                dist,
            }
        };
        CoverKindTable {
            kinds: vec![
                kind(
                    1,
                    "boulder",
                    CoverClass::Rock,
                    6.0,
                    1.5,
                    45.0,
                    &[(1, 0.9), (2, 0.6), (3, 0.25), (4, 0.12), (5, 0.1)],
                    vec![dry],
                    KindDist { g: 0.8, mask: MaskSource::Group(0), affinity: None, scale: marks },
                ),
                kind(
                    2,
                    "scree",
                    CoverClass::Rock,
                    6.0,
                    0.5,
                    42.0,
                    &[(2, 1.0), (1, 0.8), (3, 0.2)],
                    vec![resp("slope_cos", [cos(42.0), cos(38.0), cos(33.0), cos(30.0)], 0.02), dry],
                    KindDist {
                        g: 0.9,
                        mask: MaskSource::Own(MaskParams { scale_m: 15.0, phi: 0.30, salt: 0x7363 }),
                        affinity: None,
                        scale: marks,
                    },
                ),
                kind(
                    3,
                    "grass_clump",
                    CoverClass::GroundCover,
                    1.0,
                    0.25,
                    35.0,
                    &[(4, 1.0), (10, 0.8), (3, 0.6), (5, 0.15), (2, 0.05)],
                    vec![resp("temperature_c", [-6.0, 0.0, 34.0, 42.0], 2.0), resp("precipitation_mm", [60.0, 200.0, pi, pi], 40.0), dry],
                    KindDist {
                        g: 0.55,
                        mask: MaskSource::ComplementTimesOwn { group: 0, own: MaskParams { scale_m: 6.0, phi: 0.40, salt: 0x6d67 } },
                        affinity: Some(Affinity { alpha: 1.5, width_m: 2.5, targets: CoverClass::Rock.bit() }),
                        scale: ScaleMarks { k_jitter: 0.25, k_mask: 0.3, k_ring: 0.4, lo: 0.5, hi: 1.6 },
                    },
                ),
            ],
            rules: BTreeMap::new(),
            groups: vec![("rock_shrub".into(), MaskParams { scale_m: 25.0, phi: 0.35, salt: 0x7273 })],
        }
    }
}
