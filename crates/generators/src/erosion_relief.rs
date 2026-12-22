//! The local relief stage of the erosion field (GEN-230, GEN-231, GEN-234): the land split on the stored surface `B + L`, the crease share's pinned
//! detail, the ground without the relief `h_pre`, the point and node drivers, the relief `R` of the compiled plan, the shore and lake fade and the
//! safety net. A child module of `erosion`: it reads the field's private state.
//!
//! Every memo here is a pure cache keyed by the field's id: the same bits whether it held a value or not (GEN-230).

use super::ErosionField;
use crate::global::LatticeSource;
use crate::local_relief::{self, noise, stamps, LocalRelief, PointIn};
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{smoothstep, Face, Vec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

const MEMO_CAP: usize = 1 << 16;
const NODES: usize = local_relief::plan::MAX_RECIPES;
const NODE_PYRAMID_TILES_CAP: usize = 4096;
const MAX_NODE_CAP_TILES: usize = 32;
const NODE_FACE_LIPSCHITZ: f64 = 2.0;

/// One layer tile's node-product presence pyramid (GEN-203): level 0 holds one `u8` recipe mask per node (`node_product[r] > 0`),
/// pooled 2x2 by bitwise OR up to a 1x1 root so nested caps descend monotonically.
struct NodePyramidTile {
    tile_nodes: usize,
    levels: Vec<Vec<u8>>,
}

impl NodePyramidTile {
    fn from_leaves(tile_nodes: usize, leaves: Vec<u8>) -> NodePyramidTile {
        let mut levels = vec![leaves];
        let mut side = tile_nodes;
        while side > 1 {
            let next_side = side.div_ceil(2);
            let prev = levels.last().unwrap();
            let mut next = vec![0u8; next_side * next_side];
            for ny in 0..next_side {
                for nx in 0..next_side {
                    let mut m = 0u8;
                    for dy in 0..2 {
                        let py = ny * 2 + dy;
                        if py >= side {
                            continue;
                        }
                        for dx in 0..2 {
                            let px = nx * 2 + dx;
                            if px >= side {
                                continue;
                            }
                            m |= prev[py * side + px];
                        }
                    }
                    next[ny * next_side + nx] = m;
                }
            }
            levels.push(next);
            side = next_side;
        }
        NodePyramidTile { tile_nodes, levels }
    }

    fn level_side(&self, level: usize) -> usize {
        let mut s = self.tile_nodes;
        for _ in 0..level {
            s = s.div_ceil(2);
        }
        s
    }

    fn mask_at(&self, level: usize, x: usize, y: usize) -> u8 {
        let s = self.level_side(level);
        self.levels[level][y * s + x]
    }
}

fn node_products_mask(products: &[f64; NODES], count: usize) -> u8 {
    let mut m = 0u8;
    for (i, &v) in products.iter().enumerate().take(count) {
        if v > 0.0 || !v.is_finite() {
            m |= 1u8 << i;
        }
    }
    m
}

/// Sphere bounding centre and angular radius of a face box `[s0, s1] x [t0, t1]` on `face`.
fn face_box_cap(face: Face, s0: f64, t0: f64, s1: f64, t1: f64) -> (Vec3, f64) {
    let sc = 0.5 * (s0 + s1);
    let tc = 0.5 * (t0 + t1);
    let c = face_to_direction(&TangentWarp, face, sc, tc);
    let mut max_ang = 0.0f64;
    for (s, t) in [(s0, t0), (s1, t0), (s0, t1), (s1, t1)] {
        let d = face_to_direction(&TangentWarp, face, s, t);
        let ang = libm::acos(c.dot(d).clamp(-1.0, 1.0));
        if ang > max_ang {
            max_ang = ang;
        }
    }
    (c, max_ang)
}

fn caps_overlap(c1: Vec3, r1: f64, c2: Vec3, r2: f64) -> bool {
    let sum = r1 + r2;
    if sum >= core::f64::consts::PI {
        return true;
    }
    c1.dot(c2) >= libm::cos(sum) - 1e-12
}

type NodeMemo = (u64, HashMap<(u8, i64, i64), [f64; NODES]>);
type FallMemo = (u64, HashMap<(u8, i64, i64, u64), [f64; 2]>);
type BsplineBaseKey = (u64, u8, i64, i64);
struct BsplineBaseCache {
    next: usize,
    entries: [(BsplineBaseKey, [[f64; 4]; 4]); 8],
}

impl BsplineBaseCache {
    const fn empty() -> Self {
        Self { next: 0, entries: [((0, 0, i64::MIN, i64::MIN), [[0.0; 4]; 4]); 8] }
    }
    fn get(&self, key: BsplineBaseKey) -> Option<[[f64; 4]; 4]> {
        for &(k, p) in &self.entries {
            if k == key {
                return Some(p);
            }
        }
        None
    }
    fn insert(&mut self, key: BsplineBaseKey, p: [[f64; 4]; 4]) {
        self.entries[self.next] = (key, p);
        self.next = (self.next + 1) & 7;
    }
}

type BowlBoxKey = (u64, u64, u8, i64, i64);
type BowlCell = (i64, i64, f64);
type BowlBoxEntry = (BowlBoxKey, Vec<BowlCell>);
struct BowlBoxCache {
    next: usize,
    entries: [BowlBoxEntry; 8],
}

impl BowlBoxCache {
    fn empty() -> Self {
        Self { next: 0, entries: core::array::from_fn(|_| ((0, 0, 0, i64::MIN, i64::MIN), Vec::new())) }
    }
    fn lookup<R>(&self, key: BowlBoxKey, f: impl FnOnce(&[BowlCell]) -> R) -> Option<R> {
        for (k, cells) in &self.entries {
            if *k == key {
                return Some(f(cells));
            }
        }
        None
    }
    fn insert(&mut self, key: BowlBoxKey, cells: Vec<BowlCell>) {
        self.entries[self.next] = (key, cells);
        self.next = (self.next + 1) & 7;
    }
}

thread_local! {
    static NODE_MEMO: RefCell<NodeMemo> = RefCell::new((0, HashMap::new()));
    static FALL_MEMO: RefCell<FallMemo> = RefCell::new((0, HashMap::new()));
    static BSPLINE_BASE_MEMO: RefCell<BsplineBaseCache> = const { RefCell::new(BsplineBaseCache::empty()) };
    static BOWL_BOX_MEMO: RefCell<BowlBoxCache> = RefCell::new(BowlBoxCache::empty());
}

/// Seeds whose lithology the process keeps (a field per call on main builds a relief stage per call; TEST-252).
const LITHOLOGY_SEEDS: usize = 4;

/// The lithology of `seed` (the `hardness` driver's input), built once per process and seed: a pure function of the seed, so a field reads
/// the same bits from the shared value as from its own. Building it is a whole-sphere province lattice, which a field per plan, residency
/// pass or tile load would otherwise repeat on every build.
fn seed_lithology(seed: u64) -> Arc<crate::lithology::Lithology> {
    static SHARED: std::sync::Mutex<Vec<(u64, Arc<crate::lithology::Lithology>)>> = std::sync::Mutex::new(Vec::new());
    let mut held = SHARED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, l)) = held.iter().find(|(s, _)| *s == seed) {
        return l.clone();
    }
    let l = Arc::new(crate::lithology::Lithology::new(&crate::classes::ClassSource::new(seed), 8));
    if held.len() == LITHOLOGY_SEEDS {
        held.remove(0);
    }
    held.push((seed, l.clone()));
    l
}

/// The compiled relief of a field and the inputs it makes once (the seed's lithology for the `hardness` driver, and lazy node-product pyramid tiles).
pub struct ReliefStage {
    pub(super) lr: Arc<LocalRelief>,
    lithology: OnceLock<Arc<crate::lithology::Lithology>>,
    node_pyramid: RwLock<HashMap<(u8, u32, u32), Arc<NodePyramidTile>>>,
}

/// One read of the relief stage at a point (GEN-230, GEN-234), for tests and probes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReliefSample {
    /// The stored surface `B + L` (base and faded plain change), the split `f`, the ground without the relief.
    pub bl: f64,
    pub f: f64,
    pub h_pre: f64,
    /// The blended relief `R`, its proven point bounds `A_neg` and `A_pos`, the band, the fades and the lake's reach weight and level (NaN without a lake).
    pub r: f64,
    pub a_neg: f64,
    pub a_pos: f64,
    pub band: f64,
    pub s_sea: f64,
    pub s_lake: f64,
    pub w_r: f64,
    pub level: f64,
    /// Whether the point's own cell is the nearest bowl cell (`d = 0`).
    pub in_bowl: bool,
    /// The height before and after the net; the binds before it.
    pub h_nonet: f64,
    pub h: f64,
    pub bind_sea: bool,
    pub bind_lake: bool,
}

/// The face coordinates of `d` on the plane of `face` (the plane's continuation for a direction of a neighbouring face), `None` behind the face.
fn face_coords(face: Face, d: Vec3) -> Option<(f64, f64)> {
    let w = d.dot(face.normal());
    if w <= 0.0 || !w.is_finite() {
        return None;
    }
    let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
    Some((plane(d.dot(face.u_axis()) / w), plane(d.dot(face.v_axis()) / w)))
}

