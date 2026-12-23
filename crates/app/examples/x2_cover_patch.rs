//! X2 spike (S-Instancing-1): rocks and grass on one real terrain patch of the default Earth world; tier-A overlap census per
//! mechanism, the D2 options, 1-against-N-thread bit equality and build ms per cell. Off by default; spike branch only.
//!
//! `cargo run --release -p planet --example x2_cover_patch -- [--place piedmont|alpine] [--half 100] [--threads 8] [--out DIR]`
//!
//! Patches: piedmont (SPIKE-166 place 18.625197, -0.433236: the crop-3 rock/meadow edge of `piedmont-m300` is searched for
//! within 700 m of the place) and the alpine golden pose (`lit_default_world_alpine_30m_lowsun`: the same in-memory alpine
//! ridge layer, the patch 150 m ahead of the camera). World: `default_world(14, R)`, class source, in-memory bake.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Instant;

use planet::worldfield::WorldTerrain;
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{TileId, Vec3};
use planet_editor::cover_patch::{
    boundary_stats, contact_blend_split, deepest_overlap, edge_stats, instance_bits, place_cell_shared, suppress_by_footprint,
    x2_kind_table, Buckets, LocalFrame, PatchInstance, GRASS, GRASS_RANGE_M, ROCKISH_MATERIALS, SCREE,
};
use planet_editor::cover_suitability::{
    canonical_surface_normal, cell_spherical_area_m2, place_cell_with, placement_level_for_edge, CoverClass, CoverKindTable,
    PlacementCellResult,
};
use planet_editor::material_probe::MaterialProbe;
use planet_generators::height::HeightField;
use planet_world_def::region::SURFACE_TYPES;
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;
const COVER_SEED: u64 = 0x5832;

#[path = "x2_shared/layer.rs"]
mod layer;
use layer::{alpine_pose, open_world};

/// One cached GEN-221 read: drivers, surface type, CPU dominant material.
#[derive(Clone, Copy)]
struct Read {
    drivers: [f64; 11],
    st: Option<usize>,
    dominant: u16,
}

struct World {
    world: WorldTerrain,
    field: Arc<dyn HeightField>,
    table: SurfaceMaterialTable,
    cache: RwLock<HashMap<[u64; 3], Read>>,
}

impl World {
    fn read(&self, d: Vec3) -> Read {
        let key = [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()];
        if let Some(r) = self.cache.read().unwrap().get(&key) {
            return *r;
        }
        let p = self.world.surface_material_probe_with(self.field.as_ref(), d).expect("GEN-221 probe");
        let mut drivers = [0.0; 11];
        for r in &p.drivers {
            drivers[r.index] = r.value;
        }
        let st = p.surface_type_name.as_deref().and_then(|n| SURFACE_TYPES.iter().position(|s| s.name == n));
        let r = Read { drivers, st, dominant: p.dominant_id };
        self.cache.write().unwrap().insert(key, r);
        r
    }
    fn h(&self, d: Vec3) -> f64 {
        self.field.height(d)
    }
    /// The drawn material's dominant id: GEN-221's drivers with slope from the mesh-normal baseline (the GPU's per-fragment slope).
    fn drawn_dominant(&self, d: Vec3, baseline_m: f64) -> u16 {
        let mut r = self.read(d);
        let (_, slope) = canonical_surface_normal(d, R, baseline_m, &|q| self.h(q));
        r.drivers[0] = libm::cos(slope.to_radians());
        MaterialProbe::from_drivers(&self.table, r.drivers, r.st).dominant_id
    }
    /// Drawn mesh height at `level` (32 cells a tile; bilinear over the vertex quad; no morph, no ADR 0144 filtering, no quantisation).
    fn drawn_h(&self, d: Vec3, level: u8) -> f64 {
        let tile = TileId::from_direction(&TangentWarp, d, level);
        let (s0, s1, t0, t1) = tile.bounds();
        let (face, s, t) = direction_to_face(&TangentWarp, d);
        let n = 32.0;
        let (fx, fy) = ((s - s0) / (s1 - s0) * n, (t - t0) / (t1 - t0) * n);
        let (i, j) = (fx.floor().clamp(0.0, n - 1.0), fy.floor().clamp(0.0, n - 1.0));
        let (wx, wy) = (fx - i, fy - j);
        let v = |a: f64, b: f64| self.h(face_to_direction(&TangentWarp, face, s0 + (s1 - s0) * a / n, t0 + (t1 - t0) * b / n));
        let (h00, h10, h01, h11) = (v(i, j), v(i + 1.0, j), v(i, j + 1.0), v(i + 1.0, j + 1.0));
        (h00 * (1.0 - wx) + h10 * wx) * (1.0 - wy) + (h01 * (1.0 - wx) + h11 * wx) * wy
    }
}

