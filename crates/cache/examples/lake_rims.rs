//! TEST-183 / S-Erosion-5 E2: the lake rim read of baked region commits: for each lake of a commit, the lowest cell of its rim against its level, on `B + L` as the runtime reads it.
//! Usage: `lake_rims --seed N --regions FILE [--name NAME] [--items DIR] [--threads T]` (the options of `bake-region`; the commits are the ones that command wrote). Prints one line per region and one
//! per violation; the exit code is 1 when any lake's rim is under its level.
use std::sync::Arc;

use planet_cache::global_store::GlobalWorld;
use planet_cache::l_writer::Commit;
use planet_cache::lake_read::CommitLakes;
use planet_cache::lake_rims::{commit_rims, RIM_EPSILON_M};
use planet_cache::pack::TileStore;
use planet_cache::region_bake::LOCAL_PER_REGIONAL;
use planet_cache::regions_file::{base_lattice, commit_dir, region_inputs_id, BakeArgs, RegionLayout, RegionsFile};
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::tile::TileId;
use planet_generators::global::read_elevation_c1;

fn fail(e: &str) -> ! {
    eprintln!("lake_rims: {e}");
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = BakeArgs::parse(&args).unwrap_or_else(|e| fail(&e));
    let (def, seed, radius_m) = a.definition().unwrap_or_else(|e| fail(&e));
    let file = RegionsFile::read(&a.regions).unwrap_or_else(|e| fail(&e));
    let layout = RegionLayout::PRODUCTION;
    let threads = a.threads.max(1);
    let world = Arc::new(GlobalWorld::from_definition(&def).unwrap_or_else(|e| fail(&format!("the world of the definition: {e}"))));
    let mut failed = 0usize;
    for entry in file.regions.iter().filter(|e| a.name.as_ref().is_none_or(|n| *n == e.name)) {
        let dir = commit_dir(&a.regions, &entry.name);
        let commit = match Commit::read(&dir) {
            Ok(Some(c)) => c,
            Ok(None) => fail(&format!("region {}: no commit in {}: run `cargo xtask bake-region` first", entry.name, dir.display())),
            Err(e) => fail(&format!("region {}: {e}", entry.name)),
        };
        let spec = entry.region_spec(&layout, seed, radius_m, threads, region_inputs_id(&def, seed), a.rivers);
        let lattice = base_lattice(&def, &spec, threads);
        let base = |d: Vec3| -> f64 {
            read_elevation_c1(&lattice, &TangentWarp, d).map(f64::from).unwrap_or_else(|e| panic!("the base lattice: {e}"))
        };
        let store = Arc::new(TileStore::open(&dir, world.params()).unwrap_or_else(|e| fail(&format!("region {}: {e}", entry.name))));
        let tiles: Vec<TileId> = commit.tiles.keys().map(|&(f, ti, tj)| TileId { face: Face(f), ti, tj }).collect();
        let lakes =
            CommitLakes::new(store, Arc::clone(&world), commit, 16).unwrap_or_else(|e| fail(&format!("region {}: {e}", entry.name)));
        // The size of the water sections (GEN-167): the whole section of each tile, and the part of the water rows alone (the form before the bowl).
        let (mut whole, mut water_only, mut with_lakes, mut largest) = (0usize, 0usize, 0usize, 0usize);
        for id in &tiles {
            let section = lakes.l_tile(*id).unwrap_or_else(|e| fail(&e)).map_or(Vec::new(), |t| t.water);
            if section.is_empty() {
                continue;
            }
            let core = lakes.l_spec().grid.tile;
            let (wet, _) = planet_generators::bake::water_mask::decode_with_bowl(&section, core).unwrap_or_else(|e| fail(&e.to_string()));
            let only = planet_generators::bake::water_mask::encode(&wet, core).unwrap_or_else(|e| fail(&e.to_string())).len();
            (whole, water_only, with_lakes, largest) =
                (whole + section.len(), water_only + only, with_lakes + 1, largest.max(section.len()));
        }
        println!(
            "region {}: water sections: {with_lakes} of {} tiles hold lakes, {whole} B in all (largest {largest} B), {water_only} B of them water rows alone (the form before the bowl)",
            entry.name,
            tiles.len()
        );
        let r = commit_rims(&lakes, &base, Face(entry.face), &tiles, LOCAL_PER_REGIONAL as i64)
            .unwrap_or_else(|e| fail(&format!("region {}: {e}", entry.name)));
        println!(
            "region {}: {} tiles, {} lakes with a rim, {} rim cells ({} at a spill, {} unread), tightest rim {} m against its level, {} lakes under (epsilon {RIM_EPSILON_M} m) with {} rim cells under ({} of them on a K7 channel), worst depth {:.2} m, {} unlisted labels",
            entry.name,
            tiles.len(),
            r.lakes,
            r.rim_cells,
            r.exempt_cells,
            r.unread_cells,
            r.margin_m.map_or("none".into(), |m| format!("{m:+.2}")),
            r.violations.len(),
            r.violations.iter().map(|v| v.under_cells).sum::<usize>(),
            r.under_on_channel(),
            r.violations.iter().map(|v| v.depth_m).fold(0.0, f64::max),
            r.unknown.len()
        );
        println!(
            "region {}: flat-dry guard: {} rim cells and {} dry bowl cells within {RIM_EPSILON_M} m of their lake's level",
            entry.name, r.flat_rim_cells, r.flat_bowl_cells
        );
        if let Err(e) = r.check() {
            failed += 1;
            for line in e.lines() {
                println!("  {line}");
            }
            // Where each failing lake spills, in local cells (the H1 cell of `spill_id` times 8), to read a violation against its outlet.
            for v in &r.violations {
                if let Some(l) = (0..6u8).flat_map(|f| lakes.table(Face(f)).iter()).find(|l| l.id == v.lake) {
                    println!(
                        "    lake {}: overflows {}, wet {}, level {:.2} m, floor {:.2} m, spill {:.2} m at local cell ({}, {}), {} H1 cells",
                        l.id,
                        l.overflows,
                        l.wet,
                        l.level_m,
                        l.floor_m,
                        l.spill_m,
                        (l.spill_id & 0xffff_ffff) * LOCAL_PER_REGIONAL as u64,
                        (l.spill_id >> 32) * LOCAL_PER_REGIONAL as u64,
                        l.cells
                    );
                }
            }
        }
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