fn quintic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// The faces a point near a cube edge reads and their convex weights (GEN-230): the own face 1, a neighbouring face `1 - q(dist / 2)` within 2 cells
/// of `cells` a face edge from the edge, normalised to sum 1; `q` the smoothstep (C1) or, for the point drivers, the quintic (C2, GEN-231).
fn face_weights(d: Vec3, cells: f64, c2: bool) -> ([(Face, f64); 3], usize) {
    let (face, s, t) = direction_to_face(&TangentWarp, d);
    let (x, y) = ((s + 1.0) * 0.5 * cells, (t + 1.0) * 0.5 * cells);
    let beyond = 1.0 + 2.0 / cells;
    let neighbour = |so: f64, to: f64| direction_to_face(&TangentWarp, face_to_direction(&TangentWarp, face, so, to)).0;
    let q = |dist: f64| {
        let u = (dist / crate::erosion_layer::EDGE_BLEND_CELLS).min(1.0);
        1.0 - if c2 { quintic(u) } else { u * u * (3.0 - 2.0 * u) }
    };
    let mut out = [(face, 1.0), (face, 0.0), (face, 0.0)];
    let mut n = 1;
    let (dx, dy) = (x.min(cells - x), y.min(cells - y));
    if dx < crate::erosion_layer::EDGE_BLEND_CELLS {
        out[n] = (neighbour(if x < cells - x { -beyond } else { beyond }, t), q(dx));
        n += 1;
    }
    if dy < crate::erosion_layer::EDGE_BLEND_CELLS {
        out[n] = (neighbour(s, if y < cells - y { -beyond } else { beyond }), q(dy));
        n += 1;
    }
    let total: f64 = out[..n].iter().map(|f| f.1).sum();
    for f in out[..n].iter_mut() {
        f.1 /= total;
    }
    (out, n)
}

/// `smoothstep(0, band, x)` in the one evaluation form of GEN-234: 0 at and under 0, 1 from `band`.
fn shore_phi(x: f64, band: f64) -> f64 {
    if x <= 0.0 {
        0.0
    } else if x >= band {
        1.0
    } else {
        let t = x / band;
        t * t * (3.0 - 2.0 * t)
    }
}

impl ReliefStage {
    pub fn new(lr: Arc<LocalRelief>) -> ReliefStage {
        ReliefStage { lr, lithology: OnceLock::new(), node_pyramid: RwLock::new(HashMap::new()) }
    }
}

