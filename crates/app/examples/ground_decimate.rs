//! SPIKE-156 (S-GroundTex-1 E4, spike code, never merged): the decimation error of the tile's 9 x 9 driver block against the plane's own read. A tile of level l holds the plane (deposit, fill: 82 m local cells; area, moisture:
//! 659 m regional cells) at 9 x 9 points a tile edge / 8 apart and the fragment stage reads it bilinearly (`tile_drivers`, `tile_channels`); this compares that with the plane's own bilinear read (`read_over`) at the same point,
//! over a window round the region's centre, per level. A level whose texel is under the plane's cell reads the plane's own interpolant exactly in the tile's cells (the error is 0 for a linear plane and the kinks of the plane
//! otherwise); above it the block decimates the plane.
//! `cargo run --release -p planet --example ground_decimate -- COMMIT_DIR [--seed 14] [--half 256] [--levels 8..16] [--points 20000] [--grid 8|16|32] [--threads 8]`.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use planet_cache::commit_channels::{read_over, Plane};
use planet_cache::global_store::GlobalWorld;
use planet_cache::l_layer::CommitLayer;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_world_def::WorldDefinition;

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let commit_dir = PathBuf::from(&a[0]);
    let (mut seed, mut threads, mut half, mut lo, mut hi, mut points, mut grid) = (14u64, 8usize, 256usize, 8u8, 16u8, 20000usize, 8usize);
    let mut it = a[1..].iter();
    while let Some(k) = it.next() {
        let v = it.next().expect("a value");
        match k.as_str() {
            "--seed" => seed = v.parse().unwrap(),
            "--threads" => threads = v.parse().unwrap(),
            "--half" => half = v.parse().unwrap(),
            "--points" => points = v.parse().unwrap(),
            "--grid" => grid = v.parse().unwrap(),
            "--levels" => {
                let (l, h) = v.split_once("..").unwrap();
                (lo, hi) = (l.parse().unwrap(), h.parse().unwrap());
            }
            o => panic!("unknown {o}"),
        }
    }
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let stored = Arc::new(GlobalWorld::from_definition(&def).expect("the world"));
    let commit = Commit::read(&commit_dir).unwrap().unwrap();
    let spec = commit.spec;
    let (n, tile) = (spec.cells as usize, spec.tile as usize);
    let tiles: Vec<(u8, u32, u32)> = commit.tiles.keys().copied().collect();
    let face = Face(tiles[0].0);
    let (ti0, ti1) = (tiles.iter().map(|t| t.1).min().unwrap() as usize, tiles.iter().map(|t| t.1).max().unwrap() as usize);
    let (tj0, tj1) = (tiles.iter().map(|t| t.2).min().unwrap() as usize, tiles.iter().map(|t| t.2).max().unwrap() as usize);
    let (cx, cy) = ((ti0 + ti1 + 1) * tile / 2, (tj0 + tj1 + 1) * tile / 2);
    let layer = Arc::new(CommitLayer::open(&commit_dir, stored, 4).expect("the layer"));
    let ch = layer.channels(1 << 28).expect("the channels reader");
    let dir = |s: f64, t: f64| -> Vec3 { face_to_direction(&TangentWarp, face, s, t) };
    // points: a deterministic scatter over the window (a low-discrepancy sequence), in local cells
    let pts: Vec<(f64, f64)> = (0..points)
        .map(|k| {
            let (u, v) = (((k as f64) * 0.618_033_988_749_895).fract(), ((k as f64) * 0.754_877_666_246_693).fract());
            (cx as f64 + (u * 2.0 - 1.0) * half as f64, cy as f64 + (v * 2.0 - 1.0) * half as f64)
        })
        .collect();
    let to_dir = |p: (f64, f64)| dir(2.0 * p.0 / n as f64 - 1.0, 2.0 * p.1 / n as f64 - 1.0);
    println!("{}: face {} window half {half} local cells, {points} points", commit_dir.display(), face.0);
    println!("plane,level,texel_cells,n,err_p50,err_p95,err_max,share_over_half_step_unit");
    for (plane, name) in [(Plane::Deposit, "deposit"), (Plane::Fill, "fill"), (Plane::Moisture, "moisture")] {
        let truth: Vec<Option<f64>> = planet_core::par::map(&threads, pts.len(), &|k| read_over(&[&ch], to_dir(pts[k]), plane).unwrap_or(None));
        let spread = {
            let mut t: Vec<f64> = truth.iter().flatten().copied().collect();
            if t.is_empty() {
                println!("{name},-,-,0,no values in the window");
                continue;
            }
            pct(&mut t, 0.95) - pct(&mut t, 0.05)
        };
        for lv in lo..=hi {
            let place: Vec<(TileId, f64, f64)> = pts
                .iter()
                .map(|&p| {
                    let (_, u, v) = direction_to_face(&TangentWarp, to_dir(p));
                    let nn = (1u64 << lv) as f64;
                    let (sx, sy) = ((u + 1.0) / 2.0 * nn, (v + 1.0) / 2.0 * nn);
                    let (x, y) = ((sx.floor() as u32).min((1u32 << lv) - 1), (sy.floor() as u32).min((1u32 << lv) - 1));
                    (TileId::new(face, lv, x, y).unwrap(), sx - f64::from(x), sy - f64::from(y))
                })
                .collect();
            let mut index: HashMap<TileId, usize> = HashMap::new();
            let mut ids: Vec<TileId> = Vec::new();
            for (id, _, _) in &place {
                index.entry(*id).or_insert_with(|| {
                    ids.push(*id);
                    ids.len() - 1
                });
            }
            let blocks: Vec<Option<Vec<f64>>> = planet_core::par::map(&threads, ids.len(), &|k| {
                let mut v = Vec::with_capacity((grid + 1) * (grid + 1));
                for b in 0..=(grid as u32) {
                    for a in 0..=(grid as u32) {
                        match read_over(&[&ch], ids[k].sample_direction(&TangentWarp, grid as u32, a, b), plane).unwrap_or(None) {
                            Some(x) => v.push(x),
                            None => return None,
                        }
                    }
                }
                Some(v)
            });
            let mut errs: Vec<f64> = Vec::new();
            for (k, (id, u, v)) in place.iter().enumerate() {
                let (Some(t), Some(b)) = (truth[k], blocks[index[id]].as_ref()) else { continue };
                let (x, y) = (u * grid as f64, v * grid as f64);
                let (i, j) = ((x as usize).min(grid - 1), (y as usize).min(grid - 1));
                let (wx, wy) = (x - i as f64, y - j as f64);
                let at = |a: usize, c: usize| b[c * (grid + 1) + a];
                let val = (at(i, j) * (1.0 - wx) + at(i + 1, j) * wx) * (1.0 - wy) + (at(i, j + 1) * (1.0 - wx) + at(i + 1, j + 1) * wx) * wy;
                errs.push((val - t).abs());
            }
            // the tile edge in local cells: face edge n cells over 2^lv tiles
            let texel_cells = n as f64 / (1u64 << lv) as f64 / grid as f64;
            let over = errs.iter().filter(|&&e| e > 0.5 * spread).count() as f64 / errs.len().max(1) as f64;
            println!(
                "{name},{lv},{texel_cells:.1},{},{:.3},{:.3},{:.3},{:.4}",
                errs.len(),
                pct(&mut errs.clone(), 0.5),
                pct(&mut errs.clone(), 0.95),
                pct(&mut errs, 1.0),
                over
            );
        }
        println!("# {name}: the plane's p5 to p95 spread in the window is {spread:.3} (share_over_half_step_unit = share of points off by more than half of it)");
    }
}
