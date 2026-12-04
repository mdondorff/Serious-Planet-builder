//! SPIKE DIAGNOSTIC (S-Erosion-7 E4 day 1, not for main): attributes the rim cells under their lake's level (TEST-183) of the baked bench commits to a stage.
//! For each region of `regions.toml`: the region front is re-run (K5's regional solve, H1, `lakes_from_hydro`: the same code as the bake), the commit's stored surface `B + L` and masks are read as `commit_rims` does,
//! and each judged rim cell under its level (more than the epsilon) is classed by the first stage at which the cell is already under the level:
//!  - `k5`: the regional cell that holds the cell has `zs` (K5's solved surface) under the level (K5's fill and breach left the rim of the lake under its level at its own resolution);
//!  - `resample`: the regional cells hold the level, but `B + regional change` read at the cell (the start surface of K7: `B` C1 plus the regional change interpolated to the 102 m cell) is under it (the H1 -> L resampling);
//!  - `k7`: the start surface holds the level and K7's stored surface is under it (K7's carve, after `lakes_from_hydro`).
//! Usage: `rim_attrib --seed N --regions FILE [--name NAME] [--threads T]`.
use std::collections::BTreeMap;
use std::sync::Arc;

use planet_cache::global_store::{class_inputs, GlobalWorld};
use planet_cache::l_writer::Commit;
use planet_cache::lake_read::CommitLakes;
use planet_cache::pack::TileStore;
use planet_cache::region_bake::{region_front, LOCAL_PER_REGIONAL};
use planet_cache::regions_file::{base_lattice, commit_dir, region_inputs_id, BakeArgs, RegionLayout, RegionsFile};
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::tile::TileId;
use planet_generators::bake::water_mask::NO_LAKE;
use planet_generators::global::read_elevation_c1;
use planet_generators::runoff::{discharge_weight, pet_mm, runoff_mm};

const SECONDS_PER_YEAR: f64 = 31_557_600.0;
const EPS: f64 = 0.25;

fn fail(e: &str) -> ! {
    eprintln!("rim_attrib: {e}");
    std::process::exit(2)
}

