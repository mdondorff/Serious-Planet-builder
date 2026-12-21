//! X2 spike (S-Instancing-1, `spike/instancing-patch`): two cover classes (rock: boulders and scree; ground cover: grass
//! clumps) on one region patch, the three D2 cross-class mechanisms and the tier-A overlap census.
//!
//! Spike code, off by default: an in-memory kind table (no WorldDefinition schema step, CON-10), no render path, no golden.
//! The world reads (height, GEN-221 drivers, liquid, the drawn material) come in as closures so the same code runs on
//! synthetic fields (tier A tests) and on the default Earth world (`crates/app/examples/x2_cover_patch.rs`).

use std::collections::HashMap;

use planet_core::cube::direction_to_face;
use planet_core::hash::hash_u64s;
use planet_core::{TangentWarp, TileId, Vec3};
use planet_world_def::surface_material::{channel_index, Response, SurfaceMaterialTable};

use crate::cover_suitability::{
    canonical_surface_normal, cell_face_bounds, cell_spherical_area_m2, progressive_stencil_uv, CellDensityLattice, CoverClass, CoverKind,
    CoverKindTable, PlacedInstance,
};

pub const BOULDER: u16 = 1;
pub const SCREE: u16 = 2;
pub const GRASS: u16 = 3;
/// Rock and scree materials of `SurfaceMaterialTable::earth()` (ids 1 and 2).
pub const ROCKISH_MATERIALS: [u16; 2] = [1, 2];
/// Visible clump height of a grass clump in metres (contact-blend classification).
pub const GRASS_CLUMP_HEIGHT_M: f64 = 0.35;
/// Grass clump footprint radius in metres.
pub const GRASS_CLUMP_RADIUS_M: f64 = 0.25;
/// Largest rock footprint radius in metres: the footprint-suppression read widens a grass cell's region footprint by this.
pub const MAX_ROCK_FOOTPRINT_M: f64 = 2.2;
/// Grass draw range in metres (`instancing-testability.md` section 3).
pub const GRASS_RANGE_M: f64 = 45.0;

const NI: f64 = f64::NEG_INFINITY;
const PI: f64 = f64::INFINITY;
const FOOT_TAG: u64 = 0x666f_6f74;
const SHARED_TAG: u64 = 0x7368_7264;

fn resp(channel: &str, at: [f64; 4], breakup: f64) -> Response {
    Response { channel: channel_index(channel).expect("GEN-221 channel"), at, breakup }
}

fn cos_deg(d: f64) -> f64 {
    libm::cos(d.to_radians())
}

/// The X2 in-memory kind table: rock class {boulder 6 m, scree 6 m from 30 degrees}, ground cover {grass clump 1 m}.
/// Both rock kinds share the class stencil (ADR 0145 point 3: one stencil per class; smaller scree instead of a denser stencil).
pub fn x2_kind_table() -> CoverKindTable {
    let compat = |pairs: &[(u16, f64)]| pairs.iter().copied().collect();
    let kinds = vec![
        CoverKind {
            id: BOULDER,
            name: "boulder".into(),
            class: CoverClass::Rock,
            spacing_m: 6.0,
            slope_max_deg: 45.0,
            compat: compat(&[(1, 0.9), (2, 0.6), (3, 0.25), (4, 0.12), (5, 0.1)]),
            responses: vec![resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0)],
        },
        CoverKind {
            id: SCREE,
            name: "scree".into(),
            class: CoverClass::Rock,
            spacing_m: 6.0,
            slope_max_deg: 42.0,
            compat: compat(&[(2, 1.0), (1, 0.8), (3, 0.2)]),
            // Talus band: from 30 degrees, peak 33-38, fading by 42 (MIT 12.090; EGU 2009). slope_cos falls as slope rises.
            responses: vec![
                resp("slope_cos", [cos_deg(42.0), cos_deg(38.0), cos_deg(33.0), cos_deg(30.0)], 0.02),
                resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0),
            ],
        },
        CoverKind {
            id: GRASS,
            name: "grass_clump".into(),
            class: CoverClass::GroundCover,
            spacing_m: 1.0,
            slope_max_deg: 35.0,
            compat: compat(&[(4, 1.0), (10, 0.8), (3, 0.6), (5, 0.15), (2, 0.05)]),
            responses: vec![
                resp("temperature_c", [-6.0, 0.0, 34.0, 42.0], 2.0),
                resp("precipitation_mm", [60.0, 200.0, PI, PI], 40.0),
                resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0),
            ],
        },
    ];
    CoverKindTable { kinds, rules: Default::default() }
}