fn cells_covering(frame: &LocalFrame, half_m: f64, level: u8) -> Vec<TileId> {
    let mut set = std::collections::BTreeMap::new();
    let step = 4.0;
    let mut y = -half_m;
    while y <= half_m {
        let mut x = -half_m;
        while x <= half_m {
            let t = TileId::from_direction(&TangentWarp, frame.dir(x, y), level);
            set.insert(t.raw(), t);
            x += step;
        }
        y += step;
    }
    set.into_values().collect()
}

fn place_class(
    w: &World,
    cells: &[TileId],
    class: CoverClass,
    table: &CoverKindTable,
    baseline: f64,
    threads: usize,
) -> (Vec<PlacementCellResult>, Vec<f64>) {
    let run = |chunk: &[TileId]| -> Vec<(PlacementCellResult, f64)> {
        chunk
            .iter()
            .map(|&c| {
                let t = Instant::now();
                let r = place_cell_with(
                    c,
                    class,
                    R,
                    COVER_SEED,
                    &w.table,
                    table,
                    &|d| {
                        let r = w.read(d);
                        (r.drivers, r.st)
                    },
                    &|d| w.h(d),
                    &|d| w.read(d).drivers[2],
                    baseline,
                );
                (r, t.elapsed().as_secs_f64() * 1e3)
            })
            .collect()
    };
    let out: Vec<(PlacementCellResult, f64)> = if threads <= 1 {
        run(cells)
    } else {
        let size = cells.len().div_ceil(threads).max(1);
        std::thread::scope(|s| {
            let hs: Vec<_> = cells.chunks(size).map(|ch| s.spawn(move || run(ch))).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        })
    };
    out.into_iter().unzip()
}

fn to_patch(res: &[PlacementCellResult], frame: &LocalFrame) -> Vec<PatchInstance> {
    res.iter().flat_map(|r| r.instances.iter().map(move |i| PatchInstance::new(r.cell, i.clone(), frame))).collect()
}

