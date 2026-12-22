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
use std::sync::OnceLock;

use planet_core::cube::face_to_direction;
use planet_core::hash::hash_u64s;
use planet_core::{TangentWarp, TileId, Vec3};
use planet_world_def::surface_material::SurfaceMaterialTable;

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
/// Rank-ordered blue-noise table size (points per unit square).
pub const BLUE_TABLE_SIZE: usize = 16_384;

const MASK_TAG: u64 = 0x6d61_736b;
const SCALE_TAG: u64 = 0x7363_616c;
const TABLE_TAG: u64 = 0x7462_6c65;
const BLUE_TAG: u64 = 0x626c_7565;
const CELL_HASH_TAG: u64 = 0x706c_6365;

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
/// its centre in the point's cell or one of its 26 neighbours (27 cells per evaluation).
#[derive(Clone, Debug)]
pub struct ClumpMask {
    pub params: MaskParams,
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

impl ClumpMask {
    pub fn new(params: MaskParams) -> Self {
        let l = params.scale_m;
        let (r_lo, r_hi) = (BLOB_R_LO * l, BLOB_R_HI * l);
        // E[r^3] for r uniform in [r_lo, r_hi]; bump volume 32 pi r^3 / 105.
        let e_r3 = (r_hi * r_hi * r_hi * r_hi - r_lo * r_lo * r_lo * r_lo) / (4.0 * (r_hi - r_lo));
        let e_v = 32.0 * core::f64::consts::PI * e_r3 / 105.0;
        let lambda = -libm::log(1.0 - params.phi) / e_v;
        let cell_m = r_hi;
        Self { params, cell_m, r_lo, r_hi, lambda, mu: lambda * cell_m * cell_m * cell_m }
    }

    /// `E[m^2] = 2 phi - 1 + exp(-lambda E[int (2K - K^2) dV])`, `int K dV = 32 pi r^3 / 105`, `int K^2 dV = 512 pi r^3 / 3465`.
    pub fn mean_sq(&self) -> f64 {
        let (lo, hi) = (self.r_lo, self.r_hi);
        let e_r3 = (hi * hi * hi * hi - lo * lo * lo * lo) / (4.0 * (hi - lo));
        let pi = core::f64::consts::PI;
        let a = e_r3 * (2.0 * 32.0 * pi / 105.0 - 512.0 * pi / 3465.0);
        2.0 * self.params.phi - 1.0 + libm::exp(-self.lambda * a)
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
        let u = unit(hash_u64s(salt, &[key[0], key[1], key[2], 0]));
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
                let h = |k: u64| unit(hash_u64s(salt, &[key[0], key[1], key[2], 1 + 4 * u64::from(j) + k]));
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

/// Affinity of a kind to the higher tier's footprints (the rock class here).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affinity {
    pub alpha: f64,
    pub width_m: f64,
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
    /// Suppressed inside higher-tier footprints (X2 D2 option B moved into the keep test, with the `1 / (1 - F)` normaliser).
    pub suppressed: bool,
    pub scale: ScaleMarks,
    /// Mean and mean square of the base footprint radius (for the higher tier's normaliser).
    pub foot_r_mean: f64,
    pub foot_r_sq: f64,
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
                    suppressed: false,
                    scale: ScaleMarks::NONE,
                    foot_r_mean: 0.0,
                    foot_r_sq: 0.0,
                })
                .collect(),
            groups: Vec::new(),
            stencil: Stencil::R2,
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

    /// `E[m^2]` of a kind's mask (independent salts for complement products).
    pub fn mean_sq_of(&self, k: &KindDist) -> f64 {
        match &k.mask {
            MaskSource::None => 1.0,
            MaskSource::Own(p) => ClumpMask::new(*p).mean_sq(),
            MaskSource::Group(i) => ClumpMask::new(self.groups[*i]).mean_sq(),
            MaskSource::ComplementTimesOwn { group, own } => {
                let g = ClumpMask::new(self.groups[*group]);
                (1.0 - 2.0 * g.params.phi + g.mean_sq()) * ClumpMask::new(*own).mean_sq()
            }
        }
    }