/// Deterministic footprint radius of an instance in metres (from its exact direction bits; presentation sizing).
pub fn footprint_radius_m(kind_id: u16, dir: Vec3) -> f64 {
    let h = hash_u64s(FOOT_TAG, &[dir.x.to_bits(), dir.y.to_bits(), dir.z.to_bits(), u64::from(kind_id)]);
    let u = ((h >> 11) as f64) / ((1u64 << 53) as f64);
    match kind_id {
        BOULDER => 0.8 + 1.4 * u,
        SCREE => 0.3 + 0.5 * u,
        _ => GRASS_CLUMP_RADIUS_M,
    }
}

/// Rock surface height above its base at horizontal distance `d` from its centre (a half-ellipsoid of height 0.6 r).
pub fn rock_surface_height_m(r: f64, d: f64) -> f64 {
    if d >= r {
        0.0
    } else {
        0.6 * r * libm::sqrt(1.0 - (d / r) * (d / r))
    }
}

/// A gnomonic tangent frame around a patch centre: metres east and north on the tangent plane.
#[derive(Clone, Copy, Debug)]
pub struct LocalFrame {
    pub up: Vec3,
    pub east: Vec3,
    pub north: Vec3,
    pub radius_m: f64,
}

impl LocalFrame {
    pub fn new(centre: Vec3, radius_m: f64) -> Self {
        let up = centre.normalized();
        let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
        let north = up.cross(east).normalized();
        Self { up, east, north, radius_m }
    }

    pub fn xy(&self, d: Vec3) -> (f64, f64) {
        let p = d * (1.0 / d.dot(self.up));
        (p.dot(self.east) * self.radius_m, p.dot(self.north) * self.radius_m)
    }

    pub fn dir(&self, x: f64, y: f64) -> Vec3 {
        (self.up + self.east * (x / self.radius_m) + self.north * (y / self.radius_m)).normalized()
    }
}

/// One placed instance with its cell and patch-local position.
#[derive(Clone, Debug)]
pub struct PatchInstance {
    pub cell: TileId,
    pub inst: PlacedInstance,
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

impl PatchInstance {
    pub fn new(cell: TileId, inst: PlacedInstance, frame: &LocalFrame) -> Self {
        let (x, y) = frame.xy(inst.dir);
        let r = footprint_radius_m(inst.kind_id, inst.dir);
        Self { cell, inst, x, y, r }
    }
}

/// A bucket grid over patch-local positions for neighbour queries (census only; never part of the field).
pub struct Buckets {
    size: f64,
    map: HashMap<(i64, i64), Vec<usize>>,
}

impl Buckets {
    pub fn new(items: &[PatchInstance], size: f64) -> Self {
        let mut map: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, p) in items.iter().enumerate() {
            map.entry(((p.x / size).floor() as i64, (p.y / size).floor() as i64)).or_default().push(i);
        }
        Self { size, map }
    }

    pub fn near(&self, x: f64, y: f64, reach: f64) -> impl Iterator<Item = usize> + '_ {
        let (x0, x1) = (((x - reach) / self.size).floor() as i64, ((x + reach) / self.size).floor() as i64);
        let (y0, y1) = (((y - reach) / self.size).floor() as i64, ((y + reach) / self.size).floor() as i64);
        (x0..=x1).flat_map(move |bx| (y0..=y1).map(move |by| (bx, by))).filter_map(|k| self.map.get(&k)).flatten().copied()
    }
}

/// The deepest rock overlap of a grass clump: `(d, r)` of the rock with the smallest `d / r < 1`, if any.
pub fn deepest_overlap(g: &PatchInstance, rocks: &[PatchInstance], buckets: &Buckets) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for i in buckets.near(g.x, g.y, MAX_ROCK_FOOTPRINT_M) {
        let rk = &rocks[i];
        let d = libm::hypot(g.x - rk.x, g.y - rk.y);
        if d < rk.r && best.is_none_or(|(bd, br)| d / rk.r < bd / br) {
            best = Some((d, rk.r));
        }
    }
    best
}

