//! `place(cell)`: the cover placement field (ADR 0145, ADR 0147): one pure CPU function, f64 and `libm`, bit-exact on any thread count and partitioning (CON-14, CON-30).
//!
//! A placement cell is a planet-fixed quadtree tile at one level per tier (never a LOD tile). A tier's stencil (the committed blue-noise table) gives `M_tier` times an
//! equal-area count of candidates; a candidate is kept iff its rank is below `S' / M_tier`, `S'` the density at its exact direction (the cell's shared-border lattice times
//! the distribution factors of ADR 0147, the exact liquid and slope gates), no higher-ranked instance's footprint holds it (point-evaluated, never read from built cells)
//! and the rank-dependent border rule does not drop it. Ported from the X2 spike (`spike/instancing-patch`) and the SPIKE-168 prototype (`spike/cover-distribution`); the
//! suitability reads GEN-221's slope in one place ([`CoverInputs::slope_cos`]), the candidate cutoff reads the height (ADR 0145 point 5, option (d)).

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::hash::hash_u64s;
use planet_core::{Face, TileId, Vec3};
use planet_world_def::surface_material::{SurfaceMaterialTable, BREAKUP_CHANNEL};
use planet_world_def::{BodyId, WorldDefinition};

use super::blue::{TableMap, BLUE_TABLE_HASH, BLUE_TABLE_SIZE};
use super::kinds::{
    ring_normaliser, CoverClass, CoverKind, CoverKindTable, HigherDensity, MaskSource, RingMoments, ScaleMarks, Tier, F_MAX,
};
use super::mask::MaskSet;
use crate::surface_material::{driver_vector, material_weights, slope_cos_at, trapezoid, MaterialSources};

/// The version of the placement function: it folds into a cell's key (ADR 0145 point 7).
pub const PLACE_VERSION: u32 = 2;
/// The implementation id of the placement function (ADR 0145 point 7).
pub const IMPLEMENTATION_ID: &str = "cover-place-v2";
/// Lattice intervals per cell side: `(LATTICE_INTERVALS + 1)^2` shared-border sample directions.
pub const LATTICE_INTERVALS: usize = 8;
/// The most candidates one cell holds (a guard; the presets stay far below it). It equals the size of the stencil table ([`BLUE_TABLE_SIZE`]).
pub const MAX_CELL_CANDIDATES: usize = BLUE_TABLE_SIZE;
/// The border rule's factor `beta` (ADR 0147 point 8): candidate `i` is dropped iff a neighbour cell's stencil point of lower rank lies within `beta` times the packing radius of
/// the first `i + 1` points.
pub const BORDER_BETA: f64 = 0.6;
/// The margin of the border rule's edge pre-test (the spec: 1.1).
const BORDER_MARGIN: f64 = 1.1;
/// The baseline in metres of the candidate slope cutoff (ADR 0145 point 5, option (d)): the slope of the authoritative height over a central difference of 2 x this, radius-independent.
pub const CUTOFF_BASELINE_M: f64 = 1.5;

const CELL_TAG: u64 = 0x706c_6365;
const PICK_TAG: u64 = 0x7069_636b;
const YAW_TAG: u64 = 0x7961_7700;
const SCALE_TAG: u64 = 0x7363_616c;

/// What `place` reads of a world (GEN-221's reads and the height field), every read of a direction, never of a tile.
pub trait CoverInputs: Sync {
    /// GEN-221's driver vector at `d` and the surface type of the region that holds it. Channel 0 is replaced by [`CoverInputs::slope_cos`].
    fn drivers(&self, d: Vec3) -> Result<([f64; 11], Option<usize>), String>;
    /// The height of the authoritative surface above the datum at `d`, metres.
    fn height_m(&self, d: Vec3) -> Result<f64, String>;
    /// The depth of liquid over `d` in metres, lake-aware; 0 on dry ground (an exact read at the candidate's direction).
    fn liquid_depth_m(&self, d: Vec3) -> Result<f64, String>;
    /// THE slope read of the suitability: the cosine of the slope at `d` that is the slope driver (channel 0) of the lattice nodes, and nowhere else (ADR 0145
    /// point 5, option (d)): the candidate cutoff reads the height, not this. [`Gen221Inputs`] gives GEN-221's channel 0.
    fn slope_cos(&self, d: Vec3) -> Result<f64, String>;
}

/// The world reads of GEN-221 for one body: the production [`CoverInputs`].
pub struct Gen221Inputs<'a> {
    def: &'a WorldDefinition,
    body: BodyId,
    sources: MaterialSources<'a>,
    radius_m: f64,
    sea_level_m: f64,
}

impl<'a> Gen221Inputs<'a> {
    pub fn new(def: &'a WorldDefinition, body: BodyId, sources: MaterialSources<'a>) -> Result<Self, String> {
        let radius_m = def.body_radius(body).map_err(|e| e.to_string())?;
        let sea_level_m = def.sea(body).map_err(|e| e.to_string())?.level_m;
        Ok(Self { def, body, sources, radius_m, sea_level_m })
    }

    pub fn radius_m(&self) -> f64 {
        self.radius_m
    }
}

impl CoverInputs for Gen221Inputs<'_> {
    fn drivers(&self, d: Vec3) -> Result<([f64; 11], Option<usize>), String> {
        let v = driver_vector(&self.sources, self.radius_m, self.sea_level_m, d)?;
        let st = self.def.region_surface_type_at(self.body, d).map_err(|e| e.to_string())?;
        Ok((v, st))
    }
    fn height_m(&self, d: Vec3) -> Result<f64, String> {
        Ok(self.sources.field.height(d))
    }
    fn liquid_depth_m(&self, d: Vec3) -> Result<f64, String> {
        self.sources.liquid.depth_m(d, self.sources.field.height(d))
    }
    fn slope_cos(&self, d: Vec3) -> Result<f64, String> {
        Ok(slope_cos_at(self.sources.field, self.radius_m, d))
    }
}

/// The parameters of a placement: the body's radius and seed, its surface material table and its kind table.
#[derive(Clone, Copy)]
pub struct CoverParams<'a> {
    pub radius_m: f64,
    pub seed: u64,
    pub materials: &'a SurfaceMaterialTable,
    pub table: &'a CoverKindTable,
}

/// The level of the placement cells of `tier` on a body of `radius_m` (ADR 0145 point 2): the level whose edge is nearest the class's target edge.
pub fn placement_level_for_edge(radius_m: f64, target_edge_m: f64) -> u8 {
    if !(radius_m.is_finite() && radius_m > 0.0 && target_edge_m.is_finite() && target_edge_m > 0.0) {
        return 0;
    }
    let face_arc_m = core::f64::consts::FRAC_PI_2 * radius_m;
    let level = libm::round(libm::log2((face_arc_m / target_edge_m).max(1.0)));
    level.clamp(0.0, f64::from(planet_core::tile::MAX_LEVEL)) as u8
}

/// The level of `tier`'s placement cells.
pub fn tier_level(radius_m: f64, tier: Tier) -> u8 {
    placement_level_for_edge(radius_m, tier.class.target_cell_edge_m())
}