    /// The mask mean seen by the kind's instances: `E[m c] / E[c] = (1 - g) phi + g E[m^2] / phi` (the scale's centre).
    pub fn mask_centre_of(&self, k: &KindDist) -> f64 {
        if matches!(k.mask, MaskSource::None) {
            return 1.0;
        }
        let phi = self.phi_of(k);
        (1.0 - k.g) * phi + k.g * self.mean_sq_of(k) / phi
    }

    /// Mean square of a kind's scale mark over its instances (jitter and mask terms; the mask variance taken unweighted).
    pub fn scale_sq_of(&self, k: &KindDist) -> f64 {
        let s = &k.scale;
        let var_m = if matches!(k.mask, MaskSource::None) { 0.0 } else { (self.mean_sq_of(k) - self.phi_of(k) * self.phi_of(k)).max(0.0) };
        1.0 + s.k_jitter * s.k_jitter / 3.0 + s.k_mask * s.k_mask * var_m
    }

    /// Largest factor `c a` a kind can reach: `(1 - g + g / phi)(1 + alpha) / (1 - F_max)` (suppressed kinds).
    pub fn peak_of(&self, k: &KindDist) -> f64 {
        let c = if matches!(k.mask, MaskSource::None) { 1.0 } else { 1.0 - k.g + k.g / self.phi_of(k) };
        let a = k.affinity.map_or(1.0, |a| 1.0 + a.alpha);
        let f = if k.suppressed { 1.0 / (1.0 - F_MAX) } else { 1.0 };
        c * a * f
    }

    /// `M_tier`: the largest peak among the tier's kinds, at least 1 (the stencil's candidate multiplier).
    pub fn m_tier(&self, class_kinds: &[&CoverKind]) -> f64 {
        class_kinds.iter().filter_map(|k| self.kind(k.id)).map(|k| self.peak_of(k)).fold(1.0, f64::max)
    }

    pub fn is_neutral_for(&self, class_kinds: &[&CoverKind]) -> bool {
        self.stencil == Stencil::R2
            && class_kinds.iter().all(|k| {
                self.kind(k.id).is_none_or(|d| (d.g == 0.0 || matches!(d.mask, MaskSource::None)) && d.affinity.is_none() && !d.suppressed)
            })
    }
}

/// Evaluated masks for one placement call (memoised per mask).
pub struct MaskSet {
    own: HashMap<u16, (ClumpMask, HashMap<(i64, i64, i64), Vec<Blob>>)>,
    groups: Vec<(ClumpMask, HashMap<(i64, i64, i64), Vec<Blob>>)>,
}

impl MaskSet {
    pub fn new(dist: &DistTable) -> Self {
        let mut own = HashMap::new();
        for k in &dist.kinds {
            match &k.mask {
                MaskSource::Own(p) | MaskSource::ComplementTimesOwn { own: p, .. } => {
                    own.insert(k.kind_id, (ClumpMask::new(*p), HashMap::new()));
                }
                _ => {}
            }
        }
        let groups = dist.groups.iter().map(|p| (ClumpMask::new(*p), HashMap::new())).collect();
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

/// One higher-tier instance as the ring sees it: planet-fixed position (`R d`, metres) and footprint radius.
#[derive(Clone, Copy, Debug)]
pub struct Footprint {
    pub p: Vec3,
    pub r: f64,
}

/// Point evaluation of the higher tier near a direction: inside a footprint, ring value `q`, and the normaliser terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingRead {
    pub inside: bool,
    pub q: f64,
    pub big_q: f64,
    pub f: f64,
}

/// Expected ring share `Q = 1 - exp(-sum lambda pi w (E[r] + w / 3))` and footprint share
/// `F = 1 - exp(-sum lambda pi E[r^2])` of a Poisson higher tier (`lambda`, `E[r]`, `E[r^2]` per kind).
pub fn ring_normaliser(tiers: &[(f64, f64, f64)], width_m: f64) -> (f64, f64) {
    let pi = core::f64::consts::PI;
    let (mut a_ring, mut a_fp) = (0.0f64, 0.0f64);
    for &(lambda, er, er2) in tiers {
        a_ring += lambda * pi * width_m * (er + width_m / 3.0);
        a_fp += lambda * pi * er2;
    }
    (1.0 - libm::exp(-a_ring), 1.0 - libm::exp(-a_fp))
}

/// Higher-tier footprints with a bucket index (3D cells of `bucket_m`), plus the tier's expected density.
pub struct HigherTier<'a> {
    pub items: Vec<Footprint>,
    bucket_m: f64,
    map: HashMap<(i64, i64, i64), Vec<usize>>,
    /// Per direction: `(lambda, E[r], E[r^2])` per higher-tier kind from its suitability (ADR 0145 r3 F4: the read set names it).
    pub density: &'a (dyn Fn(Vec3) -> Vec<(f64, f64, f64)> + Sync),
    pub radius_m: f64,
}

