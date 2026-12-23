//! SPIKE-168 (S-Instancing-2 P2): the cover-distribution model on X2's patches. Neutral (X2's placement; pictures with X2's
//! footprint suppression B) against the full model with the proposal's section 5 first values. Tier-A numbers on the real
//! patch: neutral bit-identical to X2, window mean per kind, VMR and g(r), 1 vs N threads; CSVs for the maps and the sheet.
//!
//! `cargo run --release -p planet --example p2_cover_distribution -- --place piedmont|alpine [--half 60] [--threads 8]
//!  [--regions FILE] [--out DIR]`

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use planet::worldfield::WorldTerrain;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{TileId, Vec3};
use planet_editor::cover_distribution::{
    class_bit, higher_density_at, p2_retuned_values, pair_correlation, place_cell_dist, quadrat_vmr, DistMark, DistTable, Footprint,
    HigherTier,
};
use planet_editor::cover_patch::{
    cell_uv, footprint_radius_m, instance_bits, suppress_by_footprint, x2_kind_table, LocalFrame, PatchInstance, BOULDER, GRASS,
    ROCKISH_MATERIALS, SCREE,
};
use planet_editor::cover_suitability::{
    canonical_surface_normal, cell_spherical_area_m2, place_cell_with, placement_level_for_edge, CellDensityLattice, CoverClass,
    CoverKindTable, PlacementCellResult,
};
use planet_generators::height::HeightField;
use planet_world_def::region::SURFACE_TYPES;
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;
const COVER_SEED: u64 = 0x5832;

#[path = "x2_shared/layer.rs"]
mod layer;
use layer::{alpine_pose, open_world};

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
}

fn cells_covering(frame: &LocalFrame, half_m: f64, level: u8) -> Vec<TileId> {
    let mut set = std::collections::BTreeMap::new();
    let mut y = -half_m;
    while y <= half_m {
        let mut x = -half_m;
        while x <= half_m {
            let t = TileId::from_direction(&TangentWarp, frame.dir(x, y), level);
            set.insert(t.raw(), t);
            x += 4.0;
        }
        y += 4.0;
    }
    set.into_values().collect()
}

type Placed = Vec<(PlacementCellResult, Vec<DistMark>)>;