/// The face and `(s0, s1, t0, t1)` bounds of a placement cell.
pub fn cell_face_bounds(cell: TileId) -> (Face, f64, f64, f64, f64) {
    let (s0, s1, t0, t1) = cell.bounds();
    (cell.face(), s0, s1, t0, t1)
}

fn triangle_solid_angle(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    // `b` and `c` relative to `a` before the cross: the same value as `a . (b x c)` without cancellation at fine levels.
    let num = a.dot((b - a).cross(c - a)).abs();
    let den = 1.0 + a.dot(b) + b.dot(c) + c.dot(a);
    2.0 * libm::atan2(num, den.max(1e-15))
}

/// The true spherical area of `cell` on a body of `radius_m` in square metres (f64, 4 x 4 sub-quads).
pub fn cell_spherical_area_m2(cell: TileId, radius_m: f64) -> f64 {
    if !(radius_m.is_finite() && radius_m > 0.0) {
        return 0.0;
    }
    let (face, s0, s1, t0, t1) = cell_face_bounds(cell);
    const SUB: usize = 4;
    let lerp = |a: f64, b: f64, k: usize| a + (b - a) * (k as f64 / SUB as f64);
    let mut solid = 0.0f64;
    for iy in 0..SUB {
        let (ta, tb) = (lerp(t0, t1, iy), lerp(t0, t1, iy + 1));
        for ix in 0..SUB {
            let (sa, sb) = (lerp(s0, s1, ix), lerp(s0, s1, ix + 1));
            let p00 = face_to_direction(&TangentWarp, face, sa, ta);
            let p10 = face_to_direction(&TangentWarp, face, sb, ta);
            let p11 = face_to_direction(&TangentWarp, face, sb, tb);
            let p01 = face_to_direction(&TangentWarp, face, sa, tb);
            solid += triangle_solid_angle(p00, p10, p11) + triangle_solid_angle(p00, p11, p01);
        }
    }
    solid * radius_m * radius_m
}

/// The distance-thinning predicate shared by the CPU reference and WGSL (ADR 0145 point 9): keeps an instance whose quantised rank is strictly below `keep`.
pub fn thin_keep(thin_rank_u16: u16, keep_fraction: f32) -> bool {
    if !keep_fraction.is_finite() || keep_fraction <= 0.0 {
        return false;
    }
    if keep_fraction >= 1.0 {
        return true;
    }
    (f32::from(thin_rank_u16) + 0.5) / 65_536.0 < keep_fraction
}

fn unit(h: u64) -> f64 {
    ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

/// The tier's stencil: point `index` in the cell's unit square, the committed blue-noise table mapped by a cell-hashed toroidal offset and one of 8 square symmetries
/// (ADR 0147 point 8). Every prefix of the points is a blue-noise set; the index is the rank order.
pub fn stencil_uv(cell: TileId, tier: Tier, seed: u64, index: usize) -> (f64, f64) {
    TableMap::new(cell, tier, seed).uv(index)
}

/// One placed instance (ADR 0145 points 2, 3, 9).
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedInstance {
    pub kind_id: u16,
    pub tier: Tier,
    pub dir: Vec3,
    pub height_m: f64,
    /// The cosine of the physical slope at `dir` (the cutoff's read).
    pub slope_cos: f64,
    /// The unit normal of the authoritative surface at `dir` over the same baseline (the base blend and the orientation of the instance).
    pub normal: Vec3,
    /// The kind's footprint radius in metres.
    pub footprint_m: f64,
    /// The scale mark of the instance (ADR 0147 point 7): `footprint_m` is the kind's base footprint times it.
    pub scale: f64,
    /// The chosen kind's clump mask value at the instance (1 without a mask) and its ring value (0 without an affinity): the marks' inputs.
    pub mask_value: f64,
    pub ring_q: f64,
    /// The offset from the cell anchor `centre_dir * (R + h)` in f32 metres (CON-11).
    pub cell_local_offset_m: [f32; 3],
    pub yaw_rad: f32,
    /// `rank / S` in `[0, 1)`: distance thinning keeps the instances whose rank is below the keep fraction.
    pub thin_rank: f64,
    pub thin_rank_u16: u16,
}

/// The output of one placement cell.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedCell {
    pub cell: TileId,
    pub tier: Tier,
    pub area_m2: f64,
    pub candidate_count: usize,
    pub anchor_m: Vec3,
    pub instances: Vec<PlacedInstance>,
}

/// The density of one tier at a direction (ADR 0145 point 10): the same f64 function `place` keeps a candidate by.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverDensity {
    pub tier: Tier,
    /// `(kind id, u_k c_k a_k)` after the distribution factors, the liquid and slope gates and the suppression, in id order.
    pub kinds: Vec<(u16, f64)>,
    /// `min(sum of the kinds, M_tier)`: the expected kept instances per square of the tier's spacing; a candidate of rank below `total / m_tier` is kept.
    pub total: f64,
    /// The tier's candidate multiplier `M_tier` (ADR 0147 point 6).
    pub m_tier: f64,
}

/// The bit pattern of placed instances, for exact comparisons (CON-14).
pub fn instance_bits(v: &[PlacedInstance]) -> Vec<u64> {
    let mut out = Vec::with_capacity(v.len() * 16);
    for i in v {
        out.extend([
            u64::from(i.kind_id),
            u64::from(i.tier.sub),
            i.dir.x.to_bits(),
            i.dir.y.to_bits(),
            i.dir.z.to_bits(),
            i.height_m.to_bits(),
            i.slope_cos.to_bits(),
            i.thin_rank.to_bits(),
            u64::from(i.cell_local_offset_m[0].to_bits()),
            u64::from(i.cell_local_offset_m[1].to_bits()),
            u64::from(i.cell_local_offset_m[2].to_bits()),
            u64::from(i.yaw_rad.to_bits()),
            i.scale.to_bits(),
            i.footprint_m.to_bits(),
            i.mask_value.to_bits(),
            i.ring_q.to_bits(),
        ]);
    }
    out
}

/// The directions and ranks of a tier's stencil in one cell.
type Stencil = Rc<Vec<(Vec3, f64)>>;

struct CellInfo {
    face: Face,
    s0: f64,
    s1: f64,
    t0: f64,
    t1: f64,
    centre: Vec3,
    area_m2: f64,
    edge_m: f64,
    /// The largest chord from the centre to a corner, metres.
    bound_m: f64,
    n: usize,
    /// The count the area and spacing give is above `MAX_CELL_CANDIDATES`: the cell is refused.
    capped: bool,
    spacing_m: f64,
    /// The unit normals of the four planes through the body's centre and the cell's edges (the border rule's edge distance).
    planes: [Vec3; 4],
}

struct Lattice {
    kind_ids: Vec<u16>,
    nodes: Vec<Vec<f64>>,
}