impl<'a> HigherTier<'a> {
    pub fn new(items: Vec<Footprint>, bucket_m: f64, radius_m: f64, density: &'a (dyn Fn(Vec3) -> Vec<(f64, f64, f64)> + Sync)) -> Self {
        let mut map: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        for (i, f) in items.iter().enumerate() {
            let k = (
                libm::floor(f.p.x / bucket_m) as i64,
                libm::floor(f.p.y / bucket_m) as i64,
                libm::floor(f.p.z / bucket_m) as i64,
            );
            map.entry(k).or_default().push(i);
        }
        // Buckets hold indices in item order; item order is the caller's canonical order (cell id, then rank).
        Self { items, bucket_m, map, density, radius_m }
    }

    /// Ring read at `dir` for width `w`: footprints within `r + w` in canonical index order.
    pub fn read(&self, dir: Vec3, width_m: f64) -> RingRead {
        let p = dir * self.radius_m;
        let reach = width_m + 4.0;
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
            } else if width_m > 0.0 && d < f.r + width_m {
                keep *= (d - f.r) / width_m;
            }
        }
        let tiers = (self.density)(dir);
        let (big_q, f) = ring_normaliser(&tiers, width_m);
        RingRead { inside, q: 1.0 - keep, big_q, f }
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

/// The rank-ordered toroidal blue-noise table: `BLUE_TABLE_SIZE` points in `[0, 1)^2`; every prefix is a blue-noise set.
/// Generator: 4x random points (integer hash), weighted sample elimination to the size, then progressive halvings (each
/// stage's eliminated points take the upper ranks in reverse elimination order). Deterministic; computed once.
pub fn blue_table() -> &'static [(f64, f64)] {
    static T: OnceLock<Vec<(f64, f64)>> = OnceLock::new();
    T.get_or_init(|| {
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
    })
}