fn par<T: Send>(cells: &[TileId], threads: usize, f: &(dyn Fn(TileId) -> T + Sync)) -> Vec<T> {
    if threads <= 1 {
        return cells.iter().map(|&c| f(c)).collect();
    }
    let size = cells.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        let hs: Vec<_> = cells.chunks(size).map(|ch| s.spawn(move || ch.iter().map(|&c| f(c)).collect::<Vec<T>>())).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

#[allow(clippy::too_many_arguments)]
fn place_dist(
    w: &World,
    cells: &[TileId],
    class: CoverClass,
    table: &CoverKindTable,
    dist: &DistTable,
    baseline: f64,
    higher: Option<&HigherTier>,
    threads: usize,
) -> (Placed, f64) {
    let t = Instant::now();
    let out = par(cells, threads, &|c| {
        place_cell_dist(
            c,
            class,
            R,
            COVER_SEED,
            &w.table,
            table,
            dist,
            &|d| {
                let r = w.read(d);
                (r.drivers, r.st)
            },
            &|d| w.h(d),
            &|d| w.read(d).drivers[2],
            baseline,
            higher,
        )
    });
    (out, t.elapsed().as_secs_f64() * 1e3 / cells.len().max(1) as f64)
}

fn bits(v: &Placed) -> Vec<u64> {
    v.iter()
        .flat_map(|(r, m)| {
            instance_bits(&r.instances).into_iter().chain(m.iter().flat_map(|k| [k.mask.to_bits(), k.ring_q.to_bits(), k.scale.to_bits()]))
        })
        .collect()
}

fn to_patch(v: &Placed, frame: &LocalFrame, scaled: bool) -> Vec<PatchInstance> {
    v.iter()
        .flat_map(|(r, m)| {
            r.instances.iter().zip(m.iter()).map(move |(i, k)| {
                let mut p = PatchInstance::new(r.cell, i.clone(), frame);
                if scaled {
                    p.r *= k.scale;
                }
                p
            })
        })
        .collect()
}

fn main() -> Result<(), String> {
    let (mut place, mut half, mut threads, mut out, mut regions) =
        ("piedmont".to_string(), 60.0f64, 8usize, PathBuf::from("target/review/p2"), None::<PathBuf>);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--place" => place = val()?,
            "--half" => half = val()?.parse().map_err(|e| format!("{e}"))?,
            "--threads" => threads = val()?.parse().map_err(|e| format!("{e}"))?,
            "--out" => out = PathBuf::from(val()?),
            "--regions" => regions = Some(PathBuf::from(val()?)),
            x => return Err(format!("unknown option {x}")),
        }
    }
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let world = open_world(&place, regions.as_deref())?;
    let (search_centre, search_half) = match place.as_str() {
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
    let baseline = libm::sqrt(cell_spherical_area_m2(TileId::from_direction(&TangentWarp, search_centre, 16), R)) / 32.0;

    // 1. X2's patch search (same scan, same window rule): the window with the most rock/meadow crossings.
    let sframe = LocalFrame::new(search_centre, R);
    let step = 20.0;
    let n = (2.0 * search_half / step) as i64;
    let mut grid = vec![false; (n * n) as usize];
    for j in 0..n {
        for i in 0..n {
            let d = sframe.dir(-search_half + (i as f64 + 0.5) * step, -search_half + (j as f64 + 0.5) * step);
            grid[(j * n + i) as usize] = ROCKISH_MATERIALS.contains(&w.read(d).dominant);
        }
    }
    let win = (2.0 * half / step) as i64;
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
    let lat = libm::asin(centre.z).to_degrees();
    let lon = libm::atan2(centre.y, centre.x).to_degrees();
    let frame = LocalFrame::new(centre, R);
    let inside = |x: f64, y: f64| x.abs() <= half && y.abs() <= half;
    let mut rep = String::new();
    writeln!(
        rep,
        "# P2 census: {place}\nworld: {}\npatch centre lat {lat:.6}, lon {lon:.6}; half {half} m; rock L{lr}, grass L{lg}; slope baseline {baseline:.2} m\n",
        w.world.describe()
    )
    .unwrap();

    let table = x2_kind_table();
    let neutral = DistTable::neutral(&table);
    // Revision 2026-12-23: the retuned values (grass g 0.55, scree g 0.9); no shrub kind in X2's table, so two tiers here.
    let full = p2_retuned_values();
    // Margins: grass cells 8 m past the patch; rock cells past those by the rock tier's footprint reach (kind table) plus the
    // grass ring width (the ring and suppression read support).
    let rock_list: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::Rock).collect();
    let gc_list: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::GroundCover).collect();
    let rock_reach = full.footprint_reach(&rock_list);
    let ring_w = full.kinds.iter().filter_map(|k| k.affinity).map(|a| a.width_m).fold(0.0, f64::max);
    let grass_cells = cells_covering(&frame, half + 8.0, lg);
    let rock_cells = cells_covering(&frame, half + 8.0 + rock_reach + ring_w, lr);

    // 2. Neutral against X2 (bit identity), both classes.
    let x2r: Vec<PlacementCellResult> = par(&rock_cells, threads, &|c| {
        place_cell_with(
            c,
            CoverClass::Rock,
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
        )
    });
    let x2g: Vec<PlacementCellResult> = par(&grass_cells, threads, &|c| {
        place_cell_with(
            c,
            CoverClass::GroundCover,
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
        )
    });
    let (nr, nr_ms) = place_dist(&w, &rock_cells, CoverClass::Rock, &table, &neutral, baseline, None, 1);
    let (ng, ng_ms) = place_dist(&w, &grass_cells, CoverClass::GroundCover, &table, &neutral, baseline, None, 1);
    let x2bits = |v: &[PlacementCellResult]| -> Vec<u64> { v.iter().flat_map(|r| instance_bits(&r.instances)).collect() };
    let nbits = |v: &Placed| -> Vec<u64> { v.iter().flat_map(|(r, _)| instance_bits(&r.instances)).collect() };
    let id_r = x2bits(&x2r) == nbits(&nr);
    let id_g = x2bits(&x2g) == nbits(&ng);

    writeln!(
        rep,
        "blue-noise table: committed data, hash {:#018x}; rock footprint reach {rock_reach:.2} m, ring width {ring_w} m
",
        planet_editor::cover_distribution::BLUE_TABLE_HASH
    )
    .unwrap();
    // 3. Full model: rocks, then grass over the full rocks (point evaluation of the rock tier, plus its suitability).
    let (fr, fr_ms) = place_dist(&w, &rock_cells, CoverClass::Rock, &table, &full, baseline, None, 1);
    let (fr_n, _) = place_dist(&w, &rock_cells, CoverClass::Rock, &table, &full, baseline, None, threads);
    let mut fps: Vec<(u64, usize, Footprint)> = Vec::new();
    for (res, marks) in &fr {
        for (k, (i, m)) in res.instances.iter().zip(marks.iter()).enumerate() {
            fps.push((
                res.cell.raw(),
                k,
                Footprint { p: i.dir * R, r: footprint_radius_m(i.kind_id, i.dir) * m.scale, class: CoverClass::Rock },
            ));
        }
    }
    fps.sort_by_key(|a| (a.0, a.1));
    let lattices: Mutex<HashMap<u64, Arc<CellDensityLattice>>> = Mutex::new(HashMap::new());
    let rock_kinds: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::Rock).map(|k| k.id).collect();
    let rock_u = |d: Vec3| -> Vec<planet_editor::cover_distribution::HigherKindU> {
        let cell = TileId::from_direction(&TangentWarp, d, lr);
        let got = lattices.lock().unwrap().get(&cell.raw()).cloned();
        let lat = match got {
            Some(l) => l,
            None => {
                let l = Arc::new(CellDensityLattice::build(cell, CoverClass::Rock, &w.table, &table, &|q| {
                    let r = w.read(q);
                    (r.drivers, r.st)
                }));
                lattices.lock().unwrap().insert(cell.raw(), Arc::clone(&l));
                l
            }
        };
        let (u, v) = cell_uv(cell, d);
        rock_kinds
            .iter()
            .copied()
            .zip(lat.sample_uv(u, v))
            .map(|(id, u)| planet_editor::cover_distribution::HigherKindU { id, class: CoverClass::Rock, u, spacing_m: 6.0 })
            .collect()
    };
    let ring_reads = std::sync::atomic::AtomicUsize::new(0);
    // The local form (rock masks at the point) can pass F_max (its density follows the clump peak), so revision 2 reads the
    // regional form only; the census row keeps its label with the regional normaliser.
    let dens_local = |d: Vec3| higher_density_at(&full, &rock_u(d), d, R, COVER_SEED, false);
    let _ = class_bit;
    let dens_regional = |d: Vec3| {
        ring_reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        higher_density_at(&full, &rock_u(d), d, R, COVER_SEED, false)
    };
    let fps: Vec<Footprint> = fps.into_iter().map(|x| x.2).collect();
    // Pictures use the regional normaliser (the proposal's literal form; tier A: closer to neutral than the local form).
    let tier_l = HigherTier::new(fps.clone(), 8.0, R, rock_reach, &dens_local);
    let (fg_reg, _) = place_dist(&w, &grass_cells, CoverClass::GroundCover, &table, &full, baseline, Some(&tier_l), threads);
    let tier = HigherTier::new(fps, 8.0, R, rock_reach, &dens_regional);
    ring_reads.store(0, std::sync::atomic::Ordering::Relaxed);
    let (fg, fg_ms) = place_dist(&w, &grass_cells, CoverClass::GroundCover, &table, &full, baseline, Some(&tier), 1);
    let reads_per_cell = ring_reads.load(std::sync::atomic::Ordering::Relaxed) as f64 / grass_cells.len() as f64;
    let (fg_n, _) = place_dist(&w, &grass_cells, CoverClass::GroundCover, &table, &full, baseline, Some(&tier), threads);
    let th_r = bits(&fr) == bits(&fr_n);
    let th_g = bits(&fg) == bits(&fg_n);
    let cand = |v: &Placed| v.iter().map(|(r, _)| r.candidate_count).sum::<usize>();
    writeln!(rep, "## Func and num\n| check | value |\n|---|---|").unwrap();
    writeln!(rep, "| neutral bit-identical to X2 place_cell_with (rock, grass) | {id_r}, {id_g} |").unwrap();
    writeln!(rep, "| full model bit-exact 1 vs {threads} threads incl. marks (rock, grass) | {th_r}, {th_g} |").unwrap();
    writeln!(rep, "| candidates neutral / full: rock | {} / {} (M_tier {:.2}) |", cand(&nr), cand(&fr), full.m_tier(&rock_list, false))
        .unwrap();
    writeln!(rep, "| candidates neutral / full: grass | {} / {} (M_tier {:.2}) |", cand(&ng), cand(&fg), full.m_tier(&gc_list, true))
        .unwrap();
    writeln!(rep, "| grass full: ring reads per cell (count, not a perf measurement) | {reads_per_cell:.0} |").unwrap();
    writeln!(rep, "| build ms per cell, GEN-221 cache warm, 1 thread: rock neutral / full | {nr_ms:.1} / {fr_ms:.1} |").unwrap();
    writeln!(rep, "| build ms per cell, GEN-221 cache warm, 1 thread: grass neutral / full | {ng_ms:.1} / {fg_ms:.1} |\n").unwrap();

    // 4. Statistics inside the patch.
    let n_rocks_all = to_patch(&nr, &frame, false);
    let n_grass_all = to_patch(&ng, &frame, false);
    let f_rocks_all = to_patch(&fr, &frame, true);
    let f_grass_all = to_patch(&fg, &frame, true);
    let n_grass_b = suppress_by_footprint(&n_grass_all, &n_rocks_all);
    let sel = |v: &[PatchInstance], kind: u16| -> Vec<(f64, f64)> {
        v.iter().filter(|p| p.inst.kind_id == kind && inside(p.x, p.y)).map(|p| (p.x, p.y)).collect()
    };
    writeln!(rep, "## Per kind inside the {0:.0} x {0:.0} m patch\n| kind | neutral | full | full / neutral | VMR neutral -> full (quadrat) | g(r) neutral | g(r) full |\n|---|---|---|---|---|---|---|", 2.0 * half).unwrap();
    for (kind, name, q, edges) in [
        (BOULDER, "boulder", 12.0, vec![3.0, 6.0, 9.0, 12.0, 18.0, 24.0]),
        (SCREE, "scree", 12.0, vec![3.0, 6.0, 9.0, 12.0, 18.0, 24.0]),
        (GRASS, "grass", 4.0, vec![0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0]),
    ] {
        let (pn, pf) = if kind == GRASS {
            (sel(&n_grass_all, kind), sel(&f_grass_all, kind))
        } else {
            (sel(&n_rocks_all, kind), sel(&f_rocks_all, kind))
        };
        let (gn, gf) = (pair_correlation(&pn, half, &edges), pair_correlation(&pf, half, &edges));
        let fmt = |g: &[f64]| g.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(" ");
        writeln!(
            rep,
            "| {name} | {} | {} | {:.3} | {:.2} -> {:.2} ({q} m) | {} | {} |",
            pn.len(),
            pf.len(),
            pf.len() as f64 / pn.len().max(1) as f64,
            quadrat_vmr(&pn, half, q),
            quadrat_vmr(&pf, half, q),
            fmt(&gn),
            fmt(&gf)
        )
        .unwrap();
        if kind == GRASS {
            let pb = sel(&n_grass_b, kind);
            let preg = sel(&to_patch(&fg_reg, &frame, true), kind);
            writeln!(
                rep,
                "| grass, full, second run (regional normaliser, {threads} threads) | {} | {} | {:.3} | {:.2} ({q} m) | | |",
                pn.len(),
                preg.len(),
                preg.len() as f64 / pn.len().max(1) as f64,
                quadrat_vmr(&preg, half, q)
            )
            .unwrap();
            writeln!(
                rep,
                "| grass, neutral with X2 suppression B | {} | {} | {:.3} | {:.2} ({q} m) | | |",
                pb.len(),
                pf.len(),
                pf.len() as f64 / pb.len().max(1) as f64,
                quadrat_vmr(&pb, half, q)
            )
            .unwrap();
        }
    }
    writeln!(rep, "\ng(r) bin edges: rocks 3 6 9 12 18 24 m; grass 0.5 1 2 3 4 6 8 m.").unwrap();
    let in_fp = f_grass_all.iter().filter(|g| inside(g.x, g.y) && tier.read(g.inst.dir, 0.0, 0).inside).count();
    let near_rock = |g: &[PatchInstance], rocks: &[PatchInstance], w: f64| -> f64 {
        let b = planet_editor::cover_patch::Buckets::new(rocks, 4.0);
        let gi: Vec<&PatchInstance> = g.iter().filter(|p| inside(p.x, p.y)).collect();
        let c = gi
            .iter()
            .filter(|p| {
                b.near(p.x, p.y, 4.0 + w).any(|i| {
                    let r = &rocks[i];
                    let d = libm::hypot(p.x - r.x, p.y - r.y);
                    d >= r.r && d < r.r + w
                })
            })
            .count();
        c as f64 / gi.len().max(1) as f64
    };
    writeln!(
        rep,
        "grass inside a full-model rock footprint: {in_fp}; grass share within 2.5 m of a rock edge: neutral-B {:.3}, full {:.3}",
        near_rock(&n_grass_b, &n_rocks_all, 2.5),
        near_rock(&f_grass_all, &f_rocks_all, 2.5)
    )
    .unwrap();
    let sc: Vec<f64> = fr.iter().flat_map(|(_, m)| m.iter().map(|k| k.scale)).collect();
    let mean = sc.iter().sum::<f64>() / sc.len().max(1) as f64;
    let msq = sc.iter().map(|x| x * x).sum::<f64>() / sc.len().max(1) as f64;
    writeln!(
        rep,
        "rock scale mark: mean {mean:.3}, mean square {msq:.3} (normaliser assumes {:.3})",
        full.scale_sq_of(&full.kinds[0], None)
    )
    .unwrap();
    let on_rock = |g: &[PatchInstance]| {
        let gi: Vec<_> = g.iter().filter(|p| inside(p.x, p.y)).collect();
        gi.iter().filter(|p| ROCKISH_MATERIALS.contains(&w.read(p.inst.dir).dominant)).count() as f64 * 1000.0 / gi.len().max(1) as f64
    };
    writeln!(rep, "grass on CPU rock/scree per mille: neutral-B {:.0}, full {:.0}", on_rock(&n_grass_b), on_rock(&f_grass_all)).unwrap();

    // 5. CSVs: instances (option N = neutral with X2 B, F = full), heights + slope, cell corners.
    let mut csv = String::from("option,class,kind,x,y,r,height_m,dir_x,dir_y,dir_z,scale\n");
    let n_rocks: Vec<&PatchInstance> = n_rocks_all.iter().filter(|p| inside(p.x, p.y)).collect();
    let f_rocks: Vec<&PatchInstance> = f_rocks_all.iter().filter(|p| inside(p.x, p.y)).collect();
    let f_marks: HashMap<[u64; 3], f64> = fg
        .iter()
        .chain(fr.iter())
        .flat_map(|(r, m)| {
            r.instances.iter().zip(m.iter()).map(|(i, k)| ([i.dir.x.to_bits(), i.dir.y.to_bits(), i.dir.z.to_bits()], k.scale))
        })
        .collect();
    for (opt, r, g) in [
        ("N", n_rocks, n_grass_b.iter().filter(|p| inside(p.x, p.y)).collect::<Vec<_>>()),
        ("F", f_rocks, f_grass_all.iter().filter(|p| inside(p.x, p.y)).collect::<Vec<_>>()),
    ] {
        for p in r.iter().chain(g.iter()) {
            let s = if opt == "F" {
                f_marks.get(&[p.inst.dir.x.to_bits(), p.inst.dir.y.to_bits(), p.inst.dir.z.to_bits()]).copied().unwrap_or(1.0)
            } else {
                1.0
            };
            writeln!(
                csv,
                "{opt},{},{},{:.3},{:.3},{:.3},{:.3},{:.17},{:.17},{:.17},{s:.4}",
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
    let pad = 60.0;
    let mut hm = String::from("x,y,h,slope_deg\n");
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
    let mut cb = String::from("class,x0,y0,x1,y1,x2,y2,x3,y3\n");
    for (name, cells) in [("rock", &rock_cells), ("grass", &grass_cells)] {
        for c in cells.iter() {
            let (s0, s1, t0, t1) = c.bounds();
            let mut line = name.to_string();
            for (s, t) in [(s0, t0), (s1, t0), (s1, t1), (s0, t1)] {
                let (x, y) = frame.xy(face_to_direction(&TangentWarp, c.face(), s, t));
                write!(line, ",{x:.3},{y:.3}").unwrap();
            }
            writeln!(cb, "{line}").unwrap();
        }
    }
    std::fs::write(out.join(format!("{place}-instances.csv")), csv).map_err(|e| e.to_string())?;
    std::fs::write(out.join(format!("{place}-heights.csv")), hm).map_err(|e| e.to_string())?;
    std::fs::write(out.join(format!("{place}-cells.csv")), cb).map_err(|e| e.to_string())?;
    std::fs::write(out.join(format!("{place}-census.md")), &rep).map_err(|e| e.to_string())?;
    println!("{rep}");
    Ok(())
}