impl ErosionField<'_> {
    /// Turns the local relief of a recipe table on (GEN-230): needs the erosion layer (its sea level is the split's), refuses a second call; the relief's
    /// key (the version, the table's canonical bytes, the plan and the packs' hashes) enters the inputs hash and the implementation id ends in `+localrelief`.
    /// Without the call the field is today's, bit for bit.
    pub fn with_local_relief(mut self, lr: Arc<LocalRelief>) -> Result<Self, String> {
        if self.layer.is_none() {
            return Err("the local relief reads the erosion layer and its sea level: call with_layer first".into());
        }
        if self.local_relief.is_some() {
            return Err("the local relief is already on".into());
        }
        self.inputs = planet_core::hash::hash_u64s(0x6c6f_6372, &[self.inputs, lr.key()]);
        self.local_relief = Some(Arc::new(ReliefStage::new(lr)));
        Ok(self)
    }

    /// Compiles `table` for this field's seed, body and radius (GEN-232; the stamp ids supplied by `packs`) and turns the local relief on.
    pub fn with_relief_table(
        self,
        table: &planet_world_def::relief::ReliefTable,
        packs: &[Arc<stamps::StampPack>],
    ) -> Result<Self, String> {
        let lr = LocalRelief::compile(table, &self.body.0.to_string(), self.seed, self.radius_m, packs)?;
        self.with_local_relief(Arc::new(lr))
    }

    /// Whether the local relief is on.
    pub fn local_relief_on(&self) -> bool {
        self.local_relief.is_some()
    }

    /// The field's read reach in layer cells (GEN-231): the larger of its reach without recipes and `NODE_REACH_CELLS` where the relief is on.
    pub fn relief_read_reach_cells(&self) -> u32 {
        let without = (super::HALO_READ_REACH_CELLS).max(super::PIN_REACH_CELLS as u32);
        match (&self.local_relief, &self.layer) {
            (Some(st), Some((layer, _))) => {
                // a stamp tiling reads the point drivers at hex vertices up to a cell away, and their stencils 2 cells more
                let cell_m = self.radius_m * core::f64::consts::FRAC_PI_2 / layer.cells() as f64;
                let stamps = libm::ceil(st.lr.max_stamp_cell_m() / cell_m) as u32 + 3;
                without.max(local_relief::NODE_REACH_CELLS).max(stamps)
            }
            _ => without,
        }
    }

    /// Whether a layer edit at cell `(edit_face, edit_i, edit_j)` lies within `relief_read_reach_cells()` of `tile` (STRM-034, GEN-231).
    /// Used by commit invalidation and `TEST-243`: tiles within the reach are invalidated and rebuilt; tiles beyond it keep their key.
    pub fn layer_edit_reaches_tile(&self, tile: planet_core::TileId, edit_face: Face, edit_i: i64, edit_j: i64) -> bool {
        let Some((layer, _)) = &self.layer else { return false };
        let n = layer.cells() as f64;
        let reach = f64::from(self.relief_read_reach_cells());
        let tiles = f64::from(1u32 << tile.level());
        let x0 = f64::from(tile.x()) / tiles * n;
        let x1 = f64::from(tile.x() + 1) / tiles * n;
        let y0 = f64::from(tile.y()) / tiles * n;
        let y1 = f64::from(tile.y() + 1) / tiles * n;
        if edit_face == tile.face() {
            let (ex, ey) = (edit_i as f64 + 0.5, edit_j as f64 + 0.5);
            let dx = (ex - x1).max(x0 - ex).max(0.0);
            let dy = (ey - y1).max(y0 - ey).max(0.0);
            if dx <= reach && dy <= reach {
                return true;
            }
            if x0 > reach && x1 < n - reach && y0 > reach && y1 < n - reach {
                return false;
            }
        }
        let d_edit =
            face_to_direction(&TangentWarp, edit_face, 2.0 * (edit_i as f64 + 0.5) / n - 1.0, 2.0 * (edit_j as f64 + 0.5) / n - 1.0);
        if let Some((s, t)) = face_coords(tile.face(), d_edit) {
            let (ex, ey) = ((s + 1.0) * 0.5 * n, (t + 1.0) * 0.5 * n);
            let dx = (ex - x1).max(x0 - ex).max(0.0);
            let dy = (ey - y1).max(y0 - ey).max(0.0);
            if dx <= reach && dy <= reach {
                return true;
            }
        }
        // For cross-face edits, check symmetrically in edit_face coordinates (avoids gnomonic shear inflating edge-parallel distance)
        // and conservatively by spherical cap overlap with read_reach_rad().
        if edit_face != tile.face() {
            let s0 = -1.0 + 2.0 * x0 / n;
            let s1 = -1.0 + 2.0 * x1 / n;
            let t0 = -1.0 + 2.0 * y0 / n;
            let t1 = -1.0 + 2.0 * y1 / n;
            let (tc, tr) = face_box_cap(tile.face(), s0, t0, s1, t1);
            if tc.angle_to(d_edit) <= tr + crate::height::HeightField::read_reach_rad(self) {
                return true;
            }
            let (mut bx0, mut bx1, mut by0, mut by1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            let mut any = false;
            for (cs, ct) in [(s0, t0), (s1, t0), (s0, t1), (s1, t1)] {
                let cd = face_to_direction(&TangentWarp, tile.face(), cs, ct);
                if let Some((es, et)) = face_coords(edit_face, cd) {
                    let (cx, cy) = ((es + 1.0) * 0.5 * n, (et + 1.0) * 0.5 * n);
                    bx0 = bx0.min(cx);
                    bx1 = bx1.max(cx);
                    by0 = by0.min(cy);
                    by1 = by1.max(cy);
                    any = true;
                }
            }
            if any {
                let (ex, ey) = (edit_i as f64 + 0.5, edit_j as f64 + 0.5);
                let dx = (ex - bx1).max(bx0 - ex).max(0.0);
                let dy = (ey - by1).max(by0 - ey).max(0.0);
                if dx <= reach && dy <= reach {
                    return true;
                }
            }
        }
        false
    }

    /// The base composed as GEN-099 composes it with `detail`: `e + detail`, or `m + k (e - m) + k detail` with the channels (`km` their read).
    fn relief_base(e: f64, detail: f64, km: Option<(f64, f64)>) -> f64 {
        match km {
            None => e + detail,
            Some((k, m)) => m + k * (e - m) + k * detail,
        }
    }

    /// GEN-205's blended change from the two reads, as `compose_with` blends them (the same arithmetic).
    fn relief_blended_change(&self, dir: Vec3, plain: f64, smoothed: f64, fade: f64) -> f64 {
        if !self.smooth_read || fade <= 0.0 || smoothed.to_bits() == plain.to_bits() {
            plain
        } else {
            let w = self.halo_weight(dir);
            if w >= 1.0 {
                smoothed
            } else if w <= 0.0 {
                plain
            } else {
                plain + w * (smoothed - plain)
            }
        }
    }

    /// The ground without the relief on the plain read at `dir` (GEN-205's wet test in a world with recipes): the base, the crease share's pinned detail
    /// and the faded plain change, no halo weight.
    pub(super) fn relief_plain_surface(&self, dir: Vec3) -> f64 {
        let (Some((layer, sea)), Some(_)) = (&self.layer, &self.local_relief) else { return f64::NAN };
        let e = self.base_via_c(&self.src, dir, true);
        let plain = match layer.change_pair(dir) {
            Ok((p, _)) => p,
            Err(er) => {
                self.fail_text(&er);
                return f64::NAN;
            }
        };
        let km = self.relief_channels.as_ref().map(|r| r.at(dir));
        let fade = crate::erosion_layer::coast_fade(e, *sea);
        let bl = Self::relief_base(e, 0.0, km) + fade * plain;
        let f = smoothstep(*sea, *sea + local_relief::RELIEF_SPLIT_M, bl);
        let crease = if f >= 1.0 { 0.0 } else { (1.0 - f) * self.pinned_detail_via_c(&self.src, dir, true).1 };
        Self::relief_base(e, crease, km) + fade * plain
    }

    /// One read of the relief stage at `dir` through the full source. For tests and probes.
    #[doc(hidden)]
    pub fn relief_sample_at(&self, dir: Vec3) -> ReliefSample {
        self.relief_sample(&self.src, dir, true)
    }

    /// Band-limited read of the relief stage at `dir` for spacing `spacing_m` (GEN-236), returning `(h_own, h_parent)`. For tests and probes.
    #[doc(hidden)]
    pub fn relief_sample_band_at(&self, dir: Vec3, spacing_m: f64, want_parent: bool) -> (f64, f64) {
        self.relief_sample_band(&self.src, dir, true, spacing_m, want_parent)
    }

    /// SPIKE-169 (throwaway): the recipe-carried material term at `dir` ([`LocalRelief::spike_material_term`]) times the land split `f`; 0 where the
    /// stage draws no relief (under the sea, in a full bowl, a field without recipes). The shore fade `F` is not applied (an omission of the prototype).
    pub(super) fn spike_material_term_at(&self, dir: Vec3, step_m: f64, carried: &[f64; NODES], c: f64) -> f64 {
        let (Some((layer, sea)), Some(stage)) = (&self.layer, &self.local_relief) else { return 0.0 };
        let sea = *sea;
        let src = &self.src;
        let e = self.base_via_c(src, dir, true);
        let Ok((plain, smoothed)) = layer.change_pair(dir) else { return 0.0 };
        let km = self.relief_channels.as_ref().map(|r| r.at(dir));
        let fade = crate::erosion_layer::coast_fade(e, sea);
        let bl = Self::relief_base(e, 0.0, km) + fade * plain;
        let f = smoothstep(sea, sea + local_relief::RELIEF_SPLIT_M, bl);
        if f <= 0.0 {
            return 0.0;
        }
        let crease = if f >= 1.0 { 0.0 } else { (1.0 - f) * self.pinned_detail_via_c(src, dir, true).1 };
        let h_pre = Self::relief_base(e, crease, km) + fade * self.relief_blended_change(dir, plain, smoothed, fade);
        if h_pre <= sea || !h_pre.is_finite() {
            return 0.0;
        }
        if let Some((level, w_r, _, _)) = self.relief_nearest_bowl(dir) {
            if w_r >= 1.0 && h_pre <= level {
                return 0.0;
            }
        }
        let Ok(pt) = self.relief_point(stage, dir, bl - sea) else { return 0.0 };
        let fall = |face: u8, cell: f64, i: i64, j: i64| self.relief_hex_fall(Face(face), cell, i, j);
        f * stage.lr.spike_material_term(&pt, &fall, step_m, carried, c)
    }

    /// SPIKE-169 (throwaway): the prototype's carried weights (stamp recipes 1, noise recipes `PLANET_SPIKE_MRT_NOISE`, default 0).
    pub(super) fn spike_carried(&self) -> Option<[f64; NODES]> {
        let stage = self.local_relief.as_ref()?;
        let noise = std::env::var("PLANET_SPIKE_MRT_NOISE").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        Some(stage.lr.spike_carried(1.0, noise))
    }

    /// Band-limited relief stage at `dir` for vertex spacing `spacing_m` (GEN-236), returning `(h_own, h_parent)` in one pass.
    /// When `want_parent` is false, the second element is `0.0`.
    /// Coarse early-out: when every term of every recipe has `band_weight == 0` at `spacing_m`, skips lake/driver/lattice/relief reads and returns `(h_pre, h_pre)`.
    pub(super) fn relief_sample_band(
        &self,
        src: &dyn LatticeSource,
        dir: Vec3,
        cached: bool,
        spacing_m: f64,
        want_parent: bool,
    ) -> (f64, f64) {
        let (Some((layer, sea)), Some(stage)) = (&self.layer, &self.local_relief) else {
            return (f64::NAN, f64::NAN);
        };
        let sea = *sea;
        let e = self.base_via_c(src, dir, cached);
        let (plain, smoothed) = match layer.change_pair(dir) {
            Ok(p) => p,
            Err(er) => {
                self.fail_text(&er);
                return (f64::NAN, f64::NAN);
            }
        };
        let km = self.relief_channels.as_ref().map(|r| r.at(dir));
        let fade = crate::erosion_layer::coast_fade(e, sea);
        let bl = Self::relief_base(e, 0.0, km) + fade * plain;
        let f = smoothstep(sea, sea + local_relief::RELIEF_SPLIT_M, bl);
        // Bit-exact skip: on land above `sea + RELIEF_SPLIT_M`, `f == 1.0` so `(1.0 - f) * pinned == 0.0` (no crease octaves or 4-centre pin needed).
        let crease = if f >= 1.0 { 0.0 } else { (1.0 - f) * self.pinned_detail_via_c(src, dir, cached).1 };
        let h_pre = Self::relief_base(e, crease, km) + fade * self.relief_blended_change(dir, plain, smoothed, fade);
        if f <= 0.0 || h_pre <= sea || !h_pre.is_finite() {
            return (h_pre, if want_parent { h_pre } else { 0.0 });
        }
        // Coarse early-out (GEN-236): zero active relief terms -> skip lake search, point drivers, lattice reads and relief evaluation.
        if !stage.lr.has_active_terms(spacing_m) {
            return (h_pre, if want_parent { h_pre } else { 0.0 });
        }
        let lake = self.relief_nearest_bowl(dir);
        if let Some((level, w_r, _, _)) = lake {
            if w_r >= 1.0 && h_pre <= level {
                return (h_pre, if want_parent { h_pre } else { 0.0 });
            }
        }
        let pt = match self.relief_point(stage, dir, bl - sea) {
            Ok(p) => p,
            Err(er) => {
                self.fail_text(&er);
                return (f64::NAN, f64::NAN);
            }
        };
        let fall = |face: u8, cell: f64, i: i64, j: i64| self.relief_hex_fall(Face(face), cell, i, j);
        let (rel, r_parent) = stage.lr.relief_band(&pt, &fall, spacing_m, want_parent);
        let band = local_relief::SHORE_BAND_MIN_M.max(local_relief::SHORE_BAND_FACTOR * rel.a_neg);
        let s_sea = shore_phi(h_pre - sea, band);
        let s_lake = match lake {
            Some((level, w_r, _, _)) => 1.0 - w_r * (1.0 - shore_phi(h_pre - level, band)),
            None => 1.0,
        };
        let s_river = 1.0;
        let big_f = s_sea * s_lake * s_river;
        let apply_net = |r_val: f64| -> f64 {
            let h_nonet = h_pre + big_f * f * r_val;
            if !h_nonet.is_finite() {
                self.fail_text("local relief produced a non-finite height before the safety net");
                return f64::NAN;
            }
            let mut h = h_nonet.max(h_pre.min(sea));
            if let Some((level, w_r, _, _)) = lake {
                if w_r > 0.0 {
                    h = if w_r >= 1.0 { h.max(h_pre.min(level)) } else { h + w_r * (h_pre.min(level) - h).max(0.0) };
                }
            }
            if !h.is_finite() {
                self.fail_text("local relief produced a non-finite height after the safety net");
                return f64::NAN;
            }
            h
        };
        let h_own = apply_net(rel.r);
        let h_parent = if !want_parent {
            0.0
        } else if !stage.lr.has_active_terms(2.0 * spacing_m) {
            // Exact fixed point matching the parent tile's coarse early-out bit for bit.
            h_pre
        } else {
            apply_net(r_parent)
        };
        (h_own, h_parent)
    }

    /// The relief stage at `dir` (GEN-230, GEN-234): `h = h_pre + F f R`, then the net `h += w max(0, min(h_pre, level) - h)`.
    pub(super) fn relief_sample(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> ReliefSample {
        let nan = ReliefSample { h: f64::NAN, ..ReliefSample::default() };
        let (Some((layer, sea)), Some(stage)) = (&self.layer, &self.local_relief) else { return nan };
        let sea = *sea;
        let e = self.base_via_c(src, dir, cached);
        let (plain, smoothed) = match layer.change_pair(dir) {
            Ok(p) => p,
            Err(er) => {
                self.fail_text(&er);
                return nan;
            }
        };
        let km = self.relief_channels.as_ref().map(|r| r.at(dir));
        let fade = crate::erosion_layer::coast_fade(e, sea);
        let bl = Self::relief_base(e, 0.0, km) + fade * plain;
        let f = smoothstep(sea, sea + local_relief::RELIEF_SPLIT_M, bl);
        let crease = if f >= 1.0 { 0.0 } else { (1.0 - f) * self.pinned_detail_via_c(src, dir, cached).1 };
        let h_pre = Self::relief_base(e, crease, km) + fade * self.relief_blended_change(dir, plain, smoothed, fade);
        let mut out = ReliefSample { bl, f, h_pre, level: f64::NAN, h_nonet: h_pre, h: h_pre, ..ReliefSample::default() };
        // `R` is skipped where `f = 0` or `F = 0` (at and under the sea `s_sea = 0`): exactly the ground without the relief
        if f <= 0.0 || h_pre <= sea || !h_pre.is_finite() {
            return out;
        }
        let lake = self.relief_nearest_bowl(dir);
        if let Some((level, w_r, _, in_bowl)) = lake {
            out.level = level;
            out.w_r = w_r;
            out.in_bowl = in_bowl;
            if w_r >= 1.0 && h_pre <= level {
                out.s_lake = 0.0;
                return out;
            }
        }
        let pt = match self.relief_point(stage, dir, bl - sea) {
            Ok(p) => p,
            Err(er) => {
                self.fail_text(&er);
                return nan;
            }
        };
        let fall = |face: u8, cell: f64, i: i64, j: i64| self.relief_hex_fall(Face(face), cell, i, j);
        let rel = stage.lr.relief(&pt, &fall);
        let band = local_relief::SHORE_BAND_MIN_M.max(local_relief::SHORE_BAND_FACTOR * rel.a_neg);
        let s_sea = shore_phi(h_pre - sea, band);
        let s_lake = match lake {
            Some((level, w_r, _, _)) => 1.0 - w_r * (1.0 - shore_phi(h_pre - level, band)),
            None => 1.0,
        };
        let s_river = 1.0;
        let big_f = s_sea * s_lake * s_river;
        let h_nonet = h_pre + big_f * f * rel.r;
        // Record any non-finite relief height before the safety net's `max` (f64::max would otherwise hide NaN).
        if !h_nonet.is_finite() {
            self.fail_text("local relief produced a non-finite height before the safety net");
            return nan;
        }
        let mut h = h_nonet;
        h = h.max(h_pre.min(sea));
        if let Some((level, w_r, _, _)) = lake {
            if w_r > 0.0 {
                out.bind_lake = h_pre >= level && h_nonet < level;
                h = if w_r >= 1.0 { h.max(h_pre.min(level)) } else { h + w_r * (h_pre.min(level) - h).max(0.0) };
            }
        }
        if !h.is_finite() {
            self.fail_text("local relief produced a non-finite height after the safety net");
            return nan;
        }
        out.bind_sea = h_pre >= sea && h_nonet < sea;
        out.r = rel.r;
        out.a_neg = rel.a_neg;
        out.a_pos = rel.a_pos;
        out.band = band;
        out.s_sea = s_sea;
        out.s_lake = s_lake;
        out.h_nonet = h_nonet;
        out.h = h;
        out
    }

    /// Evaluates the local relief recipe weights `w_i` and shares `s_i` at `dir` using the field's true point drivers and node-product lattice (GEN-231, TEST-245).
    #[doc(hidden)]
    pub fn relief_weights_and_shares_at(&self, dir: Vec3) -> Result<([f64; NODES], [f64; NODES]), String> {
        let (Some((layer, sea)), Some(stage)) = (&self.layer, &self.local_relief) else {
            return Err("relief_weights_and_shares_at requires a layer and local relief".into());
        };
        let e = self.base_via_c(&self.src, dir, true);
        let (plain, _) = layer.change_pair(dir)?;
        let km = self.relief_channels.as_ref().map(|r| r.at(dir));
        let bl = Self::relief_base(e, 0.0, km) + crate::erosion_layer::coast_fade(e, *sea) * plain;
        let pt = self.relief_point(stage, dir, bl - *sea)?;
        let w = stage.lr.weights_with_breakup(&pt.lattice, pt.slope_deg, pt.curvature, pt.breakup);
        Ok((w, stage.lr.shares(&w)))
    }

    /// Evaluates the local relief recipe shares `s_i` at `dir` using the field's true point drivers and node-product lattice (GEN-231, TEST-245).
    #[doc(hidden)]
    pub fn relief_shares_at(&self, dir: Vec3) -> Result<[f64; NODES], String> {
        Ok(self.relief_weights_and_shares_at(dir)?.1)
    }

    /// The point drivers at `dir` (GEN-231): the tangent gradient (metres per metre) and the Laplacian (1/m) of the driver surface `B_s + L_s`, each
    /// face's analytic values blended by the quintic face weights near a cube edge.
    pub fn relief_point_drivers(&self, dir: Vec3) -> Result<(Vec3, f64), String> {
        let Some((layer, _)) = &self.layer else { return Err("the point drivers read the erosion layer".into()) };
        let (faces, n) = face_weights(dir, layer.cells() as f64, true);
        let (mut g, mut lap) = (Vec3::new(0.0, 0.0, 0.0), 0.0);
        for &(face, w) in &faces[..n] {
            let (_, gb, lb) = self.relief_bspline_base(face, dir)?;
            let (_, gl, ll) = layer.smoothed_on_face(face, dir)?;
            g = g + (gb + gl) * w;
            lap += w * (lb + ll);
        }
        let r = self.radius_m;
        Ok((g * (1.0 / r), lap / (r * r)))
    }

    /// The scalar driver surface `B_s + L_s` on `face` at `dir`, plus its analytic tangent gradient (metres per metre) and Laplacian (1/m), for TEST-240's 1e-9 identity check.
    #[doc(hidden)]
    pub fn relief_driver_surface_on_face(&self, face: Face, dir: Vec3) -> Result<(f64, Vec3, f64), String> {
        let Some((layer, _)) = &self.layer else { return Err("the point drivers read the erosion layer".into()) };
        let (vb, gb, lb) = self.relief_bspline_base(face, dir)?;
        let (vl, gl, ll) = layer.smoothed_on_face(face, dir)?;
        let r = self.radius_m;
        Ok((vb + vl, (gb + gl) * (1.0 / r), (lb + ll) / (r * r)))
    }

    /// `B_s` of `face` at `dir` (GEN-231): the cubic B-spline of the bake's 4 x 4 lattice stencil on the face's plane (ghost nodes beyond the edge read
    /// as `c1_node` reads them; relief channels `m + k (e - m)` applied at the stencil nodes when active), with its tangent gradient in metres per radian
    /// and its Laplacian in metres per radian squared. Drivers only.
    fn relief_bspline_base(&self, face: Face, dir: Vec3) -> Result<(f64, Vec3, f64), String> {
        let (s, t) = face_coords(face, dir).ok_or_else(|| format!("direction {dir:?} is behind face {}", face.0))?;
        let res = self.src.res();
        let half = f64::from(res) * 0.5;
        let (x, y) = ((s + 1.0) * half, (t + 1.0) * half);
        let (fi, fj) = (libm::floor(x), libm::floor(y));
        let (tu, tv) = (x - fi, y - fj);
        let (i0, j0) = (fi as i64 - 1, fj as i64 - 1);
        let key = (self.id, face.0, i0, j0);
        let p = match BSPLINE_BASE_MEMO.with(|m| m.borrow().get(key)) {
            Some(cached) => cached,
            None => {
                let mut filled = [[0.0f64; 4]; 4];
                for (r, row) in filled.iter_mut().enumerate() {
                    for (c, v) in row.iter_mut().enumerate() {
                        let (ni, nj) = (i0 + c as i64, j0 + r as i64);
                        let e = crate::global::c1_node(&self.src, &TangentWarp, face, ni, nj).map_err(|e| format!("{e:?}"))?;
                        *v = match &self.relief_channels {
                            None => e,
                            Some(rc) => {
                                let nd = face_to_direction(&TangentWarp, face, ni as f64 / half - 1.0, nj as f64 / half - 1.0);
                                let (k, m) = rc.at(nd);
                                m + k * (e - m)
                            }
                        };
                    }
                }
                BSPLINE_BASE_MEMO.with(|m| m.borrow_mut().insert(key, filled));
                filled
            }
        };
        let (v, gx, gy, lxx, lyy, lxy) = crate::erosion_layer::bspline_value_gradient_lap(&p, tu, tv);
        // Exact analytic tangent vectors d(dir)/dx and d(dir)/dy for TangentWarp (radians per bake cell).
        let w = dir.dot(face.normal());
        let (eu, ev) = (face.u_axis(), face.v_axis());
        let (du, dv) = (dir.dot(eu), dir.dot(ev));
        let (u, v_coord) = (du / w, dv / w);
        let k = core::f64::consts::FRAC_PI_4 / half;
        let a = (eu - dir * du) * (w * k * (1.0 + u * u));
        let b = (ev - dir * dv) * (w * k * (1.0 + v_coord * v_coord));
        let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b));
        let det = aa * bb - ab * ab;
        let (al, be) = ((gx * bb - gy * ab) / det, (gy * aa - gx * ab) / det);
        Ok((v, a * al + b * be, (bb * lxx - 2.0 * ab * lxy + aa * lyy) / det))
    }

    /// The relief's inputs at `dir` (GEN-231): the point drivers, the lattice read of the node products and the stamps' face planes.
    fn relief_point(&self, stage: &ReliefStage, dir: Vec3, height_over_sea_m: f64) -> Result<PointIn, String> {
        let Some((layer, _)) = &self.layer else { return Err("the relief reads the erosion layer".into()) };
        let cells = layer.cells() as f64;
        let (grad, curvature) = self.relief_point_drivers(dir)?;
        let slope_deg = libm::atan(grad.length()).to_degrees();
        let r = self.radius_m;
        let p = [dir.x * r, dir.y * r, dir.z * r];
        let (faces, n) = face_weights(dir, cells, false);
        let mut lattice = [0.0; NODES];
        let k = r * core::f64::consts::FRAC_PI_4;
        let turn = stamps::HEX_TURN_DEG.to_radians();
        let (cs, sn) = (libm::cos(turn), libm::sin(turn));
        let mut planes = [(0u8, [0.0; 2], 0.0); 3];
        for (m, &(face, w)) in faces[..n].iter().enumerate() {
            let read = self.relief_lattice_on_face(stage, face, dir, p)?;
            for (l, v) in lattice.iter_mut().zip(read) {
                *l += w * v;
            }
            let (s, t) = face_coords(face, dir).ok_or("a cross-fade face behind the point")?;
            let (px, py) = (s * k, t * k);
            planes[m] = (face.0, [px * cs - py * sn, px * sn + py * cs], w);
        }
        let breakup = if stage.lr.plan().has_point_breakup() { crate::surface_material::breakup(dir, self.radius_m) } else { 0.5 };
        Ok(PointIn {
            p,
            d: [dir.x, dir.y, dir.z],
            grad: [grad.x, grad.y, grad.z],
            slope_deg,
            curvature,
            height_over_sea_m,
            breakup,
            lattice,
            faces: planes,
            nfaces: n,
        })
    }

    /// The lattice read of one face at `dir` (GEN-231): the node products over 3 x 3 nodes by the quadratic B-spline at the point displaced by a noise of
    /// its own (at most `NODE_JITTER` node spacings).
    fn relief_lattice_on_face(&self, stage: &ReliefStage, face: Face, dir: Vec3, p: [f64; 3]) -> Result<[f64; NODES], String> {
        let Some((layer, _)) = &self.layer else { return Err("the lattice reads the erosion layer".into()) };
        let n = layer.cells() as f64;
        let stride = local_relief::NODE_STRIDE_CELLS as f64;
        let (s, t) = face_coords(face, dir).ok_or("a lattice face behind the point")?;
        let (mut x, mut y) = (((s + 1.0) * 0.5 * n - 0.5) / stride, ((t + 1.0) * 0.5 * n - 0.5) / stride);
        let node_m = stride * self.radius_m * core::f64::consts::FRAC_PI_2 / n;
        let salt = noise::salt(self.seed, 0, 0x6a69_7474);
        let nb = noise::PERLIN_VALUE_BOUND;
        let amp = 0.5 + 0.5 * noise::perlin_world(p, 3.4 * node_m, 30, salt ^ 3).0 / nb;
        x += local_relief::NODE_JITTER * amp * noise::perlin_world(p, 2.0 * node_m, 28, salt ^ 1).0 / nb;
        y += local_relief::NODE_JITTER * amp * noise::perlin_world(p, 2.0 * node_m, 29, salt ^ 2).0 / nb;
        let (ic, jc) = (libm::round(x), libm::round(y));
        let (tx, ty) = (x - ic, y - jc);
        let bs = |t: f64| [0.5 * (0.5 - t) * (0.5 - t), 0.75 - t * t, 0.5 * (0.5 + t) * (0.5 + t)];
        let (wx, wy) = (bs(tx), bs(ty));
        let mut out = [0.0; NODES];
        for (b, wyb) in wy.iter().enumerate() {
            for (a, wxa) in wx.iter().enumerate() {
                let rec = self.relief_node(stage, face, ic as i64 + a as i64 - 1, jc as i64 + b as i64 - 1);
                let w = wxa * wyb;
                for (o, v) in out.iter_mut().zip(rec) {
                    *o += w * v;
                }
            }
        }
        Ok(out)
    }

    /// The node products at node `(i, j)` of `face`'s lattice (GEN-231): the drivers at the direction of the node's layer cell centre (on the face's
    /// plane, continued beyond its edge), a function of the world definition and the node alone; this thread keeps them.
    fn relief_node(&self, stage: &ReliefStage, face: Face, i: i64, j: i64) -> [f64; NODES] {
        let key = (face.0, i, j);
        if let Some(v) = NODE_MEMO.with(|m| {
            let m = m.borrow();
            if m.0 == self.id {
                m.1.get(&key).copied()
            } else {
                None
            }
        }) {
            return v;
        }
        let Some((layer, sea)) = &self.layer else { return [0.0; NODES] };
        let n = layer.cells() as f64;
        let stride = local_relief::NODE_STRIDE_CELLS;
        let (ci, cj) = ((i * stride) as f64, (j * stride) as f64);
        let d = face_to_direction(&TangentWarp, face, 2.0 * (ci + 0.5) / n - 1.0, 2.0 * (cj + 0.5) / n - 1.0);
        let lr = &stage.lr;
        let mut nd = [f64::NAN; local_relief::plan::DRIVERS];
        let mut failed = false;
        let needs_height = lr.reads_driver(2);
        let needs_climate = lr.reads_driver(3) || lr.reads_driver(4);
        if needs_height || needs_climate {
            let e = self.base_via_c(&self.src, d, true);
            let km = self.relief_channels.as_ref().map(|r| r.at(d));
            let bl = match layer.change_pair(d) {
                Ok((plain, _)) => Self::relief_base(e, 0.0, km) + crate::erosion_layer::coast_fade(e, *sea) * plain,
                Err(er) => {
                    self.fail_text(&er);
                    failed = true;
                    f64::NAN
                }
            };
            if needs_height {
                nd[2] = bl - sea;
            }
            if needs_climate {
                match crate::global::read_direction(&crate::climate::SeaLevelLattice(&self.src), &TangentWarp, d) {
                    Ok(s) => {
                        nd[3] = f64::from(s.temperature_c) - crate::global::lapse_c(bl);
                        nd[4] = f64::from(s.precipitation_mm);
                    }
                    Err(er) => {
                        self.fail(&er);
                        failed = true;
                    }
                }
            }
        }
        if lr.reads_driver(5) {
            let lith = stage.lithology.get_or_init(|| seed_lithology(self.seed));
            nd[5] = lith.hardness(d);
        }
        let (mut soil, mut moisture, mut erosion, mut fill) = (crate::drivers::NEUTRAL_SOIL_M, crate::drivers::NEUTRAL_MOISTURE, 0.0, 0.0);
        if let Some(ch) = &self.channels {
            let mut rd = |r: Result<Option<f32>, String>| match r {
                Ok(v) => v.filter(|x| x.is_finite()).map(f64::from),
                Err(er) => {
                    self.fail_text(&er);
                    failed = true;
                    None
                }
            };
            if lr.reads_driver(6) {
                if let Some(x) = rd(ch.deposited_depth_m(d)) {
                    soil = x;
                }
            }
            if lr.reads_driver(7) {
                if let Some(m) = rd(ch.moisture(d)) {
                    moisture = m;
                } else if let Some(a) = rd(ch.area_log2_cells(d)) {
                    moisture = crate::drivers::wetness_of_area_log2(a);
                }
            }
            if lr.reads_driver(8) {
                if let Some(x) = rd(ch.erosion_depth_m(d)) {
                    erosion = x;
                }
            }
            if lr.reads_driver(9) {
                if let Some(x) = rd(ch.fill_depth_m(d)) {
                    fill = x;
                }
            }
        }
        nd[6] = soil;
        nd[7] = moisture;
        nd[8] = erosion;
        nd[9] = fill;
        if lr.reads_driver(10) {
            nd[10] = noise::unit(noise::hash3(i, j, i64::from(face.0), noise::salt(self.seed, 0, 0x6e6f_6465)));
        }
        let b_node = if lr.plan().has_node_breakup() { crate::surface_material::breakup(d, self.radius_m) } else { 0.5 };
        let v = lr.node_products_with(&nd, b_node);
        if !failed && v.iter().all(|x| x.is_finite()) {
            NODE_MEMO.with(|m| {
                let mut m = m.borrow_mut();
                if m.0 != self.id || m.1.len() >= MEMO_CAP {
                    m.0 = self.id;
                    m.1.clear();
                }
                m.1.insert(key, v);
            });
        }
        v
    }

    /// The unit face-plane fall vector at hex vertex `(i, j)` of a stamp tiling of cell `cell_m` on `face` (rotated face plane): the driver surface's
    /// downhill direction at the vertex, turned a little by a hash so flat ground has a direction; this thread keeps it.
    pub(super) fn relief_hex_fall(&self, face: Face, cell_m: f64, i: i64, j: i64) -> [f64; 2] {
        let key = (face.0, i, j, cell_m.to_bits());
        if let Some(v) = FALL_MEMO.with(|m| {
            let m = m.borrow();
            if m.0 == self.id {
                m.1.get(&key).copied()
            } else {
                None
            }
        }) {
            return v;
        }
        let pl = stamps::hex_vertex(i, j, cell_m);
        let turn = stamps::HEX_TURN_DEG.to_radians();
        let (c, s) = (libm::cos(turn), libm::sin(turn));
        let (x, y) = (pl[0] * c + pl[1] * s, -pl[0] * s + pl[1] * c);
        let k = self.radius_m * core::f64::consts::FRAC_PI_4;
        let vd = face_to_direction(&TangentWarp, face, x / k, y / k);
        let g = match self.relief_point_drivers(vd) {
            Ok((g, _)) => g,
            Err(er) => {
                self.fail_text(&er);
                return [f64::NAN, f64::NAN];
            }
        };
        let (gu, gv) = (g.dot(face.u_axis()), g.dot(face.v_axis()));
        let (gx, gy) = (gu * c - gv * s, gu * s + gv * c);
        let h = noise::hash3(i, j, i64::from(face.0), noise::salt(self.seed, 0, 0x0066_616c));
        let ang = noise::unit(h) * core::f64::consts::TAU;
        let (fx, fy) = (-gx + 0.03 * libm::cos(ang), -gy + 0.03 * libm::sin(ang));
        let l = libm::sqrt(fx * fx + fy * fy);
        let out = [fx / l, fy / l];
        if out[0].is_finite() && out[1].is_finite() {
            FALL_MEMO.with(|m| {
                let mut m = m.borrow_mut();
                if m.0 != self.id || m.1.len() >= MEMO_CAP {
                    m.0 = self.id;
                    m.1.clear();
                }
                m.1.insert(key, out);
            });
        }
        out
    }

    /// The nearest bowl cell's lake within `LAKE_REACH_CELLS` of `dir` (GEN-234): its level, the reach weight `w_r`, the distance `d` in layer cells
    /// to the cell's square and whether `d = 0`. Every face whose grid lies within `LAKE_REACH_CELLS` of `dir` is searched in that face's own cell
    /// coordinates so distance and tie-breaking are symmetric across cube edges and corners; a tie of distance takes the lower level, then face/cell order.
    pub fn relief_nearest_bowl(&self, dir: Vec3) -> Option<(f64, f64, f64, bool)> {
        let halo = self.halo.as_ref()?;
        let lakes = halo.lakes()?;
        let n = lakes.cells() as i64;
        let nf = n as f64;
        let reach_f = local_relief::LAKE_REACH_CELLS;
        let reach = reach_f as i64;
        let rev = lakes.cull_revision();
        let (own_face, own_s, own_t) = direction_to_face(&TangentWarp, dir);
        let (own_x, own_y) = ((own_s + 1.0) * 0.5 * nf, (own_t + 1.0) * 0.5 * nf);
        // Fast path away from cube edges: only `own_face` can lie within `reach_f` cells of `dir`.
        let near_edge = own_x < reach_f + 1.0 || own_x > nf - reach_f - 1.0 || own_y < reach_f + 1.0 || own_y > nf - reach_f - 1.0;
        let mut best: Option<(f64, f64, u8, i64, i64)> = None;
        let mut scan_face = |face: Face, x: f64, y: f64| {
            if x < -reach_f || x > nf + reach_f || y < -reach_f || y > nf + reach_f {
                return;
            }
            let (i0, j0) = (libm::floor(x) as i64, libm::floor(y) as i64);
            let (ci_lo, ci_hi) = ((i0 - reach).max(0), (i0 + reach).min(n - 1));
            let (cj_lo, cj_hi) = ((j0 - reach).max(0), (j0 + reach).min(n - 1));
            if ci_lo > ci_hi || cj_lo > cj_hi {
                return;
            }
            let f = face.0;
            let key = (halo.id(), rev, f, i0, j0);
            let mut apply_cells = |cells: &[BowlCell]| {
                for &(ci, cj, level_m) in cells {
                    let dx = (ci as f64 - x).max(x - (ci + 1) as f64).max(0.0);
                    let dy = (cj as f64 - y).max(y - (cj + 1) as f64).max(0.0);
                    let d = libm::sqrt(dx * dx + dy * dy);
                    let better = match best {
                        None => true,
                        Some((bd, bl, bf, bi, bj)) => {
                            d < bd || (d == bd && (level_m < bl || (level_m == bl && (f, cj, ci) < (bf, bj, bi))))
                        }
                    };
                    if better {
                        best = Some((d, level_m, f, ci, cj));
                    }
                }
            };
            let hit = BOWL_BOX_MEMO.with(|m| m.borrow().lookup(key, &mut apply_cells)).is_some();
            if hit {
                return;
            }
            let mut found = Vec::new();
            let mut errored = false;
            if !lakes.lake_free_box(face, ci_lo, cj_lo, ci_hi, cj_hi) {
                for cj in cj_lo..=cj_hi {
                    for ci in ci_lo..=ci_hi {
                        match lakes.bowl_at(face, ci, cj) {
                            Ok(Some(c)) => found.push((ci, cj, c.level_m)),
                            Ok(None) => {}
                            Err(er) => {
                                self.fail(&er);
                                errored = true;
                            }
                        }
                    }
                }
            }
            apply_cells(&found);
            if !errored {
                BOWL_BOX_MEMO.with(|m| m.borrow_mut().insert(key, found));
            }
        };
        if near_edge {
            for f in 0..6u8 {
                let face = Face(f);
                let Some((s, t)) = face_coords(face, dir) else { continue };
                scan_face(face, (s + 1.0) * 0.5 * nf, (t + 1.0) * 0.5 * nf);
            }
        } else {
            scan_face(own_face, own_x, own_y);
        }
        let (d, level, _, _, _) = best?;
        if d >= reach_f {
            return None;
        }
        let w_r =
            if d <= local_relief::LAKE_REACH_FULL_CELLS { 1.0 } else { 1.0 - smoothstep(local_relief::LAKE_REACH_FULL_CELLS, reach_f, d) };
        Some((level, w_r, d, d == 0.0))
    }

    /// Lazy tile-level node-product presence pyramid for `(face, ti, tj)` (GEN-203).
    fn relief_node_pyramid_tile(&self, stage: &ReliefStage, face: Face, ti: u32, tj: u32, tile_nodes: usize) -> Arc<NodePyramidTile> {
        let key = (face.0, ti, tj);
        if let Ok(guard) = stage.node_pyramid.read() {
            if let Some(t) = guard.get(&key) {
                return Arc::clone(t);
            }
        }
        let nrec = stage.lr.plan().recipes().len();
        let base_i = ti as i64 * tile_nodes as i64;
        let base_j = tj as i64 * tile_nodes as i64;
        let mut leaves = vec![0u8; tile_nodes * tile_nodes];
        for ly in 0..tile_nodes {
            for lx in 0..tile_nodes {
                let prod = self.relief_node(stage, face, base_i + lx as i64, base_j + ly as i64);
                leaves[ly * tile_nodes + lx] = node_products_mask(&prod, nrec);
            }
        }
        let built = Arc::new(NodePyramidTile::from_leaves(tile_nodes, leaves));
        if let Ok(mut guard) = stage.node_pyramid.write() {
            if guard.len() >= NODE_PYRAMID_TILES_CAP {
                guard.clear();
            }
            return Arc::clone(guard.entry(key).or_insert_with(|| Arc::clone(&built)));
        }
        built
    }

    /// Monotone lower bound on `sum_f w_f^2` over `tile`'s face box (GEN-237).
    pub(super) fn tile_cap_sw2_min(&self, tile: planet_core::TileId) -> f64 {
        let tiles = (1u64 << tile.level()) as f64;
        let s0 = -1.0 + 2.0 * f64::from(tile.x()) / tiles;
        let s1 = -1.0 + 2.0 * f64::from(tile.x() + 1) / tiles;
        let t0 = -1.0 + 2.0 * f64::from(tile.y()) / tiles;
        let t1 = -1.0 + 2.0 * f64::from(tile.y() + 1) / tiles;
        let (c, r) = face_box_cap(tile.face(), s0, t0, s1, t1);
        self.relief_cap_sw2_min(c, r)
    }

    /// Monotone bounds on the driver surface's slope, curvature, and node-product lattice over the cap `(centre, angular_radius)` (GEN-203, LOD-012).
    /// Falls back to [`local_relief::CapDrivers::unbounded`] when the cap touches a cube-edge cross-fade band or spans too many stencil cells.
    pub(super) fn relief_cap_drivers(&self, centre: Vec3, angular_radius: f64, mask: u8) -> local_relief::CapDrivers {
        let default = local_relief::CapDrivers::unbounded();
        let (Some((layer, _)), Some(stage)) = (&self.layer, &self.local_relief) else { return default };
        if !angular_radius.is_finite()
            || angular_radius < 0.0
            || angular_radius > 0.02
            || !(centre.x.is_finite() && centre.y.is_finite() && centre.z.is_finite())
            || centre.length() == 0.0
            || self.relief_cap_sw2_min(centre, angular_radius) < 1.0
        {
            return default;
        }
        // Exact spherical-cap projection into `(s, t)` face coordinates (tighter than `NODE_FACE_LIPSCHITZ * angular_radius`).
        let c_unit = centre.normalized();
        let (face, s, t) = direction_to_face(&TangentWarp, c_unit);
        let c_x = c_unit.dot(face.u_axis());
        let c_y = c_unit.dot(face.v_axis());
        let c_z = c_unit.dot(face.normal());
        let r_xz = libm::hypot(c_x, c_z);
        let r_yz = libm::hypot(c_y, c_z);
        let sin_a = libm::sin(angular_radius);
        if c_z <= 0.0 || sin_a >= r_xz || sin_a >= r_yz {
            return default;
        }
        let ds = (libm::asin((sin_a / r_xz).min(1.0)) / core::f64::consts::FRAC_PI_4) * (1.0 + 1e-9) + 1e-12;
        let dt = (libm::asin((sin_a / r_yz).min(1.0)) / core::f64::consts::FRAC_PI_4) * (1.0 + 1e-9) + 1e-12;
        let (s0, s1) = (s - ds, s + ds);
        let (t0, t1) = (t - dt, t + dt);
        if s0 <= -1.0 || s1 >= 1.0 || t0 <= -1.0 || t1 >= 1.0 {
            return default;
        }
        let mut out = default;
        // Compute signed derivative & Laplacian bounds of `B_s + L_s` in `(s, t)` coordinates.
        let res = self.src.res();
        let half = f64::from(res) * 0.5;
        let x_lo = (s0 + 1.0) * half;
        let x_hi = (s1 + 1.0) * half;
        let y_lo = (t0 + 1.0) * half;
        let y_hi = (t1 + 1.0) * half;
        let bi0 = libm::floor(x_lo) as i64 - 1;
        let bi1 = libm::floor(x_hi) as i64 + 2;
        let bj0 = libm::floor(y_lo) as i64 - 1;
        let bj1 = libm::floor(y_hi) as i64 + 2;
        if bi1 >= bi0 && bj1 >= bj0 && (bi1 - bi0) <= 7 && (bj1 - bj0) <= 7 {
            let bw = (bi1 - bi0 + 1) as usize;
            let bh = (bj1 - bj0 + 1) as usize;
            let mut bvals = Vec::with_capacity(bw * bh);
            let mut ok = true;
            'fill: for nj in bj0..=bj1 {
                for ni in bi0..=bi1 {
                    let Ok(e) = crate::global::c1_node(&self.src, &TangentWarp, face, ni, nj) else {
                        ok = false;
                        break 'fill;
                    };
                    let v = match &self.relief_channels {
                        None => e,
                        Some(rc) => {
                            let nd = face_to_direction(&TangentWarp, face, ni as f64 / half - 1.0, nj as f64 / half - 1.0);
                            let (k, m) = rc.at(nd);
                            m + k * (e - m)
                        }
                    };
                    if !v.is_finite() {
                        ok = false;
                        break 'fill;
                    }
                    bvals.push(v);
                }
            }
            if ok {
                if let (Some(bd), Ok(Some(ld))) = (
                    crate::erosion_layer::bspline_grid_deriv_bounds(&bvals, bw, bh, bi0, bj0, x_lo, x_hi, y_lo, y_hi),
                    layer.smoothed_deriv_bounds_on_face(face, s0, s1, t0, t1),
                ) {
                    let half2 = half * half;
                    let gs = (bd.gx.0 * half + ld.gx.0, bd.gx.1 * half + ld.gx.1);
                    let gt = (bd.gy.0 * half + ld.gy.0, bd.gy.1 * half + ld.gy.1);
                    let lss = (bd.lxx.0 * half2 + ld.lxx.0, bd.lxx.1 * half2 + ld.lxx.1);
                    let ltt = (bd.lyy.0 * half2 + ld.lyy.0, bd.lyy.1 * half2 + ld.lyy.1);
                    let lst = (bd.lxy.0 * half2 + ld.lxy.0, bd.lxy.1 * half2 + ld.lxy.1);
                    let iv_mul = |a: (f64, f64), b: (f64, f64)| -> (f64, f64) {
                        let p0 = a.0 * b.0;
                        let p1 = a.0 * b.1;
                        let p2 = a.1 * b.0;
                        let p3 = a.1 * b.1;
                        (p0.min(p1).min(p2).min(p3), p0.max(p1).max(p2).max(p3))
                    };
                    let min_abs = |lo: f64, hi: f64| -> f64 {
                        if lo <= 0.0 && hi >= 0.0 {
                            0.0
                        } else {
                            lo.abs().min(hi.abs())
                        }
                    };
                    let k = core::f64::consts::FRAC_PI_4;
                    let k2 = k * k;
                    let u_lo = libm::tan(s0 * k);
                    let u_hi = libm::tan(s1 * k);
                    let v_lo = libm::tan(t0 * k);
                    let v_hi = libm::tan(t1 * k);
                    let u_min = min_abs(u_lo, u_hi);
                    let u_max = u_lo.abs().max(u_hi.abs());
                    let v_min = min_abs(v_lo, v_hi);
                    let v_max = v_lo.abs().max(v_hi.abs());
                    let inv_ss = ((1.0 + v_min * v_min / (1.0 + u_max * u_max)) / k2, (1.0 + v_max * v_max / (1.0 + u_min * u_min)) / k2);
                    let inv_tt = ((1.0 + u_min * u_min / (1.0 + v_max * v_max)) / k2, (1.0 + u_max * u_max / (1.0 + v_min * v_min)) / k2);
                    let fu = (u_lo / (1.0 + u_lo * u_lo), u_hi / (1.0 + u_hi * u_hi));
                    let fv = (v_lo / (1.0 + v_lo * v_lo), v_hi / (1.0 + v_hi * v_hi));
                    let r2 = (1.0 + u_min * u_min + v_min * v_min, 1.0 + u_max * u_max + v_max * v_max);
                    let inv_st = iv_mul(iv_mul(fu, fv), (r2.0 / k2, r2.1 / k2));
                    let inv_st_abs_hi = inv_st.0.abs().max(inv_st.1.abs());
                    let half_diff = 0.5 * (inv_ss.1 - inv_tt.0).abs().max((inv_tt.1 - inv_ss.0).abs());
                    let disc = libm::hypot(half_diff, inv_st_abs_hi);
                    let lam_max = 0.5 * (inv_ss.1 + inv_tt.1) + disc;
                    let lam_min = (0.5 * (inv_ss.0 + inv_tt.0) - disc).max(0.75 / k2);
                    let eig_max = libm::sqrt(lam_max) * libm::hypot(gs.0.abs().max(gs.1.abs()), gt.0.abs().max(gt.1.abs()));
                    let eig_min = libm::sqrt(lam_min) * libm::hypot(min_abs(gs.0, gs.1), min_abs(gt.0, gt.1));
                    let sq_iv = |lo: f64, hi: f64| -> (f64, f64) {
                        let a = min_abs(lo, hi);
                        let b = lo.abs().max(hi.abs());
                        (a * a, b * b)
                    };
                    let q_ss = iv_mul(inv_ss, sq_iv(gs.0, gs.1));
                    let q_tt = iv_mul(inv_tt, sq_iv(gt.0, gt.1));
                    let q_st = iv_mul(inv_st, iv_mul(gs, gt));
                    let g2_lo = (q_ss.0 + q_tt.0 + 2.0 * q_st.0).max(0.0);
                    let g2_hi = (q_ss.1 + q_tt.1 + 2.0 * q_st.1).max(0.0);
                    let g_max_cand = eig_max.min(libm::sqrt(g2_hi));
                    let g_min_cand = eig_min.max(libm::sqrt(g2_lo));
                    let (g_min_raw, g_max_raw) = if g_min_cand <= g_max_cand { (g_min_cand, g_max_cand) } else { (eig_min, eig_max) };
                    let g_max = g_max_raw * (1.0 + 1e-9) / self.radius_m;
                    let g_min = g_min_raw * (1.0 - 1e-9) / self.radius_m;
                    if g_max.is_finite() && g_min.is_finite() {
                        out.slope_deg = (libm::atan(g_min).to_degrees().clamp(0.0, 90.0), libm::atan(g_max).to_degrees().clamp(0.0, 90.0));
                    }
                    let p_ss = iv_mul(inv_ss, lss);
                    let p_tt = iv_mul(inv_tt, ltt);
                    let p_st = iv_mul(inv_st, lst);
                    let inv_r2 = 1.0 / (self.radius_m * self.radius_m);
                    let lap_lo = (p_ss.0 + p_tt.0 + 2.0 * p_st.0) * inv_r2;
                    let lap_hi = (p_ss.1 + p_tt.1 + 2.0 * p_st.1) * inv_r2;
                    if lap_lo.is_finite() && lap_hi.is_finite() {
                        let pad = 1e-9 * lap_lo.abs().max(lap_hi.abs()) + 1e-12;
                        out.curvature = (lap_lo - pad, lap_hi + pad);
                    }
                }
            }
        }
        // Lower-bound each recipe's node-product lattice over the cap's possible 3 x 3 node stencils (skip when only the fallback is active).
        let fb_bit = 1u8 << stage.lr.plan().fallback();
        if (mask & !fb_bit) != 0 {
            let n = layer.cells() as f64;
            let stride = local_relief::NODE_STRIDE_CELLS as f64;
            let x_lo = ((s0 + 1.0) * 0.5 * n - 0.5) / stride - local_relief::NODE_JITTER - 1e-6;
            let x_hi = ((s1 + 1.0) * 0.5 * n - 0.5) / stride + local_relief::NODE_JITTER + 1e-6;
            let y_lo = ((t0 + 1.0) * 0.5 * n - 0.5) / stride - local_relief::NODE_JITTER - 1e-6;
            let y_hi = ((t1 + 1.0) * 0.5 * n - 0.5) / stride + local_relief::NODE_JITTER + 1e-6;
            let ni_lo = libm::round(x_lo) as i64 - 1;
            let ni_hi = libm::round(x_hi) as i64 + 1;
            let nj_lo = libm::round(y_lo) as i64 - 1;
            let nj_hi = libm::round(y_hi) as i64 + 1;
            if ni_hi >= ni_lo && nj_hi >= nj_lo && (ni_hi - ni_lo) <= 6 && (nj_hi - nj_lo) <= 6 {
                let mut lmin = [1.0f64; NODES];
                let mut all_ok = true;
                'nodes: for nj in nj_lo..=nj_hi {
                    for ni in ni_lo..=ni_hi {
                        let prod = self.relief_node(stage, face, ni, nj);
                        for (m, &v) in lmin.iter_mut().zip(&prod) {
                            if !v.is_finite() {
                                all_ok = false;
                                break 'nodes;
                            }
                            *m = (*m).min(v);
                        }
                    }
                }
                if all_ok {
                    out.lattice_min = lmin;
                }
            }
        }
        out
    }

    /// Monotone lower bound on `sum_f w_f^2` over the cap `(centre, angular_radius)` (GEN-203, LOD-012):
    /// `1.0` strictly inside a face (`sqrt 3` stamp factor), `0.5` in an edge cross-fade band (`sqrt 6`), `1/3` near a corner (`3`).
    pub(super) fn relief_cap_sw2_min(&self, centre: Vec3, angular_radius: f64) -> f64 {
        let Some((layer, _)) = &self.layer else { return 1.0 / 3.0 };
        if !angular_radius.is_finite()
            || angular_radius < 0.0
            || angular_radius > 0.25
            || !(centre.x.is_finite() && centre.y.is_finite() && centre.z.is_finite())
            || centre.length() == 0.0
        {
            return 1.0 / 3.0;
        }
        let (_, s, t) = direction_to_face(&TangentWarp, centre);
        let n = layer.cells() as f64;
        let rho_st = NODE_FACE_LIPSCHITZ * (angular_radius * (1.0 + 1e-9) + 1e-12);
        let edge_st = 2.0 * crate::erosion_layer::EDGE_BLEND_CELLS / n;
        let near_u = s.abs() + rho_st >= 1.0 - edge_st;
        let near_v = t.abs() + rho_st >= 1.0 - edge_st;
        match (near_u, near_v) {
            (false, false) => 1.0,
            (true, false) | (false, true) => 0.5,
            (true, true) => 1.0 / 3.0,
        }
    }

    /// Monotone bitmask of recipes that can have non-zero node-product weight anywhere in the cap `(centre, angular_radius)` (GEN-203, LOD-012).
    #[doc(hidden)]
    pub fn relief_cap_recipe_mask(&self, centre: Vec3, angular_radius: f64) -> u8 {
        let (Some(stage), Some((layer, _))) = (&self.local_relief, &self.layer) else {
            return 0;
        };
        let all_mask = stage.lr.all_recipes_mask();
        if all_mask == 0 {
            return 0;
        }
        if !angular_radius.is_finite()
            || angular_radius < 0.0
            || !(centre.x.is_finite() && centre.y.is_finite() && centre.z.is_finite())
            || centre.length() == 0.0
        {
            return all_mask;
        }
        let centre = centre.normalized();
        let n = layer.cells();
        let tile_cells = layer.tile_cells();
        let stride = local_relief::NODE_STRIDE_CELLS as usize;
        if n < tile_cells || tile_cells % stride != 0 || n % tile_cells != 0 {
            return all_mask;
        }
        let tile_nodes = tile_cells / stride;
        let per_edge = n / tile_cells;
        let nodes_per_edge = (n / stride) as i64;
        let cell_angle = core::f64::consts::FRAC_PI_2 / n as f64;
        // 1.5 nodes support + 0.6 displacement = 2.1 nodes = 4.2 cells, plus 2.0 cube-edge blend + 1.8 margin = 8 cells.
        let radius = angular_radius * (1.0 + 1e-9) + 1e-12 + 8.0 * cell_angle;
        if radius >= 0.35 {
            return all_mask;
        }
        let mut tiles: Vec<(Face, u32, u32)> = Vec::with_capacity(MAX_NODE_CAP_TILES);
        let mut touches_edge = false;
        let tile_st = 2.0 / per_edge as f64;
        for f in 0..6u8 {
            let face = Face(f);
            let (fc, fr) = face_box_cap(face, -1.0, -1.0, 1.0, 1.0);
            if !caps_overlap(centre, radius, fc, fr) {
                continue;
            }
            // Narrow the tile search window from the projected cap centre on `face` using a conservative off-face Lipschitz factor (3.2)
            // so production grids (`per_edge = 96`) check O(1) tiles for small caps rather than all `per_edge^2`.
            let (ti0, ti1, tj0, tj1) = if let Some((cs, ct)) = face_coords(face, centre) {
                if cs.abs() <= 1.25 && ct.abs() <= 1.25 {
                    let span = 3.2 * radius;
                    let idx_lo = |u: f64| libm::floor((u + 1.0) / tile_st).clamp(0.0, (per_edge - 1) as f64) as usize;
                    let idx_hi = |u: f64| libm::ceil((u + 1.0) / tile_st).clamp(0.0, (per_edge - 1) as f64) as usize;
                    (idx_lo(cs - span), idx_hi(cs + span), idx_lo(ct - span), idx_hi(ct + span))
                } else {
                    (0, per_edge - 1, 0, per_edge - 1)
                }
            } else {
                (0, per_edge - 1, 0, per_edge - 1)
            };
            for tj in tj0..=tj1 {
                let t0 = -1.0 + tj as f64 * tile_st;
                let t1 = t0 + tile_st;
                for ti in ti0..=ti1 {
                    let s0 = -1.0 + ti as f64 * tile_st;
                    let s1 = s0 + tile_st;
                    let (tc, tr) = face_box_cap(face, s0, t0, s1, t1);
                    if !caps_overlap(centre, radius, tc, tr) {
                        continue;
                    }
                    if ti == 0 || tj == 0 || ti + 1 == per_edge || tj + 1 == per_edge {
                        touches_edge = true;
                    }
                    if tiles.len() >= MAX_NODE_CAP_TILES {
                        return all_mask;
                    }
                    tiles.push((face, ti as u32, tj as u32));
                }
            }
        }
        // On caps near a cube edge that are wider than 16 layer cells, fall back to `all_mask` so off-face ghost-node projection stays unconditionally sound for all grid sizes.
        if touches_edge && radius > 16.0 * cell_angle {
            return all_mask;
        }
        let fine = radius <= 32.0 * cell_angle;
        let mut mask = 0u8;
        for (face, ti, tj) in tiles {
            let pyr = self.relief_node_pyramid_tile(stage, face, ti, tj, tile_nodes);
            let top = pyr.levels.len() - 1;
            let mut stack = vec![(top, 0usize, 0usize)];
            while let Some((lvl, bx, by)) = stack.pop() {
                if (mask & all_mask) == all_mask {
                    return all_mask;
                }
                let m = pyr.mask_at(lvl, bx, by);
                if (m & !mask) == 0 {
                    continue;
                }
                let span = 1usize << lvl;
                let n0x = (ti as usize * tile_nodes + bx * span).min(nodes_per_edge as usize);
                let n1x = (n0x + span).min(nodes_per_edge as usize);
                let n0y = (tj as usize * tile_nodes + by * span).min(nodes_per_edge as usize);
                let n1y = (n0y + span).min(nodes_per_edge as usize);
                let to_st = |k: usize| -1.0 + 2.0 * (k * stride) as f64 / n as f64;
                let (bc, br) = face_box_cap(face, to_st(n0x), to_st(n0y), to_st(n1x), to_st(n1y));
                if !caps_overlap(centre, radius, bc, br) {
                    continue;
                }
                if lvl == 0 || (!fine && lvl <= 2) {
                    mask |= m;
                } else {
                    let child_side = pyr.level_side(lvl - 1);
                    for dy in 0..2 {
                        let cy = by * 2 + dy;
                        if cy >= child_side {
                            continue;
                        }
                        for dx in 0..2 {
                            let cx = bx * 2 + dx;
                            if cx < child_side {
                                stack.push((lvl - 1, cx, cy));
                            }
                        }
                    }
                }
            }
        }
        // Ghost nodes outside [0, nodes_per_edge) can be read near a face edge; evaluate them when the cap is small, else fall back.
        if touches_edge && (mask & all_mask) != all_mask {
            let nrec = stage.lr.plan().recipes().len();
            let nf = n as f64;
            let mut ghost_evals = 0usize;
            for f in 0..6u8 {
                let face = Face(f);
                let Some((s, t)) = face_coords(face, centre) else { continue };
                let rho_st = NODE_FACE_LIPSCHITZ * radius;
                if s.abs() - rho_st > 1.0 + 16.0 / nf || t.abs() - rho_st > 1.0 + 16.0 / nf {
                    continue;
                }
                let to_node = |u: f64| ((u + 1.0) * 0.5 * nf - 0.5) / stride as f64;
                let i0 = libm::floor(to_node(s - rho_st)) as i64 - 1;
                let i1 = libm::ceil(to_node(s + rho_st)) as i64 + 1;
                let j0 = libm::floor(to_node(t - rho_st)) as i64 - 1;
                let j1 = libm::ceil(to_node(t + rho_st)) as i64 + 1;
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        if (0..nodes_per_edge).contains(&i) && (0..nodes_per_edge).contains(&j) {
                            continue;
                        }
                        ghost_evals += 1;
                        if ghost_evals > 128 {
                            return all_mask;
                        }
                        let prod = self.relief_node(stage, face, i, j);
                        mask |= node_products_mask(&prod, nrec);
                        if (mask & all_mask) == all_mask {
                            return all_mask;
                        }
                    }
                }
            }
        }
        mask
    }
}