fn pctl(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

struct Opts {
    place: String,
    half: f64,
    threads: usize,
    out: PathBuf,
    baseline: f64,
    regions: Option<PathBuf>,
}

fn main() -> Result<(), String> {
    let mut o =
        Opts { place: "piedmont".into(), half: 100.0, threads: 8, out: PathBuf::from("target/review/x2"), baseline: 0.0, regions: None };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--place" => o.place = val()?,
            "--half" => o.half = val()?.parse().map_err(|e| format!("{e}"))?,
            "--threads" => o.threads = val()?.parse().map_err(|e| format!("{e}"))?,
            "--out" => o.out = PathBuf::from(val()?),
            "--baseline" => o.baseline = val()?.parse().map_err(|e| format!("{e}"))?,
            "--regions" => o.regions = Some(PathBuf::from(val()?)),
            x => return Err(format!("unknown option {x}")),
        }
    }
    std::fs::create_dir_all(&o.out).map_err(|e| e.to_string())?;
    let world = open_world(&o.place, o.regions.as_deref())?;
    let (search_centre, search_half) = match o.place.as_str() {
        "piedmont" => (Vec3::from_lat_lon(18.625197f64.to_radians(), (-0.433236f64).to_radians()), 500.0),
        "alpine" => {
            let (up, fwd) = alpine_pose();
            ((up * R + fwd * 250.0).normalized(), 200.0)
        }
        p => return Err(format!("unknown place {p}")),
    };
    let field = world.field()?;
    let w = World {
        table: world.definition().surface_material(planet_world_def::BodyId::PLANET).into_owned(),
        world,
        field,
        cache: RwLock::new(HashMap::new()),
    };
    let lr = placement_level_for_edge(R, CoverClass::Rock.default_cell_edge_m());
    let lg = placement_level_for_edge(R, CoverClass::GroundCover.default_cell_edge_m());
    // Mesh-normal baseline: the L16 vertex spacing (the golden's finest level, 32 cells a tile) unless --baseline is given.
    let l16_edge = libm::sqrt(cell_spherical_area_m2(TileId::from_direction(&TangentWarp, search_centre, 16), R)) / 32.0;
    let baseline = if o.baseline > 0.0 { o.baseline } else { l16_edge };
    let mut rep = String::new();
    writeln!(
        rep,
        "# X2 census: {}\nworld: {} ({})\nrock level L{lr}, grass level L{lg}; slope baseline {baseline:.2} m (mesh normal at L16)\n",
        o.place,
        w.world.describe(),
        w.world.id()
    )
    .unwrap();

    // 1. Find the patch: the window with the most rock/meadow boundary crossings on a 20 m scan of CPU dominant material.
    let sframe = LocalFrame::new(search_centre, R);
    let step = 20.0;
    let n = (2.0 * search_half / step) as i64;
    let mut grid = vec![false; (n * n) as usize];
    let mut hist: HashMap<u16, usize> = HashMap::new();
    for j in 0..n {
        for i in 0..n {
            let d = sframe.dir(-search_half + (i as f64 + 0.5) * step, -search_half + (j as f64 + 0.5) * step);
            let r = w.read(d);
            *hist.entry(r.dominant).or_default() += 1;
            grid[(j * n + i) as usize] = ROCKISH_MATERIALS.contains(&r.dominant);
        }
    }
    let win = (2.0 * o.half / step) as i64;
    let mut best = (0usize, 0i64, 0i64);
    for j0 in 0..=(n - win) {
        for i0 in 0..=(n - win) {
            let mut c = 0;
            for j in j0..j0 + win {
                for i in i0..i0 + win - 1 {
                    c += usize::from(grid[(j * n + i) as usize] != grid[(j * n + i + 1) as usize]);
                }
            }
            for j in j0..j0 + win - 1 {
                for i in i0..i0 + win {
                    c += usize::from(grid[(j * n + i) as usize] != grid[((j + 1) * n + i) as usize]);
                }
            }
            if c > best.0 {
                best = (c, i0, j0);
            }
        }
    }
    let cx = -search_half + (best.1 as f64 + win as f64 * 0.5) * step;
    let cy = -search_half + (best.2 as f64 + win as f64 * 0.5) * step;
    let centre = sframe.dir(cx, cy);
    let mut hv: Vec<_> = hist.into_iter().collect();
    hv.sort();
    let names: Vec<String> = hv.iter().map(|(id, c)| format!("{}={c}", w.table.name(*id).unwrap_or("?"))).collect();
    let lat = libm::asin(centre.z).to_degrees();
    let lon = libm::atan2(centre.y, centre.x).to_degrees();
    writeln!(rep, "scan {}x{} m at 20 m: dominant {}\npatch centre ({cx:.0}, {cy:.0}) m from the search centre = lat {lat:.6}, lon {lon:.6}; {} boundary crossings; half {} m\n", 2.0 * search_half, 2.0 * search_half, names.join(" "), best.0, o.half).unwrap();
    let frame = LocalFrame::new(centre, R);
    let half = o.half;
    let inside = |x: f64, y: f64| x.abs() <= half && y.abs() <= half;

    // 2. Place both classes (independent fields, ADR 0145 as written), 1 and N threads, cold caches for each timing.
    let table = x2_kind_table();
    let rock_cells = cells_covering(&frame, half + 8.0, lr);
    let grass_cells = cells_covering(&frame, half + 8.0, lg);
    w.cache.write().unwrap().clear();
    let (rock_res, rock_ms) = place_class(&w, &rock_cells, CoverClass::Rock, &table, baseline, 1);
    w.cache.write().unwrap().clear();
    let t0 = Instant::now();
    let (grass_res, grass_ms) = place_class(&w, &grass_cells, CoverClass::GroundCover, &table, baseline, 1);
    let grass_1t_s = t0.elapsed().as_secs_f64();
    let warm_t = Instant::now();
    let (_, grass_warm_ms) = place_class(&w, &grass_cells, CoverClass::GroundCover, &table, baseline, 1);
    let _ = warm_t;
    w.cache.write().unwrap().clear();
    let t1 = Instant::now();
    let (grass_nt, _) = place_class(&w, &grass_cells, CoverClass::GroundCover, &table, baseline, o.threads);
    let grass_nt_s = t1.elapsed().as_secs_f64();
    w.cache.write().unwrap().clear();
    let (rock_nt, _) = place_class(&w, &rock_cells, CoverClass::Rock, &table, baseline, o.threads);
    let bits = |v: &[PlacementCellResult]| -> Vec<u64> { v.iter().flat_map(|r| instance_bits(&r.instances)).collect() };
    let eq_g = bits(&grass_res) == bits(&grass_nt);
    let eq_r = bits(&rock_res) == bits(&rock_nt);
    let stat = |v: &[f64]| {
        let mut c = v.to_vec();
        (c.iter().sum::<f64>() / c.len().max(1) as f64, pctl(&mut c, 0.95))
    };
    let (rm, rp) = stat(&rock_ms);
    let (gm, gp) = stat(&grass_ms);
    let (gwm, gwp) = stat(&grass_warm_ms);
    let rc: usize = rock_res.iter().map(|r| r.candidate_count).sum();
    let gc: usize = grass_res.iter().map(|r| r.candidate_count).sum();
    writeln!(rep, "## Func and num\n| check | value |\n|---|---|\n| rock cells / candidates | {} / {rc} |\n| grass cells / candidates | {} / {gc} |\n| rock build ms per cell, cold (mean / p95) | {rm:.1} / {rp:.1} |\n| grass build ms per cell, cold (mean / p95) | {gm:.1} / {gp:.1} |\n| grass build ms per cell, warm GEN-221 cache (mean / p95) | {gwm:.1} / {gwp:.1} |\n| grass all cells 1 thread / {} threads (s) | {grass_1t_s:.2} / {grass_nt_s:.2} |\n| bit-exact 1 vs {} threads (rock, grass) | {eq_r}, {eq_g} |\n", rock_cells.len(), grass_cells.len(), o.threads, o.threads).unwrap();

    let rocks_all = to_patch(&rock_res, &frame);
    let grass_all = to_patch(&grass_res, &frame);
    let rocks: Vec<PatchInstance> = rocks_all.iter().filter(|p| inside(p.x, p.y)).cloned().collect();
    let grass: Vec<PatchInstance> = grass_all.iter().filter(|p| inside(p.x, p.y)).cloned().collect();

    // 3. D2 options.
    let grass_b = suppress_by_footprint(&grass, &rocks_all);
    let (fringe, poke) = contact_blend_split(&grass, &rocks_all);
    let t2 = Instant::now();
    let mut rocks_c_all = Vec::new();
    let mut grass_c_all = Vec::new();
    let mut shared_ms = Vec::new();
    for &c in &grass_cells {
        let tc = Instant::now();
        let (r, g) = place_cell_shared(
            c,
            R,
            COVER_SEED,
            &w.table,
            &table,
            &|d| {
                let r = w.read(d);
                (r.drivers, r.st)
            },
            &|d| w.h(d),
            &|d| w.read(d).drivers[2],
            baseline,
        );
        shared_ms.push(tc.elapsed().as_secs_f64() * 1e3);
        rocks_c_all.extend(r.into_iter().map(|i| PatchInstance::new(c, i, &frame)));
        grass_c_all.extend(g.into_iter().map(|i| PatchInstance::new(c, i, &frame)));
    }
    let _ = t2;
    let rocks_c: Vec<PatchInstance> = rocks_c_all.iter().filter(|p| inside(p.x, p.y)).cloned().collect();
    let grass_c: Vec<PatchInstance> = grass_c_all.iter().filter(|p| inside(p.x, p.y)).cloned().collect();
    // Footprint suppression cost: a grass cell reads every rock cell within MAX_ROCK_FOOTPRINT_M (here the rock cells are already built).
    let tb = Instant::now();
    let _ = suppress_by_footprint(&grass_all, &rocks_all);
    let suppress_ms_cell = tb.elapsed().as_secs_f64() * 1e3 / grass_cells.len() as f64;

    // 4. Census per mechanism.
    let rockish = |x: f64, y: f64| ROCKISH_MATERIALS.contains(&w.read(frame.dir(x, y)).dominant);
    let area = (2.0 * half) * (2.0 * half);
    writeln!(rep, "## Census per mechanism (inside the {:.0} x {:.0} m patch)\n| metric | A independent | B footprint suppression | C shared stream | D contact blend (A + presentation) |\n|---|---|---|---|---|", 2.0 * half, 2.0 * half).unwrap();
    let overl = |g: &[PatchInstance], r: &[PatchInstance]| {
        let b = Buckets::new(r, 4.0);
        g.iter().filter(|x| deepest_overlap(x, r, &b).is_some()).count()
    };
    let (oa, ob, oc) = (overl(&grass, &rocks_all), overl(&grass_b, &rocks_all), overl(&grass_c, &rocks_c_all));
    let row = |name: &str, a: String, b: String, c: String, d: String| format!("| {name} | {a} | {b} | {c} | {d} |\n");
    rep += &row(
        "rocks / grass placed",
        format!("{} / {}", rocks.len(), grass.len()),
        format!("{} / {}", rocks.len(), grass_b.len()),
        format!("{} / {}", rocks_c.len(), grass_c.len()),
        "as A".into(),
    );
    rep += &row(
        "rock / grass per 100 m2",
        format!("{:.2} / {:.1}", rocks.len() as f64 * 100.0 / area, grass.len() as f64 * 100.0 / area),
        format!("{:.2} / {:.1}", rocks.len() as f64 * 100.0 / area, grass_b.len() as f64 * 100.0 / area),
        format!("{:.2} / {:.1}", rocks_c.len() as f64 * 100.0 / area, grass_c.len() as f64 * 100.0 / area),
        "as A".into(),
    );
    let pm = |a: usize, b: usize| format!("{a} ({:.1} per mille)", a as f64 * 1000.0 / b.max(1) as f64);
    rep += &row(
        "grass centres inside a rock footprint",
        pm(oa, grass.len()),
        pm(ob, grass_b.len()),
        pm(oc, grass_c.len()),
        format!("{poke} poke through, {fringe} hidden at the foot"),
    );
    let on_rock = |g: &[PatchInstance]| g.iter().filter(|x| ROCKISH_MATERIALS.contains(&w.read(x.inst.dir).dominant)).count();
    let on_drawn_rock =
        |g: &[PatchInstance]| g.iter().filter(|x| ROCKISH_MATERIALS.contains(&w.drawn_dominant(x.inst.dir, baseline))).count();
    let rock_on_drawn_grass =
        |r: &[PatchInstance]| r.iter().filter(|x| !ROCKISH_MATERIALS.contains(&w.drawn_dominant(x.inst.dir, baseline))).count();
    let (ga, gb2, gcn) = (on_rock(&grass), on_rock(&grass_b), on_rock(&grass_c));
    rep += &row(
        "grass on CPU rock or scree (GEN-221 dominant)",
        pm(ga, grass.len()),
        pm(gb2, grass_b.len()),
        pm(gcn, grass_c.len()),
        "as A".into(),
    );
    let (da, db, dc) = (on_drawn_rock(&grass), on_drawn_rock(&grass_b), on_drawn_rock(&grass_c));
    rep += &row(
        "grass on drawn rock or scree (mesh-normal slope)",
        pm(da, grass.len()),
        pm(db, grass_b.len()),
        pm(dc, grass_c.len()),
        "as A".into(),
    );
    let (ra, rcn) = (rock_on_drawn_grass(&rocks), rock_on_drawn_grass(&rocks_c));
    rep += &row("rocks on drawn non-rock ground", pm(ra, rocks.len()), pm(ra, rocks.len()), pm(rcn, rocks_c.len()), "as A".into());
    let sc_total = rocks.iter().filter(|p| p.inst.kind_id == SCREE).count();
    let face_above = rocks
        .iter()
        .filter(|p| p.inst.kind_id == SCREE)
        .filter(|p| {
            let n = p.inst.normal;
            let up = p.inst.dir;
            let horiz = n - up * n.dot(up);
            if horiz.length() < 1e-9 {
                return false;
            }
            let uphill = (horiz * -1.0).normalized();
            [8.0, 16.0, 24.0].iter().any(|&m| {
                let q = (up + uphill * (m / R)).normalized();
                canonical_surface_normal(q, R, baseline, &|d| w.h(d)).1 >= 40.0
            })
        })
        .count();
    rep += &row(
        "scree with a >= 40 deg face within 24 m upslope",
        format!("{face_above} of {sc_total}"),
        "as A".into(),
        "-".into(),
        "as A".into(),
    );
    let bs = |r: &[PatchInstance], g: &[PatchInstance]| boundary_stats(r, g, half, 4.0, &rockish);
    let (ba, bb, bc) = (bs(&rocks, &grass), bs(&rocks, &grass_b), bs(&rocks_c, &grass_c));
    let f2 = |x: f64| format!("{x:.2}");
    rep += &row(
        "boundary blocks (4 m) / interior",
        format!("{} / {}", ba.blocks_boundary, ba.blocks_interior),
        "as A".into(),
        "as A".into(),
        "as A".into(),
    );
    rep += &row(
        "grass density boundary / interior (grassy side)",
        f2(ba.grass_boundary_over_interior),
        f2(bb.grass_boundary_over_interior),
        f2(bc.grass_boundary_over_interior),
        "as A".into(),
    );
    rep += &row(
        "rock density boundary / interior (rocky side)",
        f2(ba.rock_boundary_over_interior),
        f2(bb.rock_boundary_over_interior),
        f2(bc.rock_boundary_over_interior),
        "as A".into(),
    );
    rep += &row(
        "empty blocks boundary / interior",
        format!("{:.2} / {:.2}", ba.empty_boundary_frac, ba.empty_interior_frac),
        format!("{:.2} / {:.2}", bb.empty_boundary_frac, bb.empty_interior_frac),
        format!("{:.2} / {:.2}", bc.empty_boundary_frac, bc.empty_interior_frac),
        "as A".into(),
    );
    rep += &row(
        "grass step across neighbouring boundary blocks (p95 ratio)",
        f2(ba.grass_step_p95),
        f2(bb.grass_step_p95),
        f2(bc.grass_step_p95),
        "as A".into(),
    );
    let rock_edge_m = libm::sqrt(cell_spherical_area_m2(rock_cells[0], R));
    let grass_edge_m = libm::sqrt(cell_spherical_area_m2(grass_cells[0], R));
    let es = |v: &[PatchInstance], e: f64, s: f64| edge_stats(v, e, s, &|x, y| inside(x, y));
    let (eg, er, egc) = (es(&grass_all, grass_edge_m, 1.0), es(&rocks_all, rock_edge_m, 6.0), es(&grass_c_all, grass_edge_m, 1.0));
    let ef = |e: &planet_editor::cover_patch::EdgeStats| {
        format!(
            "strip/int {:.2}; NN p1 cross {:.2} m vs same {:.2} m; close pairs cross {:.3} vs same {:.3}; uv chi2/dof {:.2}",
            e.strip_over_interior, e.nn_cross_p1_m, e.nn_same_p1_m, e.close_cross_frac, e.close_same_frac, e.uv_chi2_per_dof
        )
    };
    rep += &row(
        "grass at cell edges",
        ef(&eg),
        ef(&es(&suppress_by_footprint(&grass_all, &rocks_all), grass_edge_m, 1.0)),
        ef(&egc),
        "as A".into(),
    );
    rep += &row("rocks at cell edges", ef(&er), ef(&er), "rocks on the grass tier".into(), "as A".into());
    rep += &row(
        "build ms per grass cell (incl. rock read)",
        format!("{gm:.1}"),
        format!("{gm:.1} + rock cells + {suppress_ms_cell:.2} suppression"),
        format!("{:.1}", stat(&shared_ms).0),
        format!("{gm:.1}"),
    );
    rep += &row(
        "grass cell region footprint widening",
        "0".into(),
        format!("+{} m (rock reach)", planet_editor::cover_patch::MAX_ROCK_FOOTPRINT_M),
        "0, but rocks forced to the grass tier".into(),
        "0".into(),
    );

    // 5. Base gap per class (IC5, tier-A twin): |h(dir) - drawn mesh| at the level the instance would sit on.
    writeln!(rep, "\n## Base gap per class (IC5 twin: no morph, no ADR 0144 filter, no quantisation)\n| class | level | n | p95 m | max m |\n|---|---|---|---|---|").unwrap();
    for (name, v, levels) in [("grass (<= 45 m)", &grass, vec![16u8, 15]), ("rock (<= 120 m)", &rocks, vec![16u8, 15, 14])] {
        for l in levels {
            let mut gaps: Vec<f64> = v.iter().map(|p| (p.inst.height_m - w.drawn_h(p.inst.dir, l)).abs()).collect();
            let n = gaps.len();
            let p95 = pctl(&mut gaps, 0.95);
            let mx = gaps.last().copied().unwrap_or(f64::NAN);
            writeln!(rep, "| {name} | L{l} | {n} | {p95:.3} | {mx:.3} |").unwrap();
        }
    }
    let _ = GRASS_RANGE_M;
    let _ = GRASS;

    // 6. Instances CSV for the boundary sheet.
    let mut csv = String::from("option,class,kind,x,y,r,height_m,dir_x,dir_y,dir_z\n");
    for (opt, r, g) in [("A", &rocks, &grass), ("B", &rocks, &grass_b), ("C", &rocks_c, &grass_c)] {
        for p in r.iter().chain(g.iter()) {
            writeln!(
                csv,
                "{opt},{},{},{:.3},{:.3},{:.3},{:.3},{:.17},{:.17},{:.17}",
                p.inst.class.name(),
                p.inst.kind_id,
                p.x,
                p.y,
                p.r,
                p.inst.height_m,
                p.inst.dir.x,
                p.inst.dir.y,
                p.inst.dir.z
            )
            .unwrap();
        }
    }
    // Material map at 1 m for the sheet (CPU dominant and drawn dominant).
    let mut map = String::from("x,y,cpu,drawn\n");
    let mut y = -half;
    while y < half {
        let mut x = -half;
        while x < half {
            let d = frame.dir(x + 0.5, y + 0.5);
            writeln!(map, "{},{},{},{}", x + 0.5, y + 0.5, w.read(d).dominant, w.drawn_dominant(d, baseline)).unwrap();
            x += 1.0;
        }
        y += 1.0;
    }
    // Maps dump: height + slope grid (1 m, padded 60 m for smoothing) and cell borders (patch-local corners).
    let pad = 60.0;
    let mut hm = String::from(
        "x,y,h,slope_deg
",
    );
    let mut y = -half - pad;
    while y < half + pad {
        let mut x = -half - pad;
        while x < half + pad {
            let d = frame.dir(x + 0.5, y + 0.5);
            let (_, sl) = canonical_surface_normal(d, R, baseline, &|q| w.h(q));
            writeln!(hm, "{},{},{:.6},{:.4}", x + 0.5, y + 0.5, w.h(d), sl).unwrap();
            x += 1.0;
        }
        y += 1.0;
    }
    let mut cb = String::from(
        "class,x0,y0,x1,y1,x2,y2,x3,y3
",
    );
    for (name, cells) in [("rock", &rock_cells), ("grass", &grass_cells)] {
        for c in cells.iter() {
            let (s0, s1, t0, t1) = c.bounds();
            let face = c.face();
            let mut line = name.to_string();
            for (s, t) in [(s0, t0), (s1, t0), (s1, t1), (s0, t1)] {
                let (x, y) = frame.xy(face_to_direction(&TangentWarp, face, s, t));
                write!(line, ",{x:.3},{y:.3}").unwrap();
            }
            writeln!(cb, "{line}").unwrap();
        }
    }
    std::fs::write(o.out.join(format!("{}-heights.csv", o.place)), hm).map_err(|e| e.to_string())?;
    std::fs::write(o.out.join(format!("{}-cells.csv", o.place)), cb).map_err(|e| e.to_string())?;
    std::fs::write(o.out.join(format!("{}-instances.csv", o.place)), csv).map_err(|e| e.to_string())?;
    std::fs::write(o.out.join(format!("{}-materials.csv", o.place)), map).map_err(|e| e.to_string())?;
    std::fs::write(o.out.join(format!("{}-census.md", o.place)), &rep).map_err(|e| e.to_string())?;
    println!("{rep}");
    Ok(())
}
