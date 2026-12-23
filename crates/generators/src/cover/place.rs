//! `place(cell)`: the cover placement field (ADR 0145): one pure CPU function, f64 and `libm`, bit-exact on any thread count and partitioning (CON-14, CON-30).
//!
//! A placement cell is a planet-fixed quadtree tile at one level per tier (never a LOD tile). A tier's stencil gives an equal-area count of candidates; a candidate
//! is kept iff its rank is below the density `S` at its exact direction (the cell's shared-border lattice, the exact liquid and slope gates), no higher-ranked
//! instance's footprint holds it (point-evaluated, never read from built cells) and the cell-edge rule does not drop it. Ported from the X2 spike
//! (`spike/instancing-patch`); the suitability reads GEN-221's slope in one place ([`CoverInputs::slope_cos`]), the candidate cutoff reads the height (ADR 0145 point 5, option (d)), and the distribution hook is the neutral [`distribution_factor`].

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::hash::hash_u64s;
use planet_core::{Face, TileId, Vec3};
use planet_world_def::surface_material::{SurfaceMaterialTable, BREAKUP_CHANNEL};
use planet_world_def::{BodyId, WorldDefinition};

use super::kinds::{CoverClass, CoverKind, CoverKindTable, Tier};
use crate::surface_material::{driver_vector, material_weights, slope_cos_at, trapezoid, MaterialSources};

/// The version of the placement function: it folds into a cell's key (ADR 0145 point 7).
pub const PLACE_VERSION: u32 = 1;
/// The implementation id of the placement function (ADR 0145 point 7).
pub const IMPLEMENTATION_ID: &str = "cover-place-v1";
/// Lattice intervals per cell side: `(LATTICE_INTERVALS + 1)^2` shared-border sample directions.
pub const LATTICE_INTERVALS: usize = 8;
/// The most candidates one cell holds (a guard; the presets stay far below it).
pub const MAX_CELL_CANDIDATES: usize = 65_536;
/// The cell-edge rule's reach as a fraction of the tier's spacing: two candidates of neighbouring cells closer than this are one too many.
pub const BORDER_SPACING_FRACTION: f64 = 0.5;
/// The baseline in metres of the candidate slope cutoff (ADR 0145 point 5, option (d)): the slope of the authoritative height over a central difference of 2 x this, radius-independent.
pub const CUTOFF_BASELINE_M: f64 = 1.5;

const CELL_TAG: u64 = 0x706c_6365;
const PICK_TAG: u64 = 0x7069_636b;
const YAW_TAG: u64 = 0x7961_7700;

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

