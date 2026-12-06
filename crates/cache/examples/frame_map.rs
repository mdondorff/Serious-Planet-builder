//! S-Erosion-7 E4 attribution (spike, read only): the cells of a window of a baked region commit, for the maps of an owner's frame. Writes to `--out DIR` (little-endian, row-major, `w x h`):
//! `L.f32` (the stored change), `base.f32` (B at the cell centre), `wet.u8` (1 where the wet mask holds a lake), `bowl.u8` (1 where the bowl mask holds a lake, wet or not), `level.f32` (the level of the cell's
//! bowl lake in metres, NaN outside every bowl) and `window.txt` (face, origin in face cells, size, dx). The same file builds on the trees before and after GEN-206: it reads only what both hold.
//! Usage: `frame_map --seed N --regions FILE --name NAME --lat DEG --lon DEG --half-km K --out DIR [--threads T]`.
use std::collections::HashMap;
use std::sync::Arc;

use planet_cache::global_store::GlobalWorld;
use planet_cache::l_writer::Commit;
use planet_cache::lake_read::CommitLakes;
use planet_cache::pack::TileStore;
use planet_cache::regions_file::{base_lattice, commit_dir, region_inputs_id, BakeArgs, RegionLayout, RegionsFile};
use planet_core::cube::direction_to_face;
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::tile::TileId;
use planet_generators::bake::water_mask::NO_LAKE;
use planet_generators::global::read_elevation_c1;