impl Lattice {
    fn sample(&self, u: f64, v: f64) -> Vec<f64> {
        let stride = LATTICE_INTERVALS + 1;
        let (fx, fy) = (u.clamp(0.0, 1.0) * LATTICE_INTERVALS as f64, v.clamp(0.0, 1.0) * LATTICE_INTERVALS as f64);
        let ix = (libm::floor(fx) as usize).min(LATTICE_INTERVALS - 1);
        let iy = (libm::floor(fy) as usize).min(LATTICE_INTERVALS - 1);
        let (tx, ty) = ((fx - ix as f64).clamp(0.0, 1.0), (fy - iy as f64).clamp(0.0, 1.0));
        let (n00, n10) = (&self.nodes[iy * stride + ix], &self.nodes[iy * stride + ix + 1]);
        let (n01, n11) = (&self.nodes[(iy + 1) * stride + ix], &self.nodes[(iy + 1) * stride + ix + 1]);
        (0..self.kind_ids.len())
            .map(|k| {
                let a = n00[k] * (1.0 - tx) + n10[k] * tx;
                let b = n01[k] * (1.0 - tx) + n11[k] * tx;
                (a * (1.0 - ty) + b * ty).clamp(0.0, 1.0)
            })
            .collect()
    }
}

/// A disc on the sphere: where candidates are wanted.
#[derive(Clone, Copy)]
struct Region {
    centre: Vec3,
    radius_m: f64,
}

impl Region {
    fn grow(self, by_m: f64) -> Self {
        Self { centre: self.centre, radius_m: self.radius_m + by_m * (1.0 + 1e-9) + if by_m > 0.0 { 1e-6 } else { 0.0 } }
    }
}

/// The higher-ranked instances of a region with a 3D bucket index: the suppression and the affinity ring read them (ADR 0147 points 4, 5).
struct HigherSet {
    items: Vec<PlacedInstance>,
    bucket_m: f64,
    map: HashMap<(i64, i64, i64), Vec<usize>>,
    radius_m: f64,
    max_foot_m: f64,
}

impl HigherSet {
    fn new(items: Vec<PlacedInstance>, radius_m: f64, bucket_m: f64) -> Self {
        let bucket_m = bucket_m.max(2.0);
        let mut map: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        let mut max_foot_m = 0.0f64;
        for (i, f) in items.iter().enumerate() {
            let p = f.dir * radius_m;
            let k = (libm::floor(p.x / bucket_m) as i64, libm::floor(p.y / bucket_m) as i64, libm::floor(p.z / bucket_m) as i64);
            map.entry(k).or_default().push(i);
            max_foot_m = max_foot_m.max(f.footprint_m);
        }
        Self { items, bucket_m, map, radius_m, max_foot_m }
    }

    /// The read at `dir`: inside a higher footprint (the suppression), and the ring value `q = 1 - prod (d - r_j) / w` over the instances of the target classes within
    /// `r_j + w`, in canonical index order (ADR 0147 point 4).
    fn read(&self, dir: Vec3, width_m: f64, targets: u8) -> (bool, f64) {
        let p = dir * self.radius_m;
        let reach = width_m + self.max_foot_m;
        let n = libm::ceil(reach / self.bucket_m) as i64;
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
            let f = &self.items[i];
            let d = (p - f.dir * self.radius_m).length();
            if d < f.footprint_m {
                inside = true;
            } else if width_m > 0.0 && d < f.footprint_m + width_m && targets & f.tier.class.bit() != 0 {
                keep *= (d - f.footprint_m) / width_m;
            }
        }
        (inside, 1.0 - keep)
    }
}

/// The higher-ranked instances a candidate is tested against, gathered on first use (a memoised candidate never needs them).
struct Lazy<'e, 'a> {
    ev: &'e Ev<'a>,
    tier: Tier,
    region: Region,
    cache: RefCell<Option<Rc<HigherSet>>>,
}

impl<'e, 'a> Lazy<'e, 'a> {
    fn new(ev: &'e Ev<'a>, tier: Tier, region: Region) -> Self {
        Self { ev, tier, region, cache: RefCell::new(None) }
    }

    fn get(&self) -> Result<Rc<HigherSet>, String> {
        if let Some(c) = self.cache.borrow().as_ref() {
            return Ok(c.clone());
        }
        let items = self.ev.above(self.tier, self.region)?;
        let v = Rc::new(HigherSet::new(items, self.ev.p.radius_m, self.ev.p.table.reach_above_m(self.tier)));
        *self.cache.borrow_mut() = Some(v.clone());
        Ok(v)
    }
}

/// What a tier's evaluation needs of the table, computed once per evaluation (ADR 0147 points 5 to 7).
struct TierPlan<'a> {
    kinds: Vec<&'a CoverKind>,
    /// `M_tier`: the stencil holds this many times the spacing's candidates.
    m_tier: f64,
    /// The tier has a higher tier: every kind is 0 inside its footprints and takes the `1 / (1 - F)` normaliser.
    suppressed: bool,
    /// No distribution term acts: ADR 0145's placement, bit for bit.
    neutral: bool,
    peaks: Vec<f64>,
    phis: Vec<f64>,
    centres: Vec<f64>,
    /// Per kind the ring read key `(width, targets)`; `(0, 0)` without an affinity.
    ring_keys: Vec<(f64, u8)>,
}

/// The ring read of one candidate for one key: its value and the Poisson normaliser.
#[derive(Clone, Copy)]
struct RingRead {
    q: f64,
    m: RingMoments,
}

/// The kinds' weights after the distribution factors, and what the marks read of them.
struct Weighted {
    w: Vec<f64>,
    mvals: Vec<Option<f64>>,
    rings: Vec<Option<RingRead>>,
}

/// One point of a neighbour cell the border rule can reach: its rank, its cell and its direction.
struct BorderPoint {
    rank: f64,
    cell: u64,
    dir: Vec3,
}

type BorderMap = HashMap<(Tier, u64), Rc<Vec<BorderPoint>>>;

struct Ev<'a> {
    inputs: &'a dyn CoverInputs,
    p: CoverParams<'a>,
    infos: RefCell<HashMap<(Tier, u64), Rc<CellInfo>>>,
    lattices: RefCell<HashMap<(Tier, u64), Rc<Lattice>>>,
    stencils: RefCell<HashMap<(Tier, u64), Stencil>>,
    anchors: RefCell<HashMap<(Tier, u64), Vec3>>,
    accepted: RefCell<HashMap<(Tier, u64, usize), Option<PlacedInstance>>>,
    plans: RefCell<HashMap<Tier, Rc<TierPlan<'a>>>>,
    maps: RefCell<HashMap<(Tier, u64), TableMap>>,
    borders: RefCell<BorderMap>,
    masks: RefCell<MaskSet>,
}

impl<'a> Ev<'a> {
    fn new(inputs: &'a dyn CoverInputs, p: CoverParams<'a>) -> Self {
        Self {
            inputs,
            p,
            infos: RefCell::default(),
            lattices: RefCell::default(),
            stencils: RefCell::default(),
            anchors: RefCell::default(),
            accepted: RefCell::default(),
            plans: RefCell::default(),
            maps: RefCell::default(),
            borders: RefCell::default(),
            masks: RefCell::new(MaskSet::new(p.table, p.seed)),
        }
    }

    fn chord_m(&self, a: Vec3, b: Vec3) -> f64 {
        (a - b).length() * self.p.radius_m
    }

    /// The one read of the suitability's slope (the lattice nodes' channel 0); the candidate cutoff is [`Ev::physical_slope_cos`].
    fn slope_cos(&self, d: Vec3) -> Result<f64, String> {
        self.inputs.slope_cos(d)
    }