/// The distribution hook (ADR 0145 point 3): a per-kind factor on `u_k` at a candidate's direction, before the rank test. It is exactly 1 until the distribution
/// ADR lands, so `u_k * 1.0` is `u_k` bit for bit.
pub fn distribution_factor(kind: &CoverKind, d: Vec3) -> f64 {
    let _ = (kind, d);
    1.0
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

fn frac(x: f64) -> f64 {
    x - libm::floor(x)
}

/// The tier's progressive stencil: point `index` in the cell's unit square, the 2D R2 sequence with a cell-hashed shift, rotation and flip (the point set is the
/// distribution ADR's to change; every prefix is spread over the square).
pub fn stencil_uv(cell: TileId, tier: Tier, seed: u64, index: usize) -> (f64, f64) {
    const A1: f64 = 0.754_877_666_246_692_7;
    const A2: f64 = 0.569_840_290_998_053_2;
    let key = [seed, cell.raw(), tier.class.tag(), u64::from(tier.sub)];
    let h = |k: u64| hash_u64s(CELL_TAG, &[key[0], key[1], key[2], key[3], k]);
    let (ox, oy, hr) = (unit(h(1)), unit(h(2)), h(3));
    let n = (index + 1) as f64;
    let (mut u, mut v) = (frac(ox + n * A1), frac(oy + n * A2));
    if (hr >> 2) & 1 != 0 {
        core::mem::swap(&mut u, &mut v);
    }
    match hr & 3 {
        0 => (u, v),
        1 => (1.0 - v, u),
        2 => (1.0 - u, 1.0 - v),
        _ => (v, 1.0 - u),
    }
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
    /// `(kind id, u_k)` after the liquid and slope gates and the suppression, in id order.
    pub kinds: Vec<(u16, f64)>,
    /// `min(sum of u_k, 1)`: a candidate of rank below it is kept.
    pub total: f64,
}

/// The bit pattern of placed instances, for exact comparisons (CON-14).
pub fn instance_bits(v: &[PlacedInstance]) -> Vec<u64> {
    let mut out = Vec::with_capacity(v.len() * 12);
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

/// The higher-ranked instances a candidate is tested against, gathered on first use (a memoised candidate never needs them).
struct Lazy<'e, 'a> {
    ev: &'e Ev<'a>,
    tier: Tier,
    region: Region,
    cache: RefCell<Option<Rc<Vec<PlacedInstance>>>>,
}

impl<'e, 'a> Lazy<'e, 'a> {
    fn new(ev: &'e Ev<'a>, tier: Tier, region: Region) -> Self {
        Self { ev, tier, region, cache: RefCell::new(None) }
    }

    fn get(&self) -> Result<Rc<Vec<PlacedInstance>>, String> {
        if let Some(c) = self.cache.borrow().as_ref() {
            return Ok(c.clone());
        }
        let v = Rc::new(self.ev.above(self.tier, self.region)?);
        *self.cache.borrow_mut() = Some(v.clone());
        Ok(v)
    }
}

struct Ev<'a> {
    inputs: &'a dyn CoverInputs,
    p: CoverParams<'a>,
    infos: RefCell<HashMap<(Tier, u64), Rc<CellInfo>>>,
    lattices: RefCell<HashMap<(Tier, u64), Rc<Lattice>>>,
    stencils: RefCell<HashMap<(Tier, u64), Stencil>>,
    anchors: RefCell<HashMap<(Tier, u64), Vec3>>,
    accepted: RefCell<HashMap<(Tier, u64, usize), Option<PlacedInstance>>>,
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
        }
    }

    fn chord_m(&self, a: Vec3, b: Vec3) -> f64 {
        (a - b).length() * self.p.radius_m
    }

    /// The one read of the suitability's slope (the lattice nodes' channel 0); the candidate cutoff is [`Ev::physical_slope_cos`].
    fn slope_cos(&self, d: Vec3) -> Result<f64, String> {
        self.inputs.slope_cos(d)
    }

    fn info(&self, tier: Tier, cell: TileId) -> Rc<CellInfo> {
        if let Some(i) = self.infos.borrow().get(&(tier, cell.raw())) {
            return i.clone();
        }
        let (face, s0, s1, t0, t1) = cell_face_bounds(cell);
        let centre = face_to_direction(&TangentWarp, face, (s0 + s1) * 0.5, (t0 + t1) * 0.5);
        let area_m2 = cell_spherical_area_m2(cell, self.p.radius_m);
        let spacing_m = self.p.table.tier_spacing_m(tier);
        let raw_n = libm::round(area_m2 / (spacing_m * spacing_m)).max(0.0) as usize;
        let (n, capped) = (raw_n.min(MAX_CELL_CANDIDATES), raw_n > MAX_CELL_CANDIDATES);
        let bound_m = [(s0, t0), (s1, t0), (s0, t1), (s1, t1)]
            .iter()
            .map(|&(s, t)| self.chord_m(centre, face_to_direction(&TangentWarp, face, s, t)))
            .fold(0.0, f64::max);
        let info = Rc::new(CellInfo { face, s0, s1, t0, t1, centre, area_m2, edge_m: libm::sqrt(area_m2), bound_m, n, capped, spacing_m });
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
        let pts: Vec<(Vec3, f64)> = (0..info.n)
            .map(|i| {
                let (u, v) = stencil_uv(cell, tier, self.p.seed, i);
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

    /// The density weights of `kinds` at a candidate before the slope gate: the lattice at `(u, v)` times the distribution factor.
    fn ungated(&self, kinds: &[&CoverKind], lattice: &Lattice, u: f64, v: f64, dir: Vec3) -> Vec<f64> {
        let mut w = lattice.sample(u, v);
        for (x, k) in w.iter_mut().zip(kinds) {
            *x *= distribution_factor(k, dir);
        }
        w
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

    /// The cell-edge rule (ADR 0145 point 3): a candidate within `BORDER_SPACING_FRACTION * spacing` of a candidate of a neighbouring cell of lower rank (the
    /// lower rank, then the lower cell id, wins) is dropped. Reads the neighbours' stencils only, never their density.
    fn border_loses(&self, tier: Tier, cell: TileId, info: &CellInfo, uv: (f64, f64), dir: Vec3, rank: f64) -> bool {
        let reach = BORDER_SPACING_FRACTION * info.spacing_m;
        let (u, v) = uv;
        let edge_dist = u.min(1.0 - u).min(v).min(1.0 - v) * info.edge_m;
        if edge_dist >= 1.5 * reach {
            return false;
        }
        for nb in cell.neighbors8() {
            for (other, other_rank) in self.stencil(tier, nb).iter() {
                if self.chord_m(dir, *other) < reach && (*other_rank < rank || (*other_rank == rank && nb.raw() < cell.raw())) {
                    return true;
                }
            }
        }
        false
    }

    /// The full predicate of candidate `i` of `cell` over the higher-ranked instances `above` (ADR 0145 points 3, 5, 6).
    fn accept(&self, tier: Tier, cell: TileId, i: usize, above: &Lazy<'_, '_>) -> Result<Option<PlacedInstance>, String> {
        if let Some(done) = self.accepted.borrow().get(&(tier, cell.raw(), i)) {
            return Ok(done.clone());
        }
        let r = self.accept_uncached(tier, cell, i, above)?;
        self.accepted.borrow_mut().insert((tier, cell.raw(), i), r.clone());
        Ok(r)
    }

    fn accept_uncached(&self, tier: Tier, cell: TileId, i: usize, above: &Lazy<'_, '_>) -> Result<Option<PlacedInstance>, String> {
        let info = self.info(tier, cell);
        if info.capped {
            return Err(capped_error(cell, tier, info.spacing_m));
        }
        let kinds = self.p.table.kinds_of(tier);
        let rank = (i as f64 + 0.5) / info.n as f64;
        let (u, v) = stencil_uv(cell, tier, self.p.seed, i);
        let dir = self.candidate_dir(&info, u, v);
        let liquid = self.inputs.liquid_depth_m(dir)?;
        if !liquid.is_finite() || liquid > 0.0 {
            return Ok(None);
        }
        let lattice = self.lattice(tier, cell)?;
        let mut w = self.ungated(&kinds, &lattice, u, v, dir);
        if rank >= w.iter().sum::<f64>() {
            return Ok(None);
        }
        let (slope_cos, normal) = self.physical_slope(dir)?;
        Self::slope_gate(&kinds, &mut w, slope_cos);
        let s = w.iter().sum::<f64>().min(1.0);
        if s <= 0.0 || rank >= s {
            return Ok(None);
        }
        if above.get()?.iter().any(|a| self.chord_m(dir, a.dir) < a.footprint_m) {
            return Ok(None);
        }
        if self.border_loses(tier, cell, &info, (u, v), dir, rank) {
            return Ok(None);
        }
        // The kind, in id order by cumulative u_k / S.
        let pick = unit(hash_u64s(CELL_TAG, &[self.p.seed, cell.raw(), tier.class.tag(), u64::from(tier.sub), i as u64, PICK_TAG])) * s;
        let (mut acc, mut chosen) = (0.0f64, None);
        for (&x, &k) in w.iter().zip(&kinds) {
            if x <= 0.0 {
                continue;
            }
            chosen = Some(k);
            acc += x;
            if pick < acc {
                break;
            }
        }
        let Some(kind) = chosen else { return Ok(None) };
        let height_m = self.inputs.height_m(dir)?;
        if !height_m.is_finite() {
            return Ok(None);
        }
        let thin_rank = (rank / s).clamp(0.0, 1.0 - f64::EPSILON);
        let yaw = unit(hash_u64s(CELL_TAG, &[self.p.seed, cell.raw(), tier.class.tag(), u64::from(tier.sub), i as u64, YAW_TAG]));
        let rel = dir * (self.p.radius_m + height_m) - self.anchor(tier, cell)?;
        Ok(Some(PlacedInstance {
            kind_id: kind.id,
            tier,
            dir,
            height_m,
            slope_cos,
            normal,
            footprint_m: kind.footprint_m,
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
    if !(params.radius_m.is_finite() && params.radius_m > 0.0) {
        return Err(format!("the body's radius {} m is not a positive finite number", params.radius_m));
    }
    if let Some(why) = params.table.refusal(Some(params.materials)) {
        return Err(format!("the cover kind table is refused: {why}"));
    }
    for t in params.table.tiers().into_iter().filter(|t| *t <= tier) {
        let lvl = tier_level(params.radius_m, t);
        let n = 1u32 << lvl;
        let centre = TileId::new(Face(0), lvl, n / 2, n / 2).expect("a cell of the face");
        let spacing = params.table.tier_spacing_m(t);
        let count = libm::round(cell_spherical_area_m2(centre, params.radius_m) / (spacing * spacing));
        if count > MAX_CELL_CANDIDATES as f64 {
            return Err(capped_error(centre, t, spacing));
        }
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

/// `cover_density(d)` (ADR 0145 point 10): the density of every tier at `d`, one f64 function with `place`: the lattice interpolation of the tier's cell times the
/// distribution factor, the exact liquid and slope gates and the suppression by a higher-ranked footprint holding `d` (0 there).
pub fn cover_density(inputs: &dyn CoverInputs, params: CoverParams<'_>, d: Vec3) -> Result<Vec<CoverDensity>, String> {
    if let Some(last) = params.table.tiers().last() {
        check_params(params, *last)?;
    }
    let ev = Ev::new(inputs, params);
    let mut out = Vec::new();
    for tier in params.table.tiers() {
        let kinds = params.table.kinds_of(tier);
        let cell = TileId::from_direction(&TangentWarp, d, tier_level(params.radius_m, tier));
        let info = ev.info(tier, cell);
        if info.capped {
            return Err(capped_error(cell, tier, info.spacing_m));
        }
        let (_, s, t) = direction_to_face(&TangentWarp, d);
        let (u, v) = ((s - info.s0) / (info.s1 - info.s0), (t - info.t0) / (info.t1 - info.t0));
        let lattice = ev.lattice(tier, cell)?;
        let mut w = ev.ungated(&kinds, &lattice, u, v, d);
        let height = inputs.height_m(d)?;
        let liquid = inputs.liquid_depth_m(d)?;
        if !liquid.is_finite() || liquid > 0.0 || !height.is_finite() {
            w.iter_mut().for_each(|x| *x = 0.0);
        } else {
            let slope_cos = ev.physical_slope_cos(d)?;
            Ev::slope_gate(&kinds, &mut w, slope_cos);
            let above = ev.above(tier, Region { centre: d, radius_m: params.table.reach_above_m(tier) })?;
            if above.iter().any(|a| ev.chord_m(d, a.dir) < a.footprint_m) {
                w.iter_mut().for_each(|x| *x = 0.0);
            }
        }
        let total = w.iter().sum::<f64>().min(1.0);
        out.push(CoverDensity { tier, kinds: kinds.iter().map(|k| k.id).zip(w).collect(), total });
    }
    Ok(out)
}

/// The directions of `tier`'s stencil in `cell`, in index order (candidate `i` has rank `(i + 0.5) / len`): what `place` tests.
pub fn candidate_dirs(params: CoverParams<'_>, cell: TileId, tier: Tier) -> Vec<Vec3> {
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
    Ok(Ev::new(inputs, params).lattice(tier, cell)?.nodes.clone())
}

/// The key words of a placement cell's identity that this module owns (ADR 0145 point 7(a)): the table's hash, the surface material table's hash, the radius, the face mapping, the tier, the placement version and the
/// implementation. The callers fold GEN-221's identity and the regions' hash (7(b), 7(c)) beside them.
pub fn placement_identity_words(params: CoverParams<'_>, tier: Tier) -> Vec<u64> {
    vec![
        params.table.content_hash(),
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