/// D2 option B, footprint suppression: drop every grass clump whose centre lies inside a rock footprint. Reads the rock class
/// across every rock cell within `MAX_ROCK_FOOTPRINT_M` of the grass cell (its region footprint widens by that reach).
pub fn suppress_by_footprint(grass: &[PatchInstance], rocks: &[PatchInstance]) -> Vec<PatchInstance> {
    let b = Buckets::new(rocks, 4.0);
    grass.iter().filter(|g| deepest_overlap(g, rocks, &b).is_none()).cloned().collect()
}

/// D2 option D, contact blending (presentation only): classifies each remaining overlap as hidden by a base blend (the rock's
/// surface at the clump lies below half the clump height: grass at the rock foot) or poking through the rock.
pub fn contact_blend_split(grass: &[PatchInstance], rocks: &[PatchInstance]) -> (usize, usize) {
    let b = Buckets::new(rocks, 4.0);
    let (mut fringe, mut poke) = (0, 0);
    for g in grass {
        if let Some((d, r)) = deepest_overlap(g, rocks, &b) {
            if rock_surface_height_m(r, d) <= 0.5 * GRASS_CLUMP_HEIGHT_M {
                fringe += 1;
            } else {
                poke += 1;
            }
        }
    }
    (fringe, poke)
}

/// D2 option C, a shared candidate stream: one progressive stencil at the ground-cover spacing in a ground-cover-tier cell;
/// a candidate of normalised rank `q` becomes rock iff `q < a = S_rock * (s_gc / s_rock)^2`, ground cover iff
/// `a <= q < a + S_gc * (1 - a)`; rock footprints suppress the same cell's ground-cover candidates (no neighbour read).
/// Forces the rock class onto the ground-cover tier and normalises across classes (against ADR 0145 points 2 and 5).
#[allow(clippy::too_many_arguments)]
pub fn place_cell_shared(
    cell: TileId,
    radius_m: f64,
    seed: u64,
    mat: &SurfaceMaterialTable,
    table: &CoverKindTable,
    sample_drivers: &dyn Fn(Vec3) -> ([f64; 11], Option<usize>),
    sample_height: &dyn Fn(Vec3) -> f64,
    sample_liquid_depth: &dyn Fn(Vec3) -> f64,
    normal_baseline_m: f64,
) -> (Vec<PlacedInstance>, Vec<PlacedInstance>) {
    let (face, s0, s1, t0, t1) = cell_face_bounds(cell);
    let rock_kinds: Vec<&CoverKind> = table.kinds.iter().filter(|k| k.class == CoverClass::Rock).collect();
    let gc_kinds: Vec<&CoverKind> = table.kinds.iter().filter(|k| k.class == CoverClass::GroundCover).collect();
    if rock_kinds.is_empty() && gc_kinds.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let s_rock = rock_kinds.iter().map(|k| k.spacing_m).fold(f64::INFINITY, f64::min);
    let s_gc = gc_kinds.iter().map(|k| k.spacing_m).fold(f64::INFINITY, f64::min);
    let s_min = s_rock.min(s_gc).max(0.1);
    let ratio = if s_rock.is_finite() { (s_min / s_rock) * (s_min / s_rock) } else { 0.0 };
    let area = cell_spherical_area_m2(cell, radius_m);
    let n = (libm::round(area / (s_min * s_min)) as usize).min(crate::cover_suitability::MAX_CELL_CANDIDATES);
    let lr = CellDensityLattice::build(cell, CoverClass::Rock, mat, table, sample_drivers);
    let lg = CellDensityLattice::build(cell, CoverClass::GroundCover, mat, table, sample_drivers);
    let centre = planet_core::cube::face_to_direction(&TangentWarp, face, (s0 + s1) * 0.5, (t0 + t1) * 0.5);
    let anchor = centre * (radius_m + sample_height(centre));
    let mut rocks = Vec::new();
    let mut gc_cands: Vec<(PlacedInstance, f64)> = Vec::new();
    for i in 0..n {
        let q = (i as f64 + 0.5) / n as f64;
        let (u, v) = progressive_stencil_uv(cell, CoverClass::GroundCover, seed ^ SHARED_TAG, i);
        let dir = planet_core::cube::face_to_direction(&TangentWarp, face, s0 + (s1 - s0) * u, t0 + (t1 - t0) * v);
        let liq = sample_liquid_depth(dir);
        if !liq.is_finite() || liq > 0.0 {
            continue;
        }
        let wr = lr.sample_uv(u, v);
        let wg = lg.sample_uv(u, v);
        let a = wr.iter().sum::<f64>().min(1.0) * ratio;
        let sg = wg.iter().sum::<f64>().min(1.0);
        let (is_rock, kinds, mut w, lo, width) = if q < a {
            (true, &rock_kinds, wr, 0.0, a)
        } else if q < a + sg * (1.0 - a) {
            (false, &gc_kinds, wg, a, sg * (1.0 - a))
        } else {
            continue;
        };
        let h = sample_height(dir);
        let (normal, slope) = canonical_surface_normal(dir, radius_m, normal_baseline_m, sample_height);
        for (x, k) in w.iter_mut().zip(kinds.iter()) {
            if slope > k.slope_max_deg {
                *x = 0.0;
            }
        }
        let tot: f64 = w.iter().sum();
        if tot <= 0.0 {
            continue;
        }
        let pick = ((hash_u64s(SHARED_TAG, &[seed, cell.raw(), i as u64]) >> 11) as f64) / ((1u64 << 53) as f64) * tot;
        let (mut acc, mut chosen) = (0.0, kinds[0]);
        for (&x, &k) in w.iter().zip(kinds.iter()) {
            if x <= 0.0 {
                continue;
            }
            chosen = k;
            acc += x;
            if pick < acc {
                break;
            }
        }
        let thin = ((q - lo) / width).clamp(0.0, 1.0 - f64::EPSILON);
        let rel = dir * (radius_m + h) - anchor;
        let inst = PlacedInstance {
            kind_id: chosen.id,
            class: chosen.class,
            dir,
            height_m: h,
            cell_local_offset_m: [rel.x as f32, rel.y as f32, rel.z as f32],
            normal,
            yaw_rad: 0.0,
            thin_rank: thin,
            thin_rank_u16: libm::floor(thin * 65_536.0).clamp(0.0, 65_535.0) as u16,
        };
        if is_rock {
            rocks.push(inst);
        } else {
            gc_cands.push((inst, q));
        }
    }
    // In-cell footprint claim on the shared stream (tangent-plane metres at the cell centre).
    let frame = LocalFrame::new(centre, radius_m);
    let rp: Vec<(f64, f64, f64)> = rocks
        .iter()
        .map(|r| {
            let (x, y) = frame.xy(r.dir);
            (x, y, footprint_radius_m(r.kind_id, r.dir))
        })
        .collect();
    let gc = gc_cands
        .into_iter()
        .filter(|(g, _)| {
            let (x, y) = frame.xy(g.dir);
            !rp.iter().any(|&(rx, ry, rr)| libm::hypot(x - rx, y - ry) < rr)
        })
        .map(|(g, _)| g)
        .collect();
    (rocks, gc)
}