    fn plan(&self, tier: Tier) -> Rc<TierPlan<'a>> {
        if let Some(p) = self.plans.borrow().get(&tier) {
            return p.clone();
        }
        let table = self.p.table;
        let kinds = table.kinds_of(tier);
        let suppressed = table.is_suppressed(tier);
        let neutral = table.is_neutral_tier(tier);
        let m_tier = if neutral { 1.0 } else { table.m_tier(tier) };
        let peaks = kinds.iter().map(|k| table.peak_of(k, suppressed)).collect();
        let phis = kinds.iter().map(|k| table.phi_of(k)).collect();
        let centres = kinds.iter().map(|k| table.mask_centre_of(k)).collect();
        let ring_keys = kinds.iter().map(|k| k.dist.affinity.map_or((0.0, 0u8), |a| (a.width_m, a.targets))).collect();
        let plan = Rc::new(TierPlan { kinds, m_tier, suppressed, neutral, peaks, phis, centres, ring_keys });
        self.plans.borrow_mut().insert(tier, plan.clone());
        plan
    }

    fn table_map(&self, tier: Tier, cell: TileId) -> TableMap {
        if let Some(m) = self.maps.borrow().get(&(tier, cell.raw())) {
            return *m;
        }
        let m = TableMap::new(cell, tier, self.p.seed);
        self.maps.borrow_mut().insert((tier, cell.raw()), m);
        m
    }

    fn info(&self, tier: Tier, cell: TileId) -> Rc<CellInfo> {
        if let Some(i) = self.infos.borrow().get(&(tier, cell.raw())) {
            return i.clone();
        }
        let (face, s0, s1, t0, t1) = cell_face_bounds(cell);
        let centre = face_to_direction(&TangentWarp, face, (s0 + s1) * 0.5, (t0 + t1) * 0.5);
        let area_m2 = cell_spherical_area_m2(cell, self.p.radius_m);
        let spacing_m = self.p.table.tier_spacing_m(tier);
        let m_tier = self.plan(tier).m_tier;
        let raw_n = libm::round(m_tier * (area_m2 / (spacing_m * spacing_m))).max(0.0) as usize;
        let (n, capped) = (raw_n.min(MAX_CELL_CANDIDATES), raw_n > MAX_CELL_CANDIDATES);
        let corner = |s: f64, t: f64| face_to_direction(&TangentWarp, face, s, t);
        let bound_m = [(s0, t0), (s1, t0), (s0, t1), (s1, t1)].iter().map(|&(s, t)| self.chord_m(centre, corner(s, t))).fold(0.0, f64::max);
        let (a, b, c, d) = (corner(s0, t0), corner(s1, t0), corner(s1, t1), corner(s0, t1));
        let planes = [a.cross(b).normalized(), b.cross(c).normalized(), c.cross(d).normalized(), d.cross(a).normalized()];
        let info =
            Rc::new(CellInfo { face, s0, s1, t0, t1, centre, area_m2, edge_m: libm::sqrt(area_m2), bound_m, n, capped, spacing_m, planes });
        self.infos.borrow_mut().insert((tier, cell.raw()), info.clone());
        info
    }

    fn candidate_dir(&self, info: &CellInfo, u: f64, v: f64) -> Vec3 {
        face_to_direction(&TangentWarp, info.face, info.s0 + (info.s1 - info.s0) * u, info.t0 + (info.t1 - info.t0) * v)
    }

    /// The tier's unnormalised-then-normalised suitability `u_k` of its kinds at a driver vector (ADR 0145 point 5): `max(S_tier, 1)` per stencil.
    fn suitability(&self, kinds: &[&CoverKind], drivers: &[f64; 11], st: Option<usize>) -> Vec<f64> {
        let weights = material_weights(self.p.materials, drivers, st);
        let weight_of = |m: u16| weights.iter().find(|(id, _)| *id == m).map_or(0.0, |(_, w)| *w);
        let mat_rule = st.and_then(|t| self.p.materials.rules.get(&t));
        let cover_rule = st.and_then(|t| self.p.table.rules.get(&t));
        let breakup = drivers[BREAKUP_CHANNEL];
        let raw: Vec<f64> = kinds
            .iter()
            .map(|k| {
                let compat: f64 = k.compat.iter().map(|(&m, &c)| c.clamp(0.0, 1.0) * weight_of(m)).sum::<f64>().clamp(0.0, 1.0);
                let mut product = 1.0f64;
                for r in &k.responses {
                    let bias = mat_rule.and_then(|m| m.bias.get(&r.channel)).copied().unwrap_or(0.0);
                    product *= trapezoid(r.at, drivers[r.channel] + bias + r.breakup * (breakup - 0.5));
                }
                let scale = cover_rule.and_then(|c| c.get(&k.id)).copied().unwrap_or(1.0).clamp(0.0, super::kinds::MAX_REGION_KIND_SCALE);
                (compat * product * scale).max(0.0)
            })
            .collect();
        let denom = raw.iter().sum::<f64>().max(1.0);
        raw.into_iter().map(|x| x / denom).collect()
    }

    fn lattice(&self, tier: Tier, cell: TileId) -> Result<Rc<Lattice>, String> {
        if let Some(l) = self.lattices.borrow().get(&(tier, cell.raw())) {
            return Ok(l.clone());
        }
        let info = self.info(tier, cell);
        let kinds = self.p.table.kinds_of(tier);
        let stride = LATTICE_INTERVALS + 1;
        let mut nodes = Vec::with_capacity(stride * stride);
        for iy in 0..stride {
            let t = if iy == LATTICE_INTERVALS { info.t1 } else { info.t0 + (info.t1 - info.t0) * (iy as f64 / LATTICE_INTERVALS as f64) };
            for ix in 0..stride {
                let s =
                    if ix == LATTICE_INTERVALS { info.s1 } else { info.s0 + (info.s1 - info.s0) * (ix as f64 / LATTICE_INTERVALS as f64) };
                let dir = face_to_direction(&TangentWarp, info.face, s, t);
                let (mut drivers, st) = self.inputs.drivers(dir)?;
                drivers[0] = self.slope_cos(dir)?;
                nodes.push(self.suitability(&kinds, &drivers, st));
            }
        }
        let l = Rc::new(Lattice { kind_ids: kinds.iter().map(|k| k.id).collect(), nodes });
        self.lattices.borrow_mut().insert((tier, cell.raw()), l.clone());
        Ok(l)
    }

    fn stencil(&self, tier: Tier, cell: TileId) -> Stencil {
        if let Some(s) = self.stencils.borrow().get(&(tier, cell.raw())) {
            return s.clone();
        }
        let info = self.info(tier, cell);
        let map = self.table_map(tier, cell);
        let pts: Vec<(Vec3, f64)> = (0..info.n)
            .map(|i| {
                let (u, v) = map.uv(i);
                (self.candidate_dir(&info, u, v), (i as f64 + 0.5) / info.n as f64)
            })
            .collect();
        let s = Rc::new(pts);
        self.stencils.borrow_mut().insert((tier, cell.raw()), s.clone());
        s
    }

    fn anchor(&self, tier: Tier, cell: TileId) -> Result<Vec3, String> {
        if let Some(a) = self.anchors.borrow().get(&(tier, cell.raw())) {
            return Ok(*a);
        }
        let info = self.info(tier, cell);
        let h = self.inputs.height_m(info.centre)?;
        let a = info.centre * (self.p.radius_m + if h.is_finite() { h } else { 0.0 });
        self.anchors.borrow_mut().insert((tier, cell.raw()), a);
        Ok(a)
    }

    /// The expected density of every higher-ranked kind at `dir` (ADR 0147 point 4, the spec's higher density): `lambda_k = u_k / s_t^2` from the higher tier's lattice
    /// at `dir` (the regional mean, no mask factor, no gate), `E[r]`, and `E[r^2] min(hi^2, E_w[s^2])` with the ring variance of a kind that has an affinity from the
    /// tiers above it, transitively. In rank order.
    fn higher_density_at(&self, tier: Tier, dir: Vec3) -> Result<Vec<(Tier, HigherDensity)>, String> {
        let (_, s, t) = direction_to_face(&TangentWarp, dir);
        let mut out: Vec<(Tier, HigherDensity)> = Vec::new();
        for ht in self.p.table.tiers().into_iter().filter(|x| *x < tier) {
            let cell = TileId::from_direction(&TangentWarp, dir, tier_level(self.p.radius_m, ht));
            let info = self.info(ht, cell);
            let (u, v) = ((s - info.s0) / (info.s1 - info.s0), (t - info.t0) / (info.t1 - info.t0));
            let lattice = self.lattice(ht, cell)?;
            let us = lattice.sample(u, v);
            for (k, &uk) in self.p.table.kinds_of(ht).into_iter().zip(&us) {
                let ring = k.dist.affinity.map(|a| {
                    let above: Vec<HigherDensity> = out.iter().filter(|(t2, _)| *t2 < ht).map(|(_, h)| *h).collect();
                    ring_normaliser(&above, a.width_m, a.targets)
                });
                let hi = k.dist.scale.hi;
                let es2 = self.p.table.scale_sq_of(k, ring.as_ref()).min(hi * hi);
                out.push((
                    ht,
                    HigherDensity {
                        class: ht.class,
                        lambda: uk / (info.spacing_m * info.spacing_m),
                        er: k.footprint_m,
                        er2: k.footprint_m * k.footprint_m * es2,
                    },
                ));
            }
        }
        Ok(out)
    }

    /// The kinds' weights at `dir` after the distribution factors (ADR 0147 points 2 to 5): `u_k c_k a_k` with the clump mask factor `c = 1 - g + g m / phi`, the ring and the
    /// footprint-share normaliser `a = (1 + alpha q) / ((1 + alpha Q) (1 - F))`, and 0 inside the footprint of a higher-ranked instance.
    fn weigh(&self, tier: Tier, plan: &TierPlan<'a>, mut w: Vec<f64>, dir: Vec3, above: &Lazy<'_, 'a>) -> Result<Weighted, String> {
        let n = plan.kinds.len();
        let mut out = Weighted { w: Vec::new(), mvals: vec![None; n], rings: vec![None; n] };
        if plan.neutral {
            out.w = w;
            return Ok(out);
        }
        let p_m = dir * self.p.radius_m;
        let mut dens: Option<Vec<(Tier, HigherDensity)>> = None;
        let mut set: Option<Rc<HigherSet>> = None;
        let mut reads: Vec<((f64, u8), (bool, f64))> = Vec::new();
        #[allow(clippy::needless_range_loop)]
        for k in 0..n {
            if w[k] <= 0.0 {
                continue;
            }
            let kind = plan.kinds[k];
            let d = &kind.dist;
            let mut f = 1.0;
            if d.g != 0.0 && !matches!(d.mask, MaskSource::None) {
                let m = self.masks.borrow_mut().value(kind, p_m);
                out.mvals[k] = Some(m);
                f = 1.0 - d.g + d.g * m / plan.phis[k];
            }
            if d.affinity.is_some() || plan.suppressed {
                let key = plan.ring_keys[k];
                if set.is_none() {
                    set = Some(above.get()?);
                }
                let (inside, q) = match reads.iter().find(|(k2, _)| *k2 == key) {
                    Some((_, r)) => *r,
                    None => {
                        let r = set.as_ref().expect("gathered").read(dir, key.0, key.1);
                        reads.push((key, r));
                        r
                    }
                };
                if dens.is_none() {
                    dens = Some(self.higher_density_at(tier, dir)?);
                }
                let list: Vec<HigherDensity> = dens.as_ref().expect("computed").iter().map(|(_, h)| *h).collect();
                let m = ring_normaliser(&list, key.0, key.1);
                if plan.suppressed && m.f > F_MAX + 1e-12 {
                    return Err(format!("the footprint share {} at a candidate of {tier:?} is above {F_MAX}: the kind table passed no refusal it should have", m.f));
                }
                out.rings[k] = Some(RingRead { q, m });
                let fc = if plan.suppressed { m.f } else { 0.0 };
                let alpha = d.affinity.map_or(0.0, |a| a.alpha);
                f *= if plan.suppressed && inside { 0.0 } else { (1.0 + alpha * q) / ((1.0 + alpha * m.q) * (1.0 - fc)) };
            }
            w[k] *= f;
        }
        out.w = w;
        Ok(out)
    }

    /// The cosine of the physical slope at `d` (ADR 0145 point 5, option (d)): the normal of the authoritative height over a central difference of
    /// `2 * CUTOFF_BASELINE_M` metres along the local east and north, at the candidate's exact direction; never a tile or a lattice sample.
    fn physical_slope_cos(&self, d: Vec3) -> Result<f64, String> {
        Ok(self.physical_slope(d)?.0)
    }

    /// [`Ev::physical_slope_cos`] with the surface normal it comes from.
    fn physical_slope(&self, d: Vec3) -> Result<(f64, Vec3), String> {
        let up = d.normalized();
        let axis = if up.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
        let east = axis.cross(up).normalized();
        let north = up.cross(east).normalized();
        let e = CUTOFF_BASELINE_M / self.p.radius_m.max(1.0);
        let step_m = 2.0 * e * self.p.radius_m.max(1.0);
        let h = |v: Vec3| self.inputs.height_m(v.normalized());
        let de = (h(up + east * e)? - h(up - east * e)?) / step_m;
        let dn = (h(up + north * e)? - h(up - north * e)?) / step_m;
        if !(de.is_finite() && dn.is_finite()) {
            return Ok((f64::NAN, up));
        }
        let n = (up - east * de - north * dn).normalized();
        Ok((n.dot(up).clamp(-1.0, 1.0), n))
    }

    fn slope_gate(kinds: &[&CoverKind], w: &mut [f64], slope_cos: f64) {
        for (x, k) in w.iter_mut().zip(kinds) {
            if !slope_cos.is_finite() || slope_cos < k.cutoff_cos() {
                *x = 0.0;
            }
        }
    }

    /// The placement cells whose disc may hold part of `region`, in id order.
    fn cells_in(&self, tier: Tier, region: Region) -> Vec<TileId> {
        let level = tier_level(self.p.radius_m, tier);
        let base = TileId::from_direction(&TangentWarp, region.centre, level);
        let info = self.info(tier, base);
        let rings = ((region.radius_m / (0.5 * info.edge_m.max(1e-9))).ceil() as usize).max(1);
        let mut seen = BTreeSet::from([base.raw()]);
        let mut frontier = vec![base];
        for _ in 0..rings {
            let mut next = Vec::new();
            for c in &frontier {
                for n in c.neighbors8() {
                    if seen.insert(n.raw()) {
                        next.push(n);
                    }
                }
            }
            frontier = next;
        }
        seen.into_iter()
            .filter_map(TileId::from_raw)
            .filter(|&c| {
                let i = self.info(tier, c);
                self.chord_m(i.centre, region.centre) <= region.radius_m + i.bound_m
            })
            .collect()
    }

    /// Every accepted instance of the tiers that rank above `tier` inside `region` (point 6: point evaluation by the higher tier's own predicate).
    fn above(&self, tier: Tier, region: Region) -> Result<Vec<PlacedInstance>, String> {
        let mut out = Vec::new();
        for t in self.p.table.tiers().into_iter().filter(|t| *t < tier) {
            out.extend(self.tier_instances(t, region)?);
        }
        Ok(out)
    }

    /// Every accepted instance of `tier` inside `region`: the candidates of each cell the region touches, tested by the full predicate. An instance is here iff
    /// `place` of its own cell keeps it, because both run [`Ev::accept`] over the same higher-ranked instances.
    fn tier_instances(&self, tier: Tier, region: Region) -> Result<Vec<PlacedInstance>, String> {
        let above = Lazy::new(self, tier, region.grow(self.p.table.reach_above_m(tier)));
        let mut out = Vec::new();
        for cell in self.cells_in(tier, region) {
            let st = self.stencil(tier, cell);
            for (i, (dir, _)) in st.iter().enumerate() {
                if self.chord_m(*dir, region.centre) > region.radius_m {
                    continue;
                }
                if let Some(inst) = self.accept(tier, cell, i, &above)? {
                    out.push(inst);
                }
            }
        }
        Ok(out)
    }

    /// The exclusion radius of the border rule at candidate count `count` in a cell of area `area_m2` (ADR 0147 point 8): `beta` times the packing radius of `count` points.
    fn border_radius_m(area_m2: f64, count: f64) -> f64 {
        BORDER_BETA * libm::sqrt(area_m2 / (2.0 * libm::sqrt(3.0) * count))
    }

    /// The distance in metres from `dir` to the nearest edge of a cell, from the four planes through the body's centre and each edge (an edge is an arc of a great circle).
    fn edge_distance_m(&self, planes: &[Vec3; 4], dir: Vec3) -> f64 {
        planes.iter().map(|n| n.dot(dir).abs()).fold(f64::INFINITY, f64::min) * self.p.radius_m
    }

    /// The points of the neighbour cell `b` the border rule can reach: point `j` is listed iff its distance to `b`'s edge is below `1.1` times the rule's radius at `j + 1`
    /// (it can drop no candidate otherwise), in rank order. Reads `b`'s stencil only, never its density; a conservative pre-test in the cell's square skips the direction of
    /// the points far from every edge.
    fn border_points(&self, tier: Tier, b: TileId) -> Rc<Vec<BorderPoint>> {
        if let Some(l) = self.borders.borrow().get(&(tier, b.raw())) {
            return l.clone();
        }
        let info = self.info(tier, b);
        let map = self.table_map(tier, b);
        let mut out = Vec::new();
        // The cell's side in metres is the same to within 30 % across the cell at every level the placement uses: the pre-test takes 0.7 of the mean edge.
        let side = 0.7 * info.edge_m;
        for j in 0..info.n {
            let (u, v) = map.uv(j);
            let reach = BORDER_MARGIN * Self::border_radius_m(info.area_m2, (j + 1) as f64);
            if u.min(1.0 - u).min(v).min(1.0 - v) * side >= reach {
                continue;
            }
            let dir = self.candidate_dir(&info, u, v);
            if self.edge_distance_m(&info.planes, dir) < reach {
                out.push(BorderPoint { rank: (j as f64 + 0.5) / info.n as f64, cell: b.raw(), dir });
            }
        }
        let l = Rc::new(out);
        self.borders.borrow_mut().insert((tier, b.raw()), l.clone());
        l
    }

    /// The border rule (ADR 0147 point 8): candidate `i` is dropped iff a stencil point of a neighbouring cell with a lower rank, or an equal rank and a lower cell id, lies
    /// within the rule's radius at `i + 1`; distances on the sphere. Reads the neighbours' stencils only, never their density.
    fn border_loses(&self, tier: Tier, cell: TileId, info: &CellInfo, i: usize, dir: Vec3, rank: f64) -> bool {
        let d_rule = Self::border_radius_m(info.area_m2, (i + 1) as f64);
        if self.edge_distance_m(&info.planes, dir) >= BORDER_MARGIN * d_rule {
            return false;
        }
        let d2 = (d_rule / self.p.radius_m) * (d_rule / self.p.radius_m);
        let mut nb = cell.neighbors8();
        nb.sort_by_key(|c| c.raw());
        nb.dedup();
        for b in nb {
            for pt in self.border_points(tier, b).iter().take_while(|pt| pt.rank <= rank) {
                let x = pt.dir - dir;
                if (pt.rank < rank || (pt.rank == rank && pt.cell < cell.raw())) && x.dot(x) < d2 {
                    return true;
                }
            }
        }
        false
    }

    /// The full predicate of candidate `i` of `cell` over the higher-ranked instances `above` (ADR 0145 points 3, 5, 6, ADR 0147).
    fn accept(&self, tier: Tier, cell: TileId, i: usize, above: &Lazy<'_, 'a>) -> Result<Option<PlacedInstance>, String> {
        if let Some(done) = self.accepted.borrow().get(&(tier, cell.raw(), i)) {
            return Ok(done.clone());
        }
        let r = self.accept_uncached(tier, cell, i, above)?;
        self.accepted.borrow_mut().insert((tier, cell.raw(), i), r.clone());
        Ok(r)
    }

    fn accept_uncached(&self, tier: Tier, cell: TileId, i: usize, above: &Lazy<'_, 'a>) -> Result<Option<PlacedInstance>, String> {
        let info = self.info(tier, cell);
        if info.capped {
            return Err(capped_error(cell, tier, info.spacing_m));
        }
        let plan = self.plan(tier);
        let m = plan.m_tier;
        let rank = (i as f64 + 0.5) / info.n as f64;
        let (u, v) = self.table_map(tier, cell).uv(i);
        let dir = self.candidate_dir(&info, u, v);
        let lattice = self.lattice(tier, cell)?;
        let w0 = lattice.sample(u, v);
        // The cheap bound first: no factor passes its kind's peak.
        if !plan.neutral && rank * m >= w0.iter().zip(&plan.peaks).map(|(w, p)| w * p).sum::<f64>() {
            return Ok(None);
        }
        if plan.neutral && rank >= w0.iter().sum::<f64>() {
            return Ok(None);
        }
        let liquid = self.inputs.liquid_depth_m(dir)?;
        if !liquid.is_finite() || liquid > 0.0 {
            return Ok(None);
        }
        let weighted = self.weigh(tier, &plan, w0, dir, above)?;
        let mut w = weighted.w.clone();
        if rank * m >= w.iter().sum::<f64>() {
            return Ok(None);
        }
        let (slope_cos, normal) = self.physical_slope(dir)?;
        Self::slope_gate(&plan.kinds, &mut w, slope_cos);
        let s = w.iter().sum::<f64>().min(m);
        let thresh = s / m;
        if s <= 0.0 || rank >= thresh {
            return Ok(None);
        }
        if plan.suppressed && above.get()?.read(dir, 0.0, 0).0 {
            return Ok(None);
        }
        if self.border_loses(tier, cell, &info, i, dir, rank) {
            return Ok(None);
        }
        // The kind, in id order by cumulative weight over `s`.
        let pick = unit(hash_u64s(CELL_TAG, &[self.p.seed, cell.raw(), tier.class.tag(), u64::from(tier.sub), i as u64, PICK_TAG])) * s;
        let (mut acc, mut chosen) = (0.0f64, None);
        for (k, &x) in w.iter().enumerate() {
            if x <= 0.0 {
                continue;
            }
            chosen = Some(k);
            acc += x;
            if pick < acc {
                break;
            }
        }
        let Some(ck) = chosen else { return Ok(None) };
        let kind = plan.kinds[ck];
        let height_m = self.inputs.height_m(dir)?;
        if !height_m.is_finite() {
            return Ok(None);
        }
        let thin_rank = (rank / thresh).clamp(0.0, 1.0 - f64::EPSILON);
        let yaw = unit(hash_u64s(CELL_TAG, &[self.p.seed, cell.raw(), tier.class.tag(), u64::from(tier.sub), i as u64, YAW_TAG]));
        let rel = dir * (self.p.radius_m + height_m) - self.anchor(tier, cell)?;
        // The marks of the chosen kind (ADR 0147 point 7): its own mask value and ring read, each centred on its mean over the kind's instances.
        let ring = weighted.rings[ck];
        let d = &kind.dist;
        let mask_value = match weighted.mvals[ck] {
            Some(m) => m,
            None if matches!(d.mask, MaskSource::None) => 1.0,
            None if d.scale != ScaleMarks::NONE => self.masks.borrow_mut().value(kind, dir * self.p.radius_m),
            None => 1.0,
        };
        let ring_q = ring.map_or(0.0, |r| r.q);
        let scale = if d.scale == ScaleMarks::NONE {
            1.0
        } else {
            let h = unit(hash_u64s(SCALE_TAG, &[self.p.seed, cell.raw(), tier.class.tag(), u64::from(tier.sub), i as u64]));
            let sc = &d.scale;
            let ring_term = match (d.affinity, ring) {
                (Some(a), Some(r)) => sc.k_ring * (r.q - r.m.centre(a.alpha)),
                _ => 0.0,
            };
            let mask_term = if matches!(d.mask, MaskSource::None) { 0.0 } else { sc.k_mask * (mask_value - plan.centres[ck]) };
            (1.0 + sc.k_jitter * (2.0 * h - 1.0) + mask_term + ring_term).clamp(sc.lo, sc.hi)
        };
        Ok(Some(PlacedInstance {
            kind_id: kind.id,
            tier,
            dir,
            height_m,
            slope_cos,
            normal,
            footprint_m: kind.footprint_m * scale,
            scale,
            mask_value,
            ring_q,
            cell_local_offset_m: [rel.x as f32, rel.y as f32, rel.z as f32],
            yaw_rad: (yaw * core::f64::consts::TAU) as f32,
            thin_rank,
            thin_rank_u16: libm::floor(thin_rank * 65_536.0).clamp(0.0, 65_535.0) as u16,
        }))
    }
}