/// The table stencil in a cell: hashed toroidal offset and one of the 8 square symmetries.
pub fn table_stencil_uv(cell: TileId, class: CoverClass, seed: u64, index: usize) -> (f64, f64) {
    let t = blue_table();
    let h = hash_u64s(TABLE_TAG, &[seed, cell.raw(), class_tag(class)]);
    let ox = unit(hash_u64s(TABLE_TAG, &[seed, cell.raw(), class_tag(class), 1]));
    let oy = unit(hash_u64s(TABLE_TAG, &[seed, cell.raw(), class_tag(class), 2]));
    let (mut u, mut v) = t[index % t.len()];
    u += ox;
    v += oy;
    u -= libm::floor(u);
    v -= libm::floor(v);
    if (h >> 2) & 1 == 1 {
        core::mem::swap(&mut u, &mut v);
    }
    match h & 3 {
        0 => (u, v),
        1 => (1.0 - v, u),
        2 => (1.0 - u, 1.0 - v),
        _ => (v, 1.0 - u),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------
// Placement
// ---------------------------------------------------------------------------------------------------------------------------

/// Per-instance distribution marks (index-aligned with the result's instances).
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
    let neutral = dist.is_neutral_for(&class_kinds);
    let kd: Vec<Option<&KindDist>> = class_kinds.iter().map(|k| dist.kind(k.id)).collect();
    let peaks: Vec<f64> = kd.iter().map(|d| d.map_or(1.0, |d| dist.peak_of(d))).collect();
    let phis: Vec<f64> = kd.iter().map(|d| d.map_or(1.0, |d| dist.phi_of(d))).collect();
    let centres: Vec<f64> = kd.iter().map(|d| d.map_or(1.0, |d| dist.mask_centre_of(d))).collect();
    let m_tier = if neutral { 1.0 } else { dist.m_tier(&class_kinds) };

    let class_spacing_m = class_kinds.iter().map(|k| k.spacing_m).fold(f64::INFINITY, f64::min).max(0.1);
    // F3: the stencil holds M_tier times the spacing's candidates (M_tier = 1: ADR 0145 point 3's N).
    let raw_count = libm::round(m_tier * (area_m2 / (class_spacing_m * class_spacing_m))).max(0.0);
    let candidate_count = (raw_count as usize).min(MAX_CELL_CANDIDATES);
    if candidate_count == 0 {
        return (PlacementCellResult { cell, class, area_m2, candidate_count: 0, cell_anchor_m, instances: Vec::new() }, Vec::new());
    }
    let lattice = CellDensityLattice::build(cell, class, mat_table, cover_table, sample_drivers);
    let mut masks = MaskSet::new(dist);
    let mut instances = Vec::new();
    let mut marks = Vec::new();

    for i in 0..candidate_count {
        let rank_i = (i as f64 + 0.5) / candidate_count as f64;
        let (u, v) = match dist.stencil {
            Stencil::R2 => progressive_stencil_uv(cell, class, seed, i),
            Stencil::BlueTable => table_stencil_uv(cell, class, seed, i),
        };
        let s = s0 + (s1 - s0) * u;
        let t = t0 + (t1 - t0) * v;
        let dir = face_to_direction(&TangentWarp, face, s, t);

        let liq = sample_liquid_depth(dir);
        if !liq.is_finite() || liq > 0.0 {
            continue;
        }

        let mut weights = lattice.sample_uv(u, v);
        let mut mark = DistMark { mask: 1.0, ring_q: 0.0, scale: 1.0 };
        let mut ring: Option<(f64, RingRead)> = None;
        if !neutral {
            // Cheap bound first: S' <= sum u_k peak_k.
            let bound: f64 = weights.iter().zip(peaks.iter()).map(|(w, p)| w * p).sum();
            if rank_i * m_tier >= bound {
                continue;
            }
            let p_m = dir * radius_m;
            for (k, w) in weights.iter_mut().enumerate() {
                let Some(d) = kd[k] else { continue };
                if *w <= 0.0 {
                    continue;
                }
                let mut f = 1.0;
                if d.g != 0.0 && !matches!(d.mask, MaskSource::None) {
                    let m = masks.value(d, p_m);
                    mark.mask = m;
                    f = 1.0 - d.g + d.g * m / phis[k];
                }
                if d.affinity.is_some() || d.suppressed {
                    let width = d.affinity.map_or(0.0, |a| a.width_m);
                    let rr = match (ring, higher) {
                        (Some((w0, r)), _) if w0 == width => r,
                        (_, Some(h)) => h.read(dir, width),
                        (_, None) => RingRead { inside: false, q: 0.0, big_q: 0.0, f: 0.0 },
                    };
                    ring = Some((width, rr));
                    mark.ring_q = rr.q;
                    let fc = if d.suppressed { rr.f.min(F_MAX) } else { 0.0 };
                    let alpha = d.affinity.map_or(0.0, |a| a.alpha);
                    f *= if d.suppressed && rr.inside { 0.0 } else { (1.0 + alpha * rr.q) / ((1.0 + alpha * rr.big_q) * (1.0 - fc)) };
                }
                *w *= f;
            }
        }
        let pre_sum: f64 = weights.iter().sum();
        if rank_i * m_tier >= pre_sum {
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

        // Scale mark: own salt; centred terms of jitter, the chosen kind's mask and ring.
        if let Some(d) = kd[ck] {
            if d.scale != ScaleMarks::NONE {
                let p_m = dir * radius_m;
                let m = if matches!(d.mask, MaskSource::None) { centres[ck] } else { masks.value(d, p_m) };
                mark.mask = m;
                let h = unit(hash_u64s(SCALE_TAG, &[seed, cell.raw(), class_tag(class), i as u64]));
                let rr = ring.map_or(RingRead { inside: false, q: 0.0, big_q: 0.0, f: 0.0 }, |(_, r)| r);
                let sc = &d.scale;
                mark.scale = (1.0 + sc.k_jitter * (2.0 * h - 1.0) + sc.k_mask * (m - centres[ck]) + sc.k_ring * (rr.q - rr.big_q)).clamp(sc.lo, sc.hi);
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
/// 2.5 m; suppressed in rock footprints). Scale marks on. Stencil: the blue-noise table.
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
                suppressed: false,
                scale: ScaleMarks { k_jitter: 0.25, k_mask: 0.5, k_ring: 0.0, lo: 0.5, hi: 1.6 },
                foot_r_mean: 1.5,
                foot_r_sq: (2.2 * 2.2 * 2.2 - 0.8 * 0.8 * 0.8) / (3.0 * 1.4),
            },
            KindDist {
                kind_id: SCREE,
                g: 0.7,
                mask: MaskSource::Own(MaskParams { scale_m: 15.0, phi: 0.40, salt: 0x7363 }),
                affinity: None,
                suppressed: false,
                scale: ScaleMarks { k_jitter: 0.25, k_mask: 0.5, k_ring: 0.0, lo: 0.5, hi: 1.6 },
                foot_r_mean: 0.55,
                foot_r_sq: (0.8 * 0.8 * 0.8 - 0.3 * 0.3 * 0.3) / (3.0 * 0.5),
            },
            KindDist {
                kind_id: GRASS,
                g: 0.2,
                mask: MaskSource::ComplementTimesOwn { group: GROUP_ROCK_SHRUB, own: MaskParams { scale_m: 6.0, phi: 0.60, salt: 0x6d67 } },
                affinity: Some(Affinity { alpha: 1.5, width_m: 2.5 }),
                suppressed: true,
                scale: ScaleMarks { k_jitter: 0.25, k_mask: 0.3, k_ring: 0.4, lo: 0.5, hi: 1.6 },
                foot_r_mean: 0.25,
                foot_r_sq: 0.0625,
            },
        ],
        stencil: Stencil::BlueTable,
    }
}

/// Mean square of a scale mark's jitter-only part (`1 + kj^2 / 3`): the footprint-area factor the higher tier's normaliser
/// uses for `E[(r s)^2]` (mask and ring terms of the scale are left out: an omission bounded in the record).
pub fn scale_sq_mean(s: &ScaleMarks) -> f64 {
    1.0 + s.k_jitter * s.k_jitter / 3.0
}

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

/// The higher tier's expected density at `dir` per kind, `(lambda, E[r], E[r^2])`, from its suitability `u_k` (lattice value at
/// `dir`) and stencil spacing. `local`: each `u_k` times the kind's own mask factor `c_k(dir)` (its clump mask is pure, no world
/// read), so the ring normaliser follows the higher tier's clumps; otherwise the regional mean (the proposal's literal form).
pub fn higher_density_at(dist: &DistTable, kinds_u: &[(u16, f64)], spacing_m: f64, dir: Vec3, radius_m: f64, local: bool) -> Vec<(f64, f64, f64)> {
    kinds_u
        .iter()
        .filter_map(|&(id, u)| {
            let d = dist.kind(id)?;
            let mut c = 1.0;
            if local && d.g != 0.0 && !matches!(d.mask, MaskSource::None) {
                let p = dir * radius_m;
                let m = match &d.mask {
                    MaskSource::None => 1.0,
                    MaskSource::Own(mp) => ClumpMask::new(*mp).eval(p),
                    MaskSource::Group(i) => ClumpMask::new(dist.groups[*i]).eval(p),
                    MaskSource::ComplementTimesOwn { group, own } => {
                        (1.0 - ClumpMask::new(dist.groups[*group]).eval(p)) * ClumpMask::new(*own).eval(p)
                    }
                };
                c = 1.0 - d.g + d.g * m / dist.phi_of(d);
            }
            Some((u * c / (spacing_m * spacing_m), d.foot_r_mean, d.foot_r_sq * dist.scale_sq_of(d)))
        })
        .collect()
}