fn fail(e: &str) -> ! {
    eprintln!("frame_map: {e}");
    std::process::exit(2)
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |k: &str| -> Option<String> {
        let at = args.iter().position(|a| a == k)?;
        let v = args.get(at + 1).cloned().unwrap_or_else(|| fail(&format!("{k} needs a value")));
        args.drain(at..=at + 1);
        Some(v)
    };
    let num = |s: Option<String>, k: &str| -> f64 { s.unwrap_or_else(|| fail(&format!("{k} is missing"))).parse().unwrap_or_else(|_| fail(&format!("{k}: a number"))) };
    // `--cell I,J` names the centre by face cell (the region's centre) instead of `--lat` and `--lon`.
    let cell = take("--cell").map(|s| {
        let v: Vec<i64> = s.split(',').map(|x| x.trim().parse().unwrap_or_else(|_| fail("--cell: I,J"))).collect();
        if v.len() != 2 { fail("--cell: I,J") }
        (v[0], v[1])
    });
    let (lat, lon) = if cell.is_some() { (0.0, 0.0) } else { (num(take("--lat"), "--lat"), num(take("--lon"), "--lon")) };
    let half_km = num(take("--half-km"), "--half-km");
    let out = take("--out").unwrap_or_else(|| fail("--out is missing"));
    let a = BakeArgs::parse(&args).unwrap_or_else(|e| fail(&e));
    let (def, seed, radius_m) = a.definition().unwrap_or_else(|e| fail(&e));
    let file = RegionsFile::read(&a.regions).unwrap_or_else(|e| fail(&e));
    let layout = RegionLayout::PRODUCTION;
    let threads = a.threads.max(1);
    let world = Arc::new(GlobalWorld::from_definition(&def).unwrap_or_else(|e| fail(&format!("the world of the definition: {e}"))));
    let entry = file.regions.iter().find(|e| a.name.as_ref().is_none_or(|n| *n == e.name)).unwrap_or_else(|| fail("no such region"));
    let dir = commit_dir(&a.regions, &entry.name);
    let commit = match Commit::read(&dir) {
        Ok(Some(c)) => c,
        Ok(None) => fail(&format!("no commit in {}", dir.display())),
        Err(e) => fail(&e.to_string()),
    };
    let spec = entry.region_spec(&layout, seed, radius_m, threads, region_inputs_id(&def, seed), a.rivers);
    let lattice = base_lattice(&def, &spec, threads);
    let base = |d: Vec3| -> f64 { read_elevation_c1(&lattice, &TangentWarp, d).map(f64::from).unwrap_or_else(|e| panic!("the base lattice: {e}")) };
    let store = Arc::new(TileStore::open(&dir, world.params()).unwrap_or_else(|e| fail(&e.to_string())));
    let lakes = CommitLakes::new(store, Arc::clone(&world), commit, 16).unwrap_or_else(|e| fail(&e));
    let (g, t) = (lakes.l_spec().grid, lakes.l_spec().grid.tile);
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    let d = Vec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
    let (face, u, v) = direction_to_face(&TangentWarp, d);
    let n = g.cells as f64;
    let (face, ci, cj) = match cell {
        Some((i, j)) => (Face(entry.face), i, j),
        None => {
            assert_eq!(face.0, entry.face, "the place is on the region's face");
            (face, ((u + 1.0) / 2.0 * n) as i64, ((v + 1.0) / 2.0 * n) as i64)
        }
    };
    let half = (half_km * 1000.0 / g.dx()) as i64;
    let (ti0, ti1) = (((ci - half) / t as i64).max(0), ((ci + half) / t as i64).min(g.tiles_per_edge() as i64 - 1));
    let (tj0, tj1) = (((cj - half) / t as i64).max(0), ((cj + half) / t as i64).min(g.tiles_per_edge() as i64 - 1));
    let (w, h) = ((ti1 - ti0 + 1) as usize * t, (tj1 - tj0 + 1) as usize * t);
    let table: HashMap<u64, f64> = (0..6u8).flat_map(|f| lakes.table(Face(f)).iter().map(|l| (l.id, l.level_m))).collect();
    let (mut lz, mut bz, mut level) = (vec![f32::NAN; w * h], vec![f32::NAN; w * h], vec![f32::NAN; w * h]);
    let (mut wet, mut bowl) = (vec![0u8; w * h], vec![0u8; w * h]);
    let mut held = 0usize;
    for tj in tj0..=tj1 {
        for ti in ti0..=ti1 {
            let id = TileId { face, ti: ti as u32, tj: tj as u32 };
            let Some(tile) = lakes.l_tile(id).unwrap_or_else(|e| fail(&e)) else { continue };
            held += 1;
            let (m, b) = (lakes.mask(id).unwrap_or_else(|e| fail(&e)), lakes.bowl(id).unwrap_or_else(|e| fail(&e)));
            let (i0, j0) = (ti * t as i64, tj * t as i64);
            let (x0, y0) = ((ti - ti0) as usize * t, (tj - tj0) as usize * t);
            for k in 0..t * t {
                let at = (y0 + k / t) * w + x0 + k % t;
                lz[at] = tile.core[k];
                bz[at] = base(g.direction(face, i0 + (k % t) as i64, j0 + (k / t) as i64)) as f32;
                if let Some(m) = &m {
                    wet[at] = u8::from(m[k] != NO_LAKE);
                }
                if let Some(b) = &b {
                    if b[k] != NO_LAKE {
                        bowl[at] = 1;
                        level[at] = table.get(&b[k]).map_or(f32::NAN, |l| *l as f32);
                    }
                }
            }
        }
    }
    std::fs::create_dir_all(&out).expect("the output folder");
    let f32s = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    std::fs::write(format!("{out}/L.f32"), f32s(&lz)).expect("L.f32");
    std::fs::write(format!("{out}/base.f32"), f32s(&bz)).expect("base.f32");
    std::fs::write(format!("{out}/level.f32"), f32s(&level)).expect("level.f32");
    std::fs::write(format!("{out}/wet.u8"), &wet).expect("wet.u8");
    std::fs::write(format!("{out}/bowl.u8"), &bowl).expect("bowl.u8");
    std::fs::write(
        format!("{out}/window.txt"),
        format!("region {} face {} origin ({}, {}) size {w} x {h} dx {:.4} tile {t} tiles_held {held} centre cell ({ci}, {cj}) lat {lat} lon {lon}\n", entry.name, face.0, ti0 * t as i64, tj0 * t as i64, g.dx()),
    )
    .expect("window.txt");
    println!("frame_map: {out}: {w} x {h} cells of {:.1} m, {held} tiles held, {} wet, {} bowl cells", g.dx(), wet.iter().map(|&x| usize::from(x)).sum::<usize>(), bowl.iter().map(|&x| usize::from(x)).sum::<usize>());
}
