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
use std::sync::{Arc, OnceLock};

const MEMO_CAP: usize = 1 << 16;
const NODES: usize = local_relief::plan::MAX_RECIPES;

type NodeMemo = (u64, HashMap<(u8, i64, i64), [f64; NODES]>);
type FallMemo = (u64, HashMap<(u8, i64, i64, u64), [f64; 2]>);

thread_local! {
    static NODE_MEMO: RefCell<NodeMemo> = RefCell::new((0, HashMap::new()));
    static FALL_MEMO: RefCell<FallMemo> = RefCell::new((0, HashMap::new()));
}

/// The compiled relief of a field and the inputs it makes once (the seed's lithology for the `hardness` driver).
pub struct ReliefStage {
    pub(super) lr: Arc<LocalRelief>,
    lithology: OnceLock<Arc<crate::lithology::Lithology>>,
}

/// One read of the relief stage at a point (GEN-230, GEN-234), for tests and probes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReliefSample {
    /// The stored surface `B + L` (base and faded plain change), the split `f`, the ground without the relief.
    pub bl: f64,
    pub f: f64,
    pub h_pre: f64,
    /// The blended relief `R`, its proven negative bound `A_neg`, the band, the fades and the lake's reach weight and level (NaN without a lake).
    pub r: f64,
    pub a_neg: f64,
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
        ReliefStage { lr, lithology: OnceLock::new() }
    }
}

