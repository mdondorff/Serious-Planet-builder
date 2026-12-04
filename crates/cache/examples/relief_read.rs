//! S-Erosion-7 E4: the relief of baked region commits as the stored surface `B + L` gives it: the height range (max - min) of blocks of 98 x 98 cells (about 10 km at 102 m) and of 20 x 20 cells (about 2 km), over the
//! land blocks of each region's tile box (a block counts when every cell of it is land, `B + L` above the sea level 0), the p10, p50 and p90 over the blocks. A commit against another commit of the same region reads the
//! change of the relief the way the sprint's bars do (D1: 10 km within 5 % of main).
//! Usage: `relief_read --seed N --regions FILE [--name NAME] [--threads T]` (the options of `bake-region`).
use std::sync::Arc;

use planet_cache::global_store::GlobalWorld;
use planet_cache::l_writer::Commit;
use planet_cache::lake_read::CommitLakes;
use planet_cache::pack::TileStore;
use planet_cache::regions_file::{base_lattice, commit_dir, region_inputs_id, BakeArgs, RegionLayout, RegionsFile};
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::tile::TileId;
use planet_generators::global::read_elevation_c1;

fn fail(e: &str) -> ! {
    eprintln!("relief_read: {e}");
    std::process::exit(2)
}

fn pct(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    v[((q / 100.0) * (v.len() - 1) as f64).round() as usize]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = BakeArgs::parse(&args).unwrap_or_else(|e| fail(&e));
    let (def, seed, radius_m) = a.definition().unwrap_or_else(|e| fail(&e));
    let file = RegionsFile::read(&a.regions).unwrap_or_else(|e| fail(&e));
    let layout = RegionLayout::PRODUCTION;
    let threads = a.threads.max(1);
    let world = Arc::new(GlobalWorld::from_definition(&def).unwrap_or_else(|e| fail(&format!("the world: {e}"))));
    for entry in file.regions.iter().filter(|e| a.name.as_ref().is_none_or(|n| *n == e.name)) {
        let dir = commit_dir(&a.regions, &entry.name);
        let commit = match Commit::read(&dir) {
            Ok(Some(c)) => c,
            _ => fail(&format!("region {}: no commit in {}", entry.name, dir.display())),
        };
        let spec = entry.region_spec(&layout, seed, radius_m, threads, region_inputs_id(&def, seed), a.rivers);
        let lattice = base_lattice(&def, &spec, threads);
        let base = |d: Vec3| -> f64 { read_elevation_c1(&lattice, &TangentWarp, d).map(f64::from).unwrap_or_else(|e| panic!("base: {e}")) };
        let store = Arc::new(TileStore::open(&dir, world.params()).unwrap_or_else(|e| fail(&format!("store: {e}"))));
        let lakes = CommitLakes::new(store, Arc::clone(&world), commit.clone(), 16).unwrap_or_else(|e| fail(&format!("lakes: {e}")));
        let (g, t) = (lakes.l_spec().grid, lakes.l_spec().grid.tile);
        let face = spec.face;
        let tiles: Vec<TileId> =
            commit.tiles.keys().filter(|&&(f, _, _)| f == face.0).map(|&(f, ti, tj)| TileId { face: Face(f), ti, tj }).collect();
        let (ti0, tj0) = (tiles.iter().map(|i| i.ti).min().unwrap(), tiles.iter().map(|i| i.tj).min().unwrap());
        let (ti1, tj1) = (tiles.iter().map(|i| i.ti).max().unwrap(), tiles.iter().map(|i| i.tj).max().unwrap());
        let (w, h) = ((ti1 - ti0 + 1) as usize * t, (tj1 - tj0 + 1) as usize * t);
        let mut z = vec![f64::NAN; w * h];
        for id in &tiles {
            let Some(tile) = lakes.l_tile(*id).unwrap_or_else(|e| fail(&e)) else { continue };
            let (i0, j0) = (i64::from(id.ti) * t as i64, i64::from(id.tj) * t as i64);
            let (bx, by) = ((id.ti - ti0) as usize * t, (id.tj - tj0) as usize * t);
            for k in 0..t * t {
                z[(by + k / t) * w + bx + k % t] =
                    base(g.direction(face, i0 + (k % t) as i64, j0 + (k / t) as i64)) + f64::from(tile.core[k]);
            }
        }
        let mut line = format!("region {}: box {w} x {h} cells", entry.name);
        for (name, side) in [("10 km", 98usize), ("2 km", 20usize)] {
            let mut rel = Vec::new();
            for by in (0..h.saturating_sub(side - 1)).step_by(side) {
                for bx in (0..w.saturating_sub(side - 1)).step_by(side) {
                    let (mut lo, mut hi, mut ok) = (f64::INFINITY, f64::NEG_INFINITY, true);
                    for y in by..by + side {
                        for x in bx..bx + side {
                            let v = z[y * w + x];
                            if !v.is_finite() || v <= 0.0 {
                                ok = false;
                            } else {
                                lo = lo.min(v);
                                hi = hi.max(v);
                            }
                        }
                    }
                    if ok {
                        rel.push(hi - lo);
                    }
                }
            }
            line += &format!(
                "; {name} relief over {} land blocks: p10 {:.1} / p50 {:.1} / p90 {:.1} m",
                rel.len(),
                pct(&mut rel.clone(), 10.0),
                pct(&mut rel.clone(), 50.0),
                pct(&mut rel, 90.0)
            );
        }
        println!("{line}");
    }
}