fn capped_error(cell: TileId, tier: Tier, spacing_m: f64) -> String {
    format!("cell {cell:?} of {tier:?} would hold more than {MAX_CELL_CANDIDATES} candidates at its spacing of {spacing_m} m: the table is refused for this body")
}

/// The faults of a placement that do not depend on the world: the radius, the table, and a cell of `tier` or a higher tier that would hold more than
/// `MAX_CELL_CANDIDATES` candidates (tested on the largest cell of its level, so the refusal is the same on every terrain).
fn check_params(params: CoverParams<'_>, tier: Tier) -> Result<(), String> {
    check_body(params)?;
    for t in params.table.tiers().into_iter().filter(|t| *t <= tier) {
        let lvl = tier_level(params.radius_m, t);
        let n = 1u32 << lvl;
        let centre = TileId::new(Face(0), lvl, n / 2, n / 2).expect("a cell of the face");
        let spacing = params.table.tier_spacing_m(t);
        let m_tier = if params.table.is_neutral_tier(t) { 1.0 } else { params.table.m_tier(t) };
        let count = libm::round(m_tier * (cell_spherical_area_m2(centre, params.radius_m) / (spacing * spacing)));
        if count > MAX_CELL_CANDIDATES as f64 {
            return Err(capped_error(centre, t, spacing));
        }
    }
    Ok(())
}