/// Normalised cell coordinates `(u, v)` of `dir` inside `cell` and the cell edge length in metres (from its area).
pub fn cell_uv(cell: TileId, dir: Vec3) -> (f64, f64) {
    let (_, s0, s1, t0, t1) = cell_face_bounds(cell);
    let (_, s, t) = direction_to_face(&TangentWarp, dir);
    ((s - s0) / (s1 - s0), (t - t0) / (t1 - t0))
}

/// Cell-edge statistics of one class: density in a strip along cell borders against the interior, and nearest-neighbour
/// distances of pairs that straddle a cell border against pairs inside one cell.
#[derive(Clone, Debug, Default)]
pub struct EdgeStats {
    /// Instances per m2 within `strip_m` of a cell border / per m2 deeper than `2 * strip_m` (1.0: no step).
    pub strip_over_interior: f64,
    /// 1st-percentile nearest-neighbour distance for straddling pairs (m).
    pub nn_cross_p1_m: f64,
    /// 1st-percentile nearest-neighbour distance for same-cell pairs (m).
    pub nn_same_p1_m: f64,
    /// Fraction of instances whose nearest neighbour is closer than `0.25 * spacing` and in another cell.
    pub close_cross_frac: f64,
    /// Same, in the same cell.
    pub close_same_frac: f64,
    /// Chi-square of an 8x8 histogram of in-cell positions against uniform, per degree of freedom (~1: no in-cell pattern).
    pub uv_chi2_per_dof: f64,
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Edge statistics for instances of one class, cell edge `edge_m`, nominal spacing `spacing_m`, considered inside `keep(x, y)`.
pub fn edge_stats(items: &[PatchInstance], edge_m: f64, spacing_m: f64, keep: &dyn Fn(f64, f64) -> bool) -> EdgeStats {
    let strip = spacing_m.max(0.5);
    let (mut n_strip, mut n_int) = (0usize, 0usize);
    let mut hist = [0usize; 64];
    let mut considered = 0usize;
    // Strip and histogram statistics only over whole cells: a cell with any instance outside `keep` is cut by the patch edge.
    let cut: std::collections::HashSet<u64> = items.iter().filter(|p| !keep(p.x, p.y)).map(|p| p.cell.raw()).collect();
    for p in items.iter().filter(|p| !cut.contains(&p.cell.raw())) {
        let (u, v) = cell_uv(p.cell, p.inst.dir);
        let de = u.min(1.0 - u).min(v).min(1.0 - v) * edge_m;
        if de < strip {
            n_strip += 1;
        } else if de >= 2.0 * strip {
            n_int += 1;
        }
        let (hx, hy) = (((u * 8.0) as usize).min(7), ((v * 8.0) as usize).min(7));
        hist[hy * 8 + hx] += 1;
        considered += 1;
    }
    // Areas per unit cell: strip = 1 - (1 - 2w)^2, interior = (1 - 4w)^2 with w = strip / edge.
    let w = strip / edge_m;
    let a_strip = 1.0 - (1.0 - 2.0 * w) * (1.0 - 2.0 * w);
    let a_int = (1.0 - 4.0 * w).max(0.0) * (1.0 - 4.0 * w).max(0.0);
    let strip_over_interior = (n_strip as f64 / a_strip) / (n_int as f64 / a_int).max(1e-12);
    let expect = considered as f64 / 64.0;
    let chi2 =
        if expect > 0.0 { hist.iter().map(|&c| (c as f64 - expect) * (c as f64 - expect) / expect).sum::<f64>() / 63.0 } else { f64::NAN };
    let b = Buckets::new(items, spacing_m.max(1.0) * 2.0);
    let (mut cross, mut same) = (Vec::new(), Vec::new());
    let (mut close_cross, mut close_same) = (0usize, 0usize);
    for (i, p) in items.iter().enumerate().filter(|(_, p)| keep(p.x, p.y)) {
        let mut best = (f64::INFINITY, false);
        for j in b.near(p.x, p.y, spacing_m.max(1.0) * 2.0) {
            if j == i {
                continue;
            }
            let q = &items[j];
            let d = libm::hypot(p.x - q.x, p.y - q.y);
            if d < best.0 {
                best = (d, q.cell != p.cell);
            }
        }
        if best.0.is_finite() {
            if best.1 {
                cross.push(best.0);
                close_cross += usize::from(best.0 < 0.25 * spacing_m);
            } else {
                same.push(best.0);
                close_same += usize::from(best.0 < 0.25 * spacing_m);
            }
        }
    }
    EdgeStats {
        strip_over_interior,
        nn_cross_p1_m: pct(&mut cross, 0.01),
        nn_same_p1_m: pct(&mut same, 0.01),
        close_cross_frac: close_cross as f64 / considered.max(1) as f64,
        close_same_frac: close_same as f64 / considered.max(1) as f64,
        uv_chi2_per_dof: chi2,
    }
}

/// Class-boundary statistics on a block grid: grass and rock density in blocks on either side of the CPU material boundary
/// (rock or scree dominant against not) against the interiors, and blocks empty of both classes.
#[derive(Clone, Debug, Default)]
pub struct BoundaryStats {
    pub blocks_boundary: usize,
    pub blocks_interior: usize,
    /// Grass per m2 in grassy boundary blocks / grassy interior blocks.
    pub grass_boundary_over_interior: f64,
    /// Rock per m2 in rocky boundary blocks / rocky interior blocks.
    pub rock_boundary_over_interior: f64,
    /// Share of boundary blocks with no instance of either class.
    pub empty_boundary_frac: f64,
    /// Share of interior blocks with no instance of either class.
    pub empty_interior_frac: f64,
    /// Largest grass-density ratio between 4-neighbour grassy blocks across the boundary row (p95 over the boundary).
    pub grass_step_p95: f64,
}

/// Boundary statistics on `block_m` blocks over `[-half, half]^2`, with `rockish(x, y)` the CPU dominant-material test.
pub fn boundary_stats(
    rocks: &[PatchInstance],
    grass: &[PatchInstance],
    half_m: f64,
    block_m: f64,
    rockish: &dyn Fn(f64, f64) -> bool,
) -> BoundaryStats {
    let nb = (2.0 * half_m / block_m) as i64;
    let idx = |x: f64, y: f64| -> Option<(i64, i64)> {
        let (i, j) = (((x + half_m) / block_m).floor() as i64, ((y + half_m) / block_m).floor() as i64);
        (i >= 0 && j >= 0 && i < nb && j < nb).then_some((i, j))
    };
    let mut gc: HashMap<(i64, i64), usize> = HashMap::new();
    let mut rc: HashMap<(i64, i64), usize> = HashMap::new();
    for g in grass {
        if let Some(k) = idx(g.x, g.y) {
            *gc.entry(k).or_default() += 1;
        }
    }
    for r in rocks {
        if let Some(k) = idx(r.x, r.y) {
            *rc.entry(k).or_default() += 1;
        }
    }
    let flag: HashMap<(i64, i64), bool> = (0..nb)
        .flat_map(|i| (0..nb).map(move |j| (i, j)))
        .map(|(i, j)| ((i, j), rockish(-half_m + (i as f64 + 0.5) * block_m, -half_m + (j as f64 + 0.5) * block_m)))
        .collect();
    let mut s = BoundaryStats::default();
    let (mut gb, mut gbn, mut gi, mut gin, mut rb, mut rbn, mut ri, mut rin) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut eb, mut ei) = (0usize, 0usize);
    let mut steps = Vec::new();
    for i in 0..nb {
        for j in 0..nb {
            let f = flag[&(i, j)];
            let nbrs = [(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)];
            let boundary = nbrs.iter().any(|k| flag.get(k).is_some_and(|&g| g != f));
            let g = gc.get(&(i, j)).copied().unwrap_or(0);
            let r = rc.get(&(i, j)).copied().unwrap_or(0);
            if boundary {
                s.blocks_boundary += 1;
                eb += usize::from(g == 0 && r == 0);
                if f {
                    rb += r;
                    rbn += 1;
                } else {
                    gb += g;
                    gbn += 1;
                    for k in nbrs {
                        if flag.get(&k) == Some(&false) {
                            let g2 = gc.get(&k).copied().unwrap_or(0);
                            let (a, b) = (g.max(g2) as f64 + 1.0, g.min(g2) as f64 + 1.0);
                            steps.push(a / b);
                        }
                    }
                }
            } else {
                s.blocks_interior += 1;
                ei += usize::from(g == 0 && r == 0);
                if f {
                    ri += r;
                    rin += 1;
                } else {
                    gi += g;
                    gin += 1;
                }
            }
        }
    }
    let ratio = |a: usize, an: usize, b: usize, bn: usize| (a as f64 / an.max(1) as f64) / (b as f64 / bn.max(1) as f64).max(1e-12);
    s.grass_boundary_over_interior = ratio(gb, gbn, gi, gin);
    s.rock_boundary_over_interior = ratio(rb, rbn, ri, rin);
    s.empty_boundary_frac = eb as f64 / s.blocks_boundary.max(1) as f64;
    s.empty_interior_frac = ei as f64 / s.blocks_interior.max(1) as f64;
    s.grass_step_p95 = pct(&mut steps, 0.95);
    s
}

/// Bit pattern of a placement result for 1-against-N-thread comparisons (CON-14).
pub fn instance_bits(v: &[PlacedInstance]) -> Vec<u64> {
    let mut out = Vec::with_capacity(v.len() * 8);
    for i in v {
        out.extend([
            u64::from(i.kind_id),
            i.dir.x.to_bits(),
            i.dir.y.to_bits(),
            i.dir.z.to_bits(),
            i.height_m.to_bits(),
            i.normal.x.to_bits(),
            i.thin_rank.to_bits(),
            u64::from(i.cell_local_offset_m[0].to_bits()),
        ]);
    }
    out
}
