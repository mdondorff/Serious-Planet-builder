//! SPIKE-156 follow-up for S-GroundTex-2 E4 (spike code, never merged): the step of the deposit, fill and erosion-depth reads at the level handovers, on the CPU.
//! A tile of level l holds a plane at 9 x 9 points a tile edge / 8 apart and the fragment stage reads it bilinearly (today the plane sampled at the lattice point: `point9`); E4 proposes a box-averaged block at levels <= 10
//! (`box9`: each texel the mean of the exact plane over the texel's footprint) and an exact per-cell read (the atlas) at levels 11 to 13. Along the edges of the tiles of one level (where a level boundary of the plan runs)
//! this takes |block read - exact read| and, for the 10/11 handover, |box9 read - the exact plane box-averaged over 2^k cells| (what an atlas mip level would give the child at the end of its morph band).
//! `cargo run --release -p planet --example ground_handover -- alpine COMMIT_DIR | bench [--half 256] [--points 6000] [--threads 8] [--levels 9..15]`.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use planet::materialbench::{feature, MaterialBench};
use planet_cache::commit_channels::{read_over, Plane};
use planet_cache::global_store::GlobalWorld;
use planet_cache::l_layer::CommitLayer;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_world_def::WorldDefinition;

const MAP: TangentWarp = TangentWarp;

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// The exact plane read at a direction (the plane's own bilinear read; for the bench the analytic channel).
type Exact<'a> = dyn Fn(Vec3, Plane) -> Option<f64> + Sync + 'a;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let which = a[0].clone();
    let mut commit_dir: Option<PathBuf> = None;
    let (mut threads, mut half, mut points, mut lo, mut hi) = (8usize, 256f64, 6000usize, 9u8, 15u8);
    let mut it = a[1..].iter();
    while let Some(k) = it.next() {
        match k.as_str() {
            "--threads" => threads = it.next().unwrap().parse().unwrap(),
            "--half" => half = it.next().unwrap().parse().unwrap(),
            "--points" => points = it.next().unwrap().parse().unwrap(),
            "--levels" => {
                let (l, h) = it.next().unwrap().split_once("..").unwrap();
                (lo, hi) = (l.parse().unwrap(), h.parse().unwrap());
            }
            o if commit_dir.is_none() && !o.starts_with("--") => commit_dir = Some(PathBuf::from(o)),
            o => panic!("unknown {o}"),
        }
    }
    match which.as_str() {
        "alpine" => {
            let dir = commit_dir.expect("the commit dir");
            let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, 14);
            let stored = Arc::new(GlobalWorld::from_definition(&def).expect("the world"));
            let commit = Commit::read(&dir).unwrap().unwrap();
            let spec = commit.spec;
            let tile = spec.tile as usize;
            let tiles: Vec<(u8, u32, u32)> = commit.tiles.keys().copied().collect();
            let face = Face(tiles[0].0);
            let (ti0, ti1) = (tiles.iter().map(|t| t.1).min().unwrap() as usize, tiles.iter().map(|t| t.1).max().unwrap() as usize);
            let (tj0, tj1) = (tiles.iter().map(|t| t.2).min().unwrap() as usize, tiles.iter().map(|t| t.2).max().unwrap() as usize);
            let n = spec.cells as f64;
            let (cx, cy) = (((ti0 + ti1 + 1) * tile / 2) as f64, ((tj0 + tj1 + 1) * tile / 2) as f64);
            let layer = Arc::new(CommitLayer::open(&dir, stored, 4).expect("the layer"));
            let ch = layer.channels(1 << 28).expect("the channels reader");
            let exact = move |d: Vec3, p: Plane| read_over(&[&ch], d, p).unwrap_or(None);
            run(&which, face, n, cx, cy, &exact, threads, half, points, lo, hi);
        }
        "bench" => {
            let b = MaterialBench::new(7, planet_core::EARTH_RADIUS_M);
            let f = feature("lod-step-rough").unwrap();
            let anchor = Vec3::from_lat_lon(f.lat_deg.to_radians(), f.lon_deg.to_radians());
            let (face, s, t) = direction_to_face(&MAP, anchor);
            let n = 98_304.0;
            let (cx, cy) = ((s + 1.0) / 2.0 * n, (t + 1.0) / 2.0 * n);
            let exact = move |d: Vec3, p: Plane| {
                let c = b.channels_at(d);
                match p {
                    Plane::Deposit => c.soil_m.map(f64::from),
                    Plane::Fill => c.fill_m.map(f64::from),
                    Plane::Erosion => c.erosion_m.map(f64::from),
                    _ => None,
                }
            };
            run(&which, face, n, cx, cy, &exact, threads, half, points, lo, hi);
        }
        o => panic!("unknown field {o}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn run(name: &str, face: Face, n: f64, cx: f64, cy: f64, exact: &Exact, threads: usize, half: f64, points: usize, lo: u8, hi: u8) {
    let dir = |x: f64, y: f64| -> Vec3 { face_to_direction(&MAP, face, 2.0 * x / n - 1.0, 2.0 * y / n - 1.0) };
    let scatter = |k: usize| -> (f64, f64, f64) {
        let (u, v, w) = (((k as f64) * 0.618_033_988_749_895).fract(), ((k as f64) * 0.754_877_666_246_693).fract(), ((k as f64) * 0.569_840_290_998_053).fract());
        (cx + (u * 2.0 - 1.0) * half, cy + (v * 2.0 - 1.0) * half, w)
    };
    println!("field,plane,level,texel_cells,where,form,n,p50_m,p95_m,max_m,p95_share_of_spread,over_0p15_pct,spread_m");
    for (plane, pname) in [(Plane::Deposit, "deposit"), (Plane::Fill, "fill"), (Plane::Erosion, "erosion")] {
        // the plane's p5 to p95 spread over the window
        let truth: Vec<Option<f64>> = planet_core::par::map(&threads, points, &|k| {
            let (x, y, _) = scatter(k);
            exact(dir(x, y), plane)
        });
        let spread = {
            let mut t: Vec<f64> = truth.iter().flatten().copied().collect();
            if t.is_empty() {
                eprintln!("{pname}: no values in the window");
                continue;
            }
            pct(&mut t, 0.95) - pct(&mut t, 0.05)
        };
        for lv in lo..=hi {
            let size = n / (1u64 << lv) as f64; // tile edge in cells
            let texel = size / 8.0;
            let ns = (texel.ceil() as usize).clamp(2, 16);
            // a point on a tile edge of this level: the tile, the edge and the place along it (in cells)
            let edge_pt = |k: usize| -> (TileId, f64, f64) {
                let (x, y, w) = scatter(k);
                let (tx, ty) = ((x / size).floor(), (y / size).floor());
                let id = TileId::new(face, lv, tx as u32, ty as u32).unwrap();
                let (x0, y0) = (tx * size, ty * size);
                match k % 4 {
                    0 => (id, x0, y0 + w * size),
                    1 => (id, x0 + size, y0 + w * size),
                    2 => (id, x0 + w * size, y0),
                    _ => (id, x0 + w * size, y0 + size),
                }
            };
            // the blocks of the tiles hit: point9 and box9 (the texel's footprint box-averaged over ns x ns samples)
            let mut index: HashMap<TileId, usize> = HashMap::new();
            let mut ids: Vec<TileId> = Vec::new();
            let places: Vec<(TileId, f64, f64)> = (0..points).map(edge_pt).collect();
            let inner: Vec<(TileId, f64, f64)> = (0..points)
                .map(|k| {
                    let (x, y, _) = scatter(k + points);
                    let id = TileId::new(face, lv, (x / size).floor() as u32, (y / size).floor() as u32).unwrap();
                    (id, x, y)
                })
                .collect();
            for (id, _, _) in places.iter().chain(inner.iter()) {
                index.entry(*id).or_insert_with(|| {
                    ids.push(*id);
                    ids.len() - 1
                });
            }
            let blocks: Vec<Option<(Vec<f64>, Vec<f64>)>> = planet_core::par::map(&threads, ids.len(), &|k| {
                let id = ids[k];
                let (x0, y0) = (f64::from(id.x()) * size, f64::from(id.y()) * size);
                let (mut p9, mut b9) = (Vec::with_capacity(81), Vec::with_capacity(81));
                for b in 0..=8usize {
                    for a in 0..=8usize {
                        let (lx, ly) = (x0 + a as f64 * texel, y0 + b as f64 * texel);
                        p9.push(exact(dir(lx, ly), plane)?);
                        let (mut sum, mut cnt) = (0.0, 0usize);
                        for j in 0..ns {
                            for i in 0..ns {
                                let (sx, sy) = (lx + ((i as f64 + 0.5) / ns as f64 - 0.5) * texel, ly + ((j as f64 + 0.5) / ns as f64 - 0.5) * texel);
                                if let Some(v) = exact(dir(sx, sy), plane) {
                                    sum += v;
                                    cnt += 1;
                                }
                            }
                        }
                        b9.push(if cnt > 0 { sum / cnt as f64 } else { return None });
                    }
                }
                Some((p9, b9))
            });
            let read = |blk: &[f64], id: TileId, x: f64, y: f64| -> f64 {
                let (u, v) = ((x / size - f64::from(id.x())).clamp(0.0, 1.0), (y / size - f64::from(id.y())).clamp(0.0, 1.0));
                let (gx, gy) = (u * 8.0, v * 8.0);
                let (i, j) = ((gx as usize).min(7), (gy as usize).min(7));
                let (wx, wy) = (gx - i as f64, gy - j as f64);
                let at = |p: usize, q: usize| blk[q * 9 + p];
                (at(i, j) * (1.0 - wx) + at(i + 1, j) * wx) * (1.0 - wy) + (at(i, j + 1) * (1.0 - wx) + at(i + 1, j + 1) * wx) * wy
            };
            // the box mean of the exact plane over `side` cells centred at (x, y) (an ideal atlas mip read)
            let boxmean = |x: f64, y: f64, side: f64| -> Option<f64> {
                let m = (side.ceil() as usize).clamp(2, 16);
                let (mut sum, mut cnt) = (0.0, 0usize);
                for j in 0..m {
                    for i in 0..m {
                        if let Some(v) = exact(dir(x + ((i as f64 + 0.5) / m as f64 - 0.5) * side, y + ((j as f64 + 0.5) / m as f64 - 0.5) * side), plane) {
                            sum += v;
                            cnt += 1;
                        }
                    }
                }
                (cnt > 0).then(|| sum / cnt as f64)
            };
            let report = |label: &str, form: &str, mut e: Vec<f64>| {
                if e.is_empty() {
                    return;
                }
                let over = 100.0 * e.iter().filter(|&&v| v > 0.15 * spread).count() as f64 / e.len() as f64;
                let (p50, p95, mx) = (pct(&mut e, 0.5), pct(&mut e, 0.95), pct(&mut e, 1.0));
                println!("{name},{pname},{lv},{texel:.2},{label},{form},{},{p50:.4},{p95:.4},{mx:.4},{:.3},{over:.2},{spread:.4}", e.len(), p95 / spread);
            };
            // the step along the edges (the plan's boundary): |block - exact| for both forms
            let at_edge = |form: usize| -> Vec<f64> {
                let r: Vec<Option<f64>> = planet_core::par::map(&threads, points, &|k| {
                    let (id, x, y) = places[k];
                    let b = blocks[index[&id]].as_ref()?;
                    let t = exact(dir(x, y), plane)?;
                    Some((read(if form == 0 { &b.0 } else { &b.1 }, id, x, y) - t).abs())
                });
                r.into_iter().flatten().collect()
            };
            report("edge", "point9-vs-exact", at_edge(0));
            report("edge", "box9-vs-exact", at_edge(1));
            // inside the tile: the decimation error of each form (context)
            for (form, tag) in [(0usize, "point9-vs-exact"), (1, "box9-vs-exact")] {
                let r: Vec<Option<f64>> = planet_core::par::map(&threads, points, &|k| {
                    let (id, x, y) = inner[k];
                    let b = blocks[index[&id]].as_ref()?;
                    let t = exact(dir(x, y), plane)?;
                    Some((read(if form == 0 { &b.0 } else { &b.1 }, id, x, y) - t).abs())
                });
                report("inner", tag, r.into_iter().flatten().collect());
            }
            // what an atlas mip gives the child at the end of its morph band: |box9 read - box mean over 2^k cells| along the edges
            for k in [2u32, 3, 4] {
                let side = f64::from(1u32 << k);
                let r: Vec<Option<f64>> = planet_core::par::map(&threads, points.min(2000), &|q| {
                    let (id, x, y) = places[q];
                    let b = blocks[index[&id]].as_ref()?;
                    let m = boxmean(x, y, side)?;
                    Some((read(&b.1, id, x, y) - m).abs())
                });
                report("edge", &format!("box9-vs-mip{side:.0}cells"), r.into_iter().flatten().collect());
            }
        }
    }
}