/// The faults that hold whatever the table holds: a radius that is not a positive finite number, a table with a fault (an empty table has none).
fn check_body(params: CoverParams<'_>) -> Result<(), String> {
    if !(params.radius_m.is_finite() && params.radius_m > 0.0) {
        return Err(format!("the body's radius {} m is not a positive finite number", params.radius_m));
    }
    if let Some(why) = params.table.refusal(Some(params.materials)) {
        return Err(format!("the cover kind table is refused: {why}"));
    }
    Ok(())
}

/// `place(cell)`: every instance of `tier` the placement cell `cell` keeps (ADR 0145). `cell` is a tile of the level `tier_level`.
pub fn place(inputs: &dyn CoverInputs, params: CoverParams<'_>, cell: TileId, tier: Tier) -> Result<PlacedCell, String> {
    check_params(params, tier)?;
    let level = tier_level(params.radius_m, tier);
    if cell.level() != level {
        return Err(format!(
            "cell {cell:?} is at level {}, the placement level of {tier:?} on a body of {} m is {level}",
            cell.level(),
            params.radius_m
        ));
    }
    let ev = Ev::new(inputs, params);
    let info = ev.info(tier, cell);
    let anchor_m = ev.anchor(tier, cell)?;
    if info.capped {
        return Err(capped_error(cell, tier, info.spacing_m));
    }
    if params.table.kinds_of(tier).is_empty() || info.n == 0 {
        return Ok(PlacedCell { cell, tier, area_m2: info.area_m2, candidate_count: 0, anchor_m, instances: Vec::new() });
    }
    // The cell's bounding disc, 1 % wide: every candidate of the cell lies inside it.
    let region = Region { centre: info.centre, radius_m: info.bound_m * 1.01 };
    let above = Lazy::new(&ev, tier, region.grow(params.table.reach_above_m(tier)));
    let mut instances = Vec::new();
    for i in 0..info.n {
        if let Some(inst) = ev.accept(tier, cell, i, &above)? {
            instances.push(inst);
        }
    }
    Ok(PlacedCell { cell, tier, area_m2: info.area_m2, candidate_count: info.n, anchor_m, instances })
}