impl ErosionField<'_> {
    /// Turns the local relief of a recipe table on (GEN-230): needs the erosion layer (its sea level is the split's), refuses a second call; the relief's
    /// key (the version, the table's canonical bytes, the plan and the packs' hashes) enters the inputs hash and the implementation id ends in `+relief`.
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
        let (e, pinned) = self.pinned_detail_via_c(&self.src, dir, true);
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
        Self::relief_base(e, (1.0 - f) * pinned, km) + fade * plain
    }

    /// One read of the relief stage at `dir` through the full source. For tests and probes.
    #[doc(hidden)]
    pub fn relief_sample_at(&self, dir: Vec3) -> ReliefSample {
        self.relief_sample(&self.src, dir, true)
    }

    /// The relief stage at `dir` (GEN-230, GEN-234): `h = h_pre + F f R`, then the net `h += w max(0, min(h_pre, level) - h)`.
    pub(super) fn relief_sample(&self, src: &dyn LatticeSource, dir: Vec3, cached: bool) -> ReliefSample {
        let nan = ReliefSample { h: f64::NAN, ..ReliefSample::default() };
        let (Some((layer, sea)), Some(stage)) = (&self.layer, &self.local_relief) else { return nan };
        let sea = *sea;
        let (e, pinned) = self.pinned_detail_via_c(src, dir, cached);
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
        let h_pre = Self::relief_base(e, (1.0 - f) * pinned, km) + fade * self.relief_blended_change(dir, plain, smoothed, fade);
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
        let mut h = h_nonet;
        h = h.max(h_pre.min(sea));
        if let Some((level, w_r, _, _)) = lake {
            if w_r > 0.0 {
                out.bind_lake = h_pre >= level && h_nonet < level;
                h = if w_r >= 1.0 { h.max(h_pre.min(level)) } else { h + w_r * (h_pre.min(level) - h).max(0.0) };
            }
        }
        out.bind_sea = h_pre >= sea && h_nonet < sea;
        out.r = rel.r;
        out.a_neg = rel.a_neg;
        out.band = band;
        out.s_sea = s_sea;
        out.s_lake = s_lake;
        out.h_nonet = h_nonet;
        out.h = h;
        out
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

    /// `B_s` of `face` at `dir` (GEN-231): the cubic B-spline of the bake's 4 x 4 lattice stencil on the face's plane (ghost nodes beyond the edge read
    /// as `c1_node` reads them), with its tangent gradient in metres per radian and its Laplacian in metres per radian squared. Drivers only.
    fn relief_bspline_base(&self, face: Face, dir: Vec3) -> Result<(f64, Vec3, f64), String> {
        let (s, t) = face_coords(face, dir).ok_or_else(|| format!("direction {dir:?} is behind face {}", face.0))?;
        let res = self.src.res();
        let half = f64::from(res) * 0.5;
        let (x, y) = ((s + 1.0) * half, (t + 1.0) * half);
        let (fi, fj) = (libm::floor(x), libm::floor(y));
        let (tu, tv) = (x - fi, y - fj);
        let (i0, j0) = (fi as i64 - 1, fj as i64 - 1);
        let mut p = [[0.0f64; 4]; 4];
        for (r, row) in p.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = crate::global::c1_node(&self.src, &TangentWarp, face, i0 + c as i64, j0 + r as i64).map_err(|e| format!("{e:?}"))?;
            }
        }
        let (v, gx, gy, lxx, lyy, lxy) = crate::erosion_layer::bspline_value_gradient_lap(&p, tu, tv);
        let at = |xx: f64, yy: f64| face_to_direction(&TangentWarp, face, xx / half - 1.0, yy / half - 1.0);
        let tan = |q: Vec3| q - dir * q.dot(dir);
        let a = tan(at(x + 0.5, y) - at(x - 0.5, y));
        let b = tan(at(x, y + 0.5) - at(x, y - 0.5));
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
        Ok(PointIn {
            p,
            d: [dir.x, dir.y, dir.z],
            grad: [grad.x, grad.y, grad.z],
            slope_deg,
            curvature,
            height_over_sea_m,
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
        nd[2] = bl - sea;
        if lr.reads_driver(3) || lr.reads_driver(4) {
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
        if lr.reads_driver(5) {
            let lith =
                stage.lithology.get_or_init(|| Arc::new(crate::lithology::Lithology::new(&crate::classes::ClassSource::new(self.seed), 8)));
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
            if let Some(x) = rd(ch.deposited_depth_m(d)) {
                soil = x;
            }
            if let Some(m) = rd(ch.moisture(d)) {
                moisture = m;
            } else if let Some(a) = rd(ch.area_log2_cells(d)) {
                moisture = crate::drivers::wetness_of_area_log2(a);
            }
            if let Some(x) = rd(ch.erosion_depth_m(d)) {
                erosion = x;
            }
            if let Some(x) = rd(ch.fill_depth_m(d)) {
                fill = x;
            }
        }
        nd[6] = soil;
        nd[7] = moisture;
        nd[8] = erosion;
        nd[9] = fill;
        nd[10] = noise::unit(noise::hash3(i, j, i64::from(face.0), noise::salt(self.seed, 0, 0x6e6f_6465)));
        let v = lr.node_products(&nd);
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
    fn relief_hex_fall(&self, face: Face, cell_m: f64, i: i64, j: i64) -> [f64; 2] {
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
    /// to the cell's square and whether `d = 0`. The 7 x 7 cells round the point's cell are searched (a cell beyond the face's edge is the
    /// neighbouring face's cell at its centre's direction); a tie of distance takes the lower level, then the cell order.
    pub fn relief_nearest_bowl(&self, dir: Vec3) -> Option<(f64, f64, f64, bool)> {
        let halo = self.halo.as_ref()?;
        let lakes = halo.lakes()?;
        let n = lakes.cells() as i64;
        let nf = n as f64;
        let (face, s, t) = direction_to_face(&TangentWarp, dir);
        let (x, y) = ((s + 1.0) * 0.5 * nf, (t + 1.0) * 0.5 * nf);
        let (i0, j0) = (libm::floor(x) as i64, libm::floor(y) as i64);
        let reach = local_relief::LAKE_REACH_CELLS as i64;
        let (bi0, bj0, bi1, bj1) = (i0 - reach - 1, j0 - reach - 1, i0 + reach + 1, j0 + reach + 1);
        if bi0 >= 0 && bj0 >= 0 && bi1 < n && bj1 < n && lakes.lake_free_box(face, bi0, bj0, bi1, bj1) {
            return None;
        }
        let mut best: Option<(f64, f64, i64, i64)> = None;
        for dj in -reach..=reach {
            for di in -reach..=reach {
                let (ci, cj) = (i0 + di, j0 + dj);
                let cell = if (0..n).contains(&ci) && (0..n).contains(&cj) {
                    lakes.bowl_at(face, ci, cj)
                } else {
                    let cd = face_to_direction(&TangentWarp, face, 2.0 * (ci as f64 + 0.5) / nf - 1.0, 2.0 * (cj as f64 + 0.5) / nf - 1.0);
                    let (f2, s2, t2) = direction_to_face(&TangentWarp, cd);
                    let at = |u: f64| (libm::floor((u + 1.0) * 0.5 * nf) as i64).clamp(0, n - 1);
                    lakes.bowl_at(f2, at(s2), at(t2))
                };
                let c = match cell {
                    Ok(Some(c)) => c,
                    Ok(None) => continue,
                    Err(er) => {
                        self.fail(&er);
                        continue;
                    }
                };
                let dx = (ci as f64 - x).max(x - (ci + 1) as f64).max(0.0);
                let dy = (cj as f64 - y).max(y - (cj + 1) as f64).max(0.0);
                let d = libm::sqrt(dx * dx + dy * dy);
                let better = match best {
                    None => true,
                    Some((bd, bl, bi, bj)) => d < bd || (d == bd && (c.level_m < bl || (c.level_m == bl && (cj, ci) < (bj, bi)))),
                };
                if better {
                    best = Some((d, c.level_m, ci, cj));
                }
            }
        }
        let (d, level, _, _) = best?;
        if d >= local_relief::LAKE_REACH_CELLS {
            return None;
        }
        let w_r = if d <= local_relief::LAKE_REACH_FULL_CELLS {
            1.0
        } else {
            1.0 - smoothstep(local_relief::LAKE_REACH_FULL_CELLS, local_relief::LAKE_REACH_CELLS, d)
        };
        Some((level, w_r, d, d == 0.0))
    }
}