#[derive(Default)]
struct Stats {
    n: usize,
    sum_under: f64,
    max_under: f64,
    // by H1 status of the cell: water, ring, bowl, dry, outside the window
    status: [usize; 5],
    // by whether the lake overflows
    overflow: usize,
    k7_lowering_sum: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = BakeArgs::parse(&args).unwrap_or_else(|e| fail(&e));
    let (def, seed, radius_m) = a.definition().unwrap_or_else(|e| fail(&e));
    let file = RegionsFile::read(&a.regions).unwrap_or_else(|e| fail(&e));
    let layout = RegionLayout::PRODUCTION;
    let threads = a.threads.max(1);
    let world = Arc::new(GlobalWorld::from_definition(&def).unwrap_or_else(|e| fail(&format!("the world: {e}"))));
    let ratio = LOCAL_PER_REGIONAL as i64;
    for entry in file.regions.iter().filter(|e| a.name.as_ref().is_none_or(|n| *n == e.name)) {
        let dir = commit_dir(&a.regions, &entry.name);
        let commit = match Commit::read(&dir) {
            Ok(Some(c)) => c,
            _ => fail(&format!("region {}: no commit in {}", entry.name, dir.display())),
        };
        let spec = entry.region_spec(&layout, seed, radius_m, threads, region_inputs_id(&def, seed), a.rivers);
        let lattice = base_lattice(&def, &spec, threads);
        let base = |d: Vec3| -> f64 { read_elevation_c1(&lattice, &TangentWarp, d).map(f64::from).unwrap_or_else(|e| panic!("base: {e}")) };
        let inputs = class_inputs(&def, seed, threads);
        let orography = inputs.orography();
        let climate = |d: Vec3| {
            let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
            let ro = runoff_mm(pm, tc);
            (ro / 1000.0 / SECONDS_PER_YEAR, (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR, discharge_weight(ro))
        };
        let t0 = std::time::Instant::now();
        let front = region_front(&spec, &base, &climate).unwrap_or_else(|e| fail(&format!("region front: {e}")));
        eprintln!("region {}: front done ({:.0} s)", entry.name, t0.elapsed().as_secs_f64());
        let solve = &front.solve;
        let (ri0, rj0, rw, rh) = (solve.ri0 as i64, solve.rj0 as i64, solve.rw as i64, solve.rh as i64);
        let regional = |d: Vec3| front.regional_field.at(d);
        let store = Arc::new(TileStore::open(&dir, world.params()).unwrap_or_else(|e| fail(&format!("store: {e}"))));
        let lakes = CommitLakes::new(store, Arc::clone(&world), commit.clone(), 16).unwrap_or_else(|e| fail(&format!("lakes: {e}")));
        let (g, t) = (lakes.l_spec().grid, lakes.l_spec().grid.tile);
        let face = spec.face;
        let tiles: Vec<TileId> = commit.tiles.keys().filter(|&&(f, _, _)| f == face.0).map(|&(f, ti, tj)| TileId { face: Face(f), ti, tj }).collect();
        let (ti0, tj0) = (tiles.iter().map(|i| i.ti).min().unwrap(), tiles.iter().map(|i| i.tj).min().unwrap());
        let (ti1, tj1) = (tiles.iter().map(|i| i.ti).max().unwrap(), tiles.iter().map(|i| i.tj).max().unwrap());
        let (w, h) = ((ti1 - ti0 + 1) as usize * t, (tj1 - tj0 + 1) as usize * t);
        let mut z = vec![f32::NAN; w * h];
        let mut label = vec![NO_LAKE; w * h];
        let (x0, y0) = (i64::from(ti0) * t as i64, i64::from(tj0) * t as i64);
        for id in &tiles {
            let Some(tile) = lakes.l_tile(*id).unwrap_or_else(|e| fail(&e)) else { continue };
            let mask = lakes.mask(*id).unwrap_or_else(|e| fail(&e));
            let (i0, j0) = (i64::from(id.ti) * t as i64, i64::from(id.tj) * t as i64);
            let (bx, by) = ((id.ti - ti0) as usize * t, (id.tj - tj0) as usize * t);
            for k in 0..t * t {
                let at = (by + k / t) * w + bx + k % t;
                z[at] = (base(g.direction(face, i0 + (k % t) as i64, j0 + (k / t) as i64)) + f64::from(tile.core[k])) as f32;
                if let Some(m) = &mask {
                    label[at] = m[k];
                }
            }
        }
        let table: Vec<_> = (0..6u8).flat_map(|f| lakes.table(Face(f)).iter().cloned()).collect();
        let level_of = |id: u64| table.iter().find(|l| l.id == id).map(|l| (l.level_m, l.overflows, l.spill_id));
        let status = |gi: i64, gj: i64| -> usize {
            // 0 water, 1 ring, 2 bowl, 3 dry, 4 outside the window
            let (i, j) = (gi.div_euclid(ratio) - ri0, gj.div_euclid(ratio) - rj0);
            if i < 0 || j < 0 || i >= rw || j >= rh {
                return 4;
            }
            let c = (j * rw + i) as u32;
            if front.lakes.water.binary_search_by_key(&c, |e| e.0).is_ok() {
                0
            } else if front.lakes.ring.binary_search_by_key(&c, |e| e.0).is_ok() {
                1
            } else if front.lakes.bowl.binary_search_by_key(&c, |e| e.0).is_ok() {
                2
            } else {
                3
            }
        };
        // the regional cells round a local cell: centres at `L i + (L - 1) / 2`
        let reg_min = |gi: i64, gj: i64| -> f64 {
            let off = (ratio as f64 - 1.0) / 2.0;
            let (fx, fy) = ((gi as f64 - off) / ratio as f64, (gj as f64 - off) / ratio as f64);
            let (a, b) = (fx.floor() as i64, fy.floor() as i64);
            let mut m = f64::INFINITY;
            for dj in 0..=1 {
                for di in 0..=1 {
                    let (i, j) = (a + di - ri0, b + dj - rj0);
                    if i >= 0 && j >= 0 && i < rw && j < rh {
                        m = m.min(solve.zs[(j * rw + i) as usize]);
                    }
                }
            }
            m
        };
        // the regional cell that holds the local cell: its solved surface
        let reg_own = |gi: i64, gj: i64| -> f64 {
            let (i, j) = (gi.div_euclid(ratio) - ri0, gj.div_euclid(ratio) - rj0);
            if i >= 0 && j >= 0 && i < rw && j < rh { solve.zs[(j * rw + i) as usize] } else { f64::INFINITY }
        };
        let _ = &reg_min;
        let mut classes: BTreeMap<&'static str, Stats> = BTreeMap::new();
        let mut per_lake: BTreeMap<u64, BTreeMap<&'static str, usize>> = BTreeMap::new();
        let (mut judged, mut under_total) = (0usize, 0usize);
        for y in 0..h {
            for x in 0..w {
                if label[y * w + x] != NO_LAKE {
                    continue;
                }
                let mut near: Vec<u64> = Vec::new();
                for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let l = label[ny as usize * w + nx as usize];
                    if l != NO_LAKE && !near.contains(&l) {
                        near.push(l);
                    }
                }
                let zc = f64::from(z[y * w + x]);
                if !zc.is_finite() {
                    continue;
                }
                let (gi, gj) = (x0 + x as i64, y0 + y as i64);
                for id in near {
                    let Some((level, overflows, spill_id)) = level_of(id) else { continue };
                    let parent = (gi.div_euclid(ratio), gj.div_euclid(ratio));
                    if overflows && ((spill_id & 0xffff_ffff) as i64, (spill_id >> 32) as i64) == parent {
                        continue;
                    }
                    judged += 1;
                    if level - zc <= EPS {
                        continue;
                    }
                    under_total += 1;
                    let d = g.direction(face, gi, gj);
                    let s0 = base(d) + regional(d);
                    let rm = reg_own(gi, gj);
                    let class = if rm < level - EPS {
                        "k5"
                    } else if s0 < level - EPS {
                        "resample"
                    } else {
                        "k7"
                    };
                    let e = classes.entry(class).or_default();
                    e.n += 1;
                    e.sum_under += level - zc;
                    e.max_under = e.max_under.max(level - zc);
                    e.status[status(gi, gj)] += 1;
                    e.overflow += usize::from(overflows);
                    e.k7_lowering_sum += s0 - zc;
                    *per_lake.entry(id).or_default().entry(class).or_default() += 1;
                }
            }
        }
        println!("region {}: {judged} judged rim cells, {under_total} under their level (eps {EPS} m)", entry.name);
        for (class, s) in &classes {
            println!(
                "  {class}: {} cells, mean depth {:.2} m, max {:.2} m, mean K7 lowering of the start surface {:.2} m; H1 status of the cell: water {}, ring {}, bowl {}, dry {}, outside {}; lake overflows for {} cells",
                s.n,
                s.sum_under / s.n as f64,
                s.max_under,
                s.k7_lowering_sum / s.n as f64,
                s.status[0],
                s.status[1],
                s.status[2],
                s.status[3],
                s.status[4],
                s.overflow
            );
        }
        for (id, c) in &per_lake {
            println!("    lake {id}: {c:?}");
        }
    }
}