/// `cover_density(d)` (ADR 0145 point 10, ADR 0147): the density of every tier at `d`, one f64 function with `place`: the lattice interpolation of the tier's cell times the
/// distribution factors `c a` (the clump mask, the affinity ring, the footprint-share normaliser), the exact liquid and slope gates and the suppression by a higher-ranked
/// footprint holding `d` (0 there). The border rule's dip is not modelled (the spec bounds it inside the parity tolerance).
pub fn cover_density(inputs: &dyn CoverInputs, params: CoverParams<'_>, d: Vec3) -> Result<Vec<CoverDensity>, String> {
    check_body(params)?;
    if let Some(last) = params.table.tiers().last() {
        check_params(params, *last)?;
    }
    let ev = Ev::new(inputs, params);
    let mut out = Vec::new();
    for tier in params.table.tiers() {
        let plan = ev.plan(tier);
        let cell = TileId::from_direction(&TangentWarp, d, tier_level(params.radius_m, tier));
        let info = ev.info(tier, cell);
        if info.capped {
            return Err(capped_error(cell, tier, info.spacing_m));
        }
        let (_, s, t) = direction_to_face(&TangentWarp, d);
        let (u, v) = ((s - info.s0) / (info.s1 - info.s0), (t - info.t0) / (info.t1 - info.t0));
        let lattice = ev.lattice(tier, cell)?;
        let w0 = lattice.sample(u, v);
        // The liquid is read before the height, as `place` does.
        let liquid = inputs.liquid_depth_m(d)?;
        let height = inputs.height_m(d)?;
        let mut w = if !liquid.is_finite() || liquid > 0.0 || !height.is_finite() {
            vec![0.0; w0.len()]
        } else {
            let above = Lazy::new(&ev, tier, Region { centre: d, radius_m: params.table.reach_above_m(tier) });
            let mut w = ev.weigh(tier, &plan, w0, d, &above)?.w;
            let slope_cos = ev.physical_slope_cos(d)?;
            Ev::slope_gate(&plan.kinds, &mut w, slope_cos);
            if plan.suppressed && above.get()?.read(d, 0.0, 0).0 {
                w.iter_mut().for_each(|x| *x = 0.0);
            }
            w
        };
        w.iter_mut().for_each(|x| *x = x.max(0.0));
        let total = w.iter().sum::<f64>().min(plan.m_tier);
        out.push(CoverDensity { tier, kinds: plan.kinds.iter().map(|k| k.id).zip(w).collect(), total, m_tier: plan.m_tier });
    }
    Ok(out)
}

