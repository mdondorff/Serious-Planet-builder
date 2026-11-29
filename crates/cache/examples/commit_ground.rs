//! SPIKE (S-Erosion-1 E2, ADR 0132 claim 1): the stored ground B + L of a region commit on its box, as f32 metres, so a rivers-on and a rivers-off bake of one region can be compared.
//! Usage: `commit_ground REGIONS_FILE NAME OUT.f32 [--threads T]`. The commit is `<regions-parent>/regions/<NAME>/` (as `bake-region` wrote it); the box is the entry's tiles. Prints the window's origin and size.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use planet_cache::global_store::GlobalWorld;
use planet_cache::l_writer::Commit;
use planet_cache::pack::TileStore;
use planet_cache::regions_file::{base_lattice, commit_dir, region_inputs_id, RegionLayout, RegionsFile};
use planet_cache::river_gate::{lay_store_ground, LWindow};
use planet_core::{Face, TangentWarp};
use planet_generators::global::read_elevation_c1;
use planet_world_def::WorldDefinition;

const R: f64 = 6_371_000.0;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let regions = PathBuf::from(args.first().ok_or("REGIONS_FILE")?);
    let name = args.get(1).ok_or("NAME")?;
    let out = args.get(2).ok_or("OUT.f32")?;
    let threads: usize = args.iter().position(|a| a == "--threads").map_or(4, |i| args[i + 1].parse().expect("--threads T"));
    let seed = 14u64;
    let def = WorldDefinition::single_planet(R, seed);
    let file = RegionsFile::read(&regions)?;
    let entry = file.regions.iter().find(|e| &e.name == name).ok_or(format!("no region {name}"))?;
    let layout = RegionLayout::PRODUCTION;
    let spec = entry.region_spec(&layout, seed, R, threads, region_inputs_id(&def, seed), false);
    let dir = commit_dir(&regions, name);
    let commit = Commit::read(&dir)?.ok_or_else(|| format!("{}: no commit record", dir.display()))?;
    let world = Arc::new(GlobalWorld::from_definition(&def).map_err(|e| format!("{e:?}"))?);
    let tiles = TileStore::open(&dir, world.params()).map_err(|e| format!("{}: {e}", dir.display()))?;
    let lattice = base_lattice(&def, &spec, threads);
    let n = spec.local() as f64;
    let face = Face(entry.face);
    let base = move |x: i64, y: i64| {
        let d = planet_core::cube::face_to_direction(&TangentWarp, face, 2.0 * (x as f64 + 0.5) / n - 1.0, 2.0 * (y as f64 + 0.5) / n - 1.0);
        f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("a node of the base lattice"))
    };
    let t = layout.tile as i64;
    let (x0, y0) = (i64::from(entry.i0) * t, i64::from(entry.j0) * t);
    let (w, h) = (((entry.i1 - entry.i0 + 1) as i64 * t) as usize, ((entry.j1 - entry.j0 + 1) as i64 * t) as usize);
    let mut surface = vec![0f64; w * h];
    let mut inside = vec![false; w * h];
    let (read, outside) = lay_store_ground(&tiles, &world, &commit, false, LWindow { face, x0, y0, w, h }, &base, threads, &mut surface, &mut inside)?;
    let bytes: Vec<u8> = surface.iter().flat_map(|v| (*v as f32).to_le_bytes()).collect();
    std::fs::write(Path::new(out), bytes).map_err(|e| format!("{out}: {e}"))?;
    println!("commit_ground {name}: face {} origin ({x0}, {y0}) {w} x {h} L cells, {read} tiles read, {outside} outside, written {out}", face.0);
    Ok(())
}