/// The directions of `tier`'s stencil in `cell`, in index order (candidate `i` has rank `(i + 0.5) / len`): what `place` tests.
pub fn candidate_dirs(params: CoverParams<'_>, cell: TileId, tier: Tier) -> Vec<Vec3> {
    if check_params(params, tier).is_err() {
        return Vec::new();
    }
    // The sources are not read by a stencil.
    struct Unread;
    impl CoverInputs for Unread {
        fn drivers(&self, _: Vec3) -> Result<([f64; 11], Option<usize>), String> {
            Err("a stencil reads no world".into())
        }
        fn height_m(&self, _: Vec3) -> Result<f64, String> {
            Err("a stencil reads no world".into())
        }
        fn liquid_depth_m(&self, _: Vec3) -> Result<f64, String> {
            Err("a stencil reads no world".into())
        }
        fn slope_cos(&self, _: Vec3) -> Result<f64, String> {
            Err("a stencil reads no world".into())
        }
    }
    Ev::new(&Unread, params).stencil(tier, cell).iter().map(|(d, _)| *d).collect()
}

/// The density lattice of `cell` for `tier`: `(LATTICE_INTERVALS + 1)^2` nodes in row order, each the `u_k` of the tier's kinds before the exact gates. Two cells
/// that share an edge, across a cube face too, hold bit-identical nodes along it (ADR 0145 point 5).
pub fn density_lattice(inputs: &dyn CoverInputs, params: CoverParams<'_>, cell: TileId, tier: Tier) -> Result<Vec<Vec<f64>>, String> {
    check_params(params, tier)?;
    Ok(Ev::new(inputs, params).lattice(tier, cell)?.nodes.clone())
}

/// The key words of a placement cell's identity that this module owns (ADR 0145 point 7(a)): the table's hash, the surface material table's hash, the radius, the face mapping, the tier, the placement version and the
/// implementation. The callers fold GEN-221's identity and the regions' hash (7(b), 7(c)) beside them.
pub fn placement_identity_words(params: CoverParams<'_>, tier: Tier) -> Vec<u64> {
    vec![
        params.table.content_hash(),
        // The stencil's identity (ADR 0145 point 7(a), ADR 0147 point 8): the committed table's hash and the border rule's factor.
        BLUE_TABLE_HASH,
        BORDER_BETA.to_bits(),
        hash_u64s(0x6d61_7473, &params.materials.words()),
        params.radius_m.to_bits(),
        hash_u64s(3, &"tangent-v1".bytes().map(u64::from).collect::<Vec<_>>()),
        tier.class.tag(),
        u64::from(tier.sub),
        u64::from(PLACE_VERSION),
        hash_u64s(3, &IMPLEMENTATION_ID.bytes().map(u64::from).collect::<Vec<_>>()),
        params.seed,
    ]
}

/// One row of the material agreement diagnostic (ADR 0145 point 5; recorded, never a gate).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgreementRow {
    pub class: CoverClass,
    /// The range bin: the number of `bin_edges_m` at or below the instance's range.
    pub bin: usize,
    pub instances: usize,
    /// Instances on a drawn material with compatibility 0 for their kind.
    pub incompatible: usize,
}

/// The agreement of placement with the drawn ground: per class and range bin, how many instances stand on a drawn material their kind has compatibility 0 with.
/// `drawn_material` is the drawn ground's dominant material at a direction, `range_m` the distance of the instance from the camera.
pub fn material_agreement(
    table: &CoverKindTable,
    instances: &[PlacedInstance],
    drawn_material: &dyn Fn(Vec3) -> u16,
    range_m: &dyn Fn(Vec3) -> f64,
    bin_edges_m: &[f64],
) -> Vec<AgreementRow> {
    let mut rows: std::collections::BTreeMap<(CoverClass, usize), (usize, usize)> = std::collections::BTreeMap::new();
    for i in instances {
        let r = range_m(i.dir);
        let bin = bin_edges_m.iter().filter(|&&e| e <= r).count();
        let bad = table.kind(i.kind_id).is_some_and(|k| k.compat.get(&drawn_material(i.dir)).copied().unwrap_or(0.0) == 0.0);
        let e = rows.entry((i.tier.class, bin)).or_default();
        e.0 += 1;
        e.1 += usize::from(bad);
    }
    rows.into_iter().map(|((class, bin), (instances, incompatible))| AgreementRow { class, bin, instances, incompatible }).collect()
}
