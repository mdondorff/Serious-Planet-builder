//! The gate of S-GroundTex-2 E4 (TEST-221, STRM-090): the step of the deposit, fill and erosion depth at the level handovers on a real commit, through the REAL forms: the block of GEN-126 at levels 10 and coarser (each texel the mean of
//! the plane over 8 x 8 points of the texel's footprint, `planet_generators::compact::footprint_directions`), the child's slot of the atlas built by `planet_cache::channel_atlas::slot_of` (8-bit codes included) read by the shader's rule
//! (four texels decoded to metres and mixed in metres) and, at level 10/11, blended by the morph factor at the end of the band (m = 1: the parent's block quadrant the child carries).
//!
//! The bound (the owner's, S-GroundTex-2 E4): the step is at most 0.15 of the plane's p5-p95 spread at p95, at the 10/11 handover after the morph blend and at the 13/14 handover. The numbers are printed as a table (`cargo run
//! --release -p planet --example atlas_handover -- COMMIT_DIR [--half 256] [--points 1500] [--threads 8]`), the 10/11 hard step (level 11's fine read against level 10's block, no mip) beside them: the case that separates the mip from
//! the block alone. The commit is the alpine region of the bench world (`worlds/s9-bench-c1/regions/alpine`): 82.4 m cells, 98,304 cells a face edge; a node at level 11, 12, 13 spans 48, 24, 12 cells.

use std::path::PathBuf;
use std::sync::Arc;

use planet_cache::channel_atlas::{node_cells, slot_of, texel_metres, AtlasSlot, MIP_INTERVALS, MIP_SIDE};
use planet_cache::commit_channels::{read_over, CommitChannels, Plane};
use planet_cache::global_store::GlobalWorld;
use planet_cache::l_layer::CommitLayer;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_generators::compact::footprint_directions;
use planet_generators::drivers::BOX_POINTS;
use planet_world_def::WorldDefinition;

const BOUND: f64 = 0.15;

fn halton(mut i: usize, base: usize) -> f64 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f /= base as f64;
        r += f * (i % base) as f64;
        i /= base;
    }
    r
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// The bilinear read of `size` by `size` texels `img` (row major) at tile coordinates `uv`, texel `(i, j)` the cell `(i - border, j - border)` of `cells` cells: the shader's rule, in metres.
fn read_image(img: &[[u8; 4]], size: usize, cells: usize, uv: (f64, f64)) -> Option<[f64; 3]> {
    let (x, y) = (uv.0.clamp(0.0, 1.0) * cells as f64 - 0.5, uv.1.clamp(0.0, 1.0) * cells as f64 - 0.5);
    let (fx, fy) = (x.floor(), y.floor());
    let (wx, wy) = (x - fx, y - fy);
    let at = |dx: i64, dy: i64| {
        let (tx, ty) = ((fx as i64 + 1 + dx) as usize, (fy as i64 + 1 + dy) as usize);
        let t = img[ty * size + tx];
        (t[3] > 127).then(|| texel_metres(t))
    };
    let (t00, t10, t01, t11) = (at(0, 0)?, at(1, 0)?, at(0, 1)?, at(1, 1)?);
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        *o = (t00[k] * (1.0 - wx) + t10[k] * wx) * (1.0 - wy) + (t01[k] * (1.0 - wx) + t11[k] * wx) * wy;
    }
    Some(out)
}

/// The bilinear read of the parent's block quadrant (`MIP_SIDE` texels a side, nodes at the integers) at tile coordinates `uv`, in metres: the shader's `atlas_quadrant`.
fn read_quadrant(img: &[[u8; 4]], uv: (f64, f64)) -> Option<[f64; 3]> {
    let (x, y) = (uv.0.clamp(0.0, 1.0) * MIP_INTERVALS as f64, uv.1.clamp(0.0, 1.0) * MIP_INTERVALS as f64);
    let (i, j) = ((x as usize).min(MIP_INTERVALS - 1), (y as usize).min(MIP_INTERVALS - 1));
    let (wx, wy) = (x - i as f64, y - j as f64);
    let at = |di: usize, dj: usize| {
        let t = img[(j + dj) * MIP_SIDE + i + di];
        (t[3] > 127).then(|| texel_metres(t))
    };
    let (t00, t10, t01, t11) = (at(0, 0)?, at(1, 0)?, at(0, 1)?, at(1, 1)?);
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        *o = (t00[k] * (1.0 - wx) + t10[k] * wx) * (1.0 - wy) + (t01[k] * (1.0 - wx) + t11[k] * wx) * wy;
    }
    Some(out)
}

fn main() {
    let mut commit_dir: Option<PathBuf> = None;
    let (mut threads, mut half, mut points) = (8usize, 256f64, 1500usize);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut it = args.iter();
    while let Some(k) = it.next() {
        match k.as_str() {
            "--threads" => threads = it.next().unwrap().parse().unwrap(),
            "--half" => half = it.next().unwrap().parse().unwrap(),
            "--points" => points = it.next().unwrap().parse().unwrap(),
            o if commit_dir.is_none() && !o.starts_with("--") => commit_dir = Some(PathBuf::from(o)),
            o => panic!("unknown {o}"),
        }
    }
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
    let ch: CommitChannels = layer.channels(1 << 28).expect("the channels reader");
    let readers = [&ch];
    let plane_cells = ch.plane_cells(Plane::Deposit);
    assert_eq!(plane_cells as f64, n, "the plane's cells are the commit's");
    let dir_at = |x: f64, y: f64| face_to_direction(&TangentWarp, face, 2.0 * x / n - 1.0, 2.0 * y / n - 1.0);
    let exact = |d: Vec3, p: Plane| read_over(&readers, d, p).unwrap_or(None);
    // The window: points round the commit's centre (the cell coordinates `(x, y)` of a point).
    let scatter = |k: usize| (cx + (halton(k + 1, 2) - 0.5) * 2.0 * half, cy + (halton(k + 1, 3) - 0.5) * 2.0 * half, halton(k + 1, 5));
    println!("commit {} ({} cells a face edge, window {} cells round ({cx:.0}, {cy:.0}), {points} edge points a level pair, 8 x 8 point block, atlas codes of 8 bits)", dir.display(), spec.cells, 2.0 * half);
    println!("plane,handover,form,n,p50_m,p95_m,max_m,p95_share_of_spread,over_0p15_pct,spread_m,verdict");
    for (plane, name, pi) in [(Plane::Deposit, "deposit", 0usize), (Plane::Fill, "fill", 1), (Plane::Erosion, "erosion_depth", 2)] {
        // What the ground shading consumes of each plane (the look's input ranges, GEN-126 and the material curves): the soil over 0 to 8 m, the fill and the erosion depth over 0 to 64 m.
        let cap = [8.0, 64.0, 64.0][pi];
        let truth: Vec<f64> = planet_core::par::map(&threads, points, &|k| {
            let (x, y, _) = scatter(k);
            exact(dir_at(x, y), plane)
        })
        .into_iter()
        .flatten()
        .collect();
        if truth.is_empty() {
            eprintln!("{name}: no values in the window");
            continue;
        }
        let spread = {
            let mut t = truth.clone();
            pct(&mut t, 0.95) - pct(&mut t, 0.05)
        };
        let spread_shaded = {
            let mut t: Vec<f64> = truth.iter().map(|v| v.min(cap)).collect();
            pct(&mut t, 0.95) - pct(&mut t, 0.05)
        };
        // A level pair `(coarse, fine)`: along the edges of the coarse level's tiles, the coarse tile's block against the fine tile's read.
        for (coarse, fine) in [(10u8, 11u8), (13, 14)] {
            let size_c = n / f64::from(1u32 << coarse);
            let size_f = n / f64::from(1u32 << fine);
            let places: Vec<(TileId, f64, f64)> = (0..points)
                .map(|k| {
                    let (x, y, w) = scatter(k);
                    let (tx, ty) = ((x / size_c).floor(), (y / size_c).floor());
                    let id = TileId::new(face, coarse, tx as u32, ty as u32).unwrap();
                    let (x0, y0) = (tx * size_c, ty * size_c);
                    let (ex, ey) = match k % 4 {
                        0 => (x0, y0 + w * size_c),
                        1 => (x0 + size_c, y0 + w * size_c),
                        2 => (x0 + w * size_c, y0),
                        _ => (x0 + w * size_c, y0 + size_c),
                    };
                    (id, ex, ey)
                })
                .collect();
            // What each side reads at the edge point. The coarse tile (levels 10 and 13 here) reads its block (level 10, the 8 x 8 point mean) or its atlas slot (level 13, the exact cells); the fine tile (level 11 reads
            // its atlas slot, level 14 its block at the lattice points).
            let rows: Vec<Option<(f64, f64, f64)>> = planet_core::par::map(&threads, points, &|k| {
                let (id, x, y) = places[k];
                // The coarse side.
                let (u, v) = ((x / size_c - f64::from(id.x())).clamp(0.0, 1.0), (y / size_c - f64::from(id.y())).clamp(0.0, 1.0));
                let coarse_read = if coarse <= 10 {
                    // level 10: the block's 9 x 9 footprint means, read bilinearly
                    let dirs = footprint_directions(&TangentWarp, id);
                    let per = BOX_POINTS * BOX_POINTS;
                    let (gx, gy) = (u * 8.0, v * 8.0);
                    let (i, j) = ((gx as usize).min(7), (gy as usize).min(7));
                    let (wx, wy) = (gx - i as f64, gy - j as f64);
                    let texel = |a: usize, b: usize| -> Option<f64> {
                        let k = b * 9 + a;
                        let vals: Vec<f64> = dirs[k * per..(k + 1) * per].iter().filter_map(|d| exact(*d, plane)).collect();
                        (!vals.is_empty()).then(|| vals.iter().sum::<f64>() / vals.len() as f64)
                    };
                    let (t00, t10, t01, t11) = (texel(i, j)?, texel(i + 1, j)?, texel(i, j + 1)?, texel(i + 1, j + 1)?);
                    (t00 * (1.0 - wx) + t10 * wx) * (1.0 - wy) + (t01 * (1.0 - wx) + t11 * wx) * wy
                } else {
                    // level 13: the atlas slot's exact cells
                    let nn = node_cells(plane_cells, coarse)?;
                    let slot = slot_of(&readers, id, nn, false).ok()??;
                    read_image(&slot.fine, nn + 2, nn, (u, v))?[pi]
                };
                // The fine side: the child tile that contains the edge point just inside the coarse tile.
                let (ix, iy) = (x + (0.5 - u) * 1e-6 * size_f, y + (0.5 - v) * 1e-6 * size_f);
                let cid = TileId::new(face, fine, (ix / size_f).floor() as u32, (iy / size_f).floor() as u32).unwrap();
                let (cu, cv) = ((x / size_f - f64::from(cid.x())).clamp(0.0, 1.0), (y / size_f - f64::from(cid.y())).clamp(0.0, 1.0));
                if fine <= 11 {
                    let nn = node_cells(plane_cells, fine)?;
                    let slot: AtlasSlot = slot_of(&readers, cid, nn, true).ok()??;
                    let fine_read = read_image(&slot.fine, nn + 2, nn, (cu, cv))?[pi];
                    let mip = read_quadrant(slot.mip.as_ref()?, (cu, cv))?[pi];
                    // (the step with the blend at the end of the band m = 1: the parent's block quadrant the child carries; the hard step: the fine read)
                    Some((coarse_read, mip, fine_read))
                } else {
                    // level 14: the block at the lattice points (the plane at each of the 81 texels), read bilinearly
                    let nd = |a: usize, b: usize| {
                        let (lx, ly) = (
                            (f64::from(cid.x()) * size_f) + a as f64 * size_f / 8.0,
                            (f64::from(cid.y()) * size_f) + b as f64 * size_f / 8.0,
                        );
                        exact(dir_at(lx, ly), plane)
                    };
                    let (gx, gy) = (cu * 8.0, cv * 8.0);
                    let (i, j) = ((gx as usize).min(7), (gy as usize).min(7));
                    let (wx, wy) = (gx - i as f64, gy - j as f64);
                    let (t00, t10, t01, t11) = (nd(i, j)?, nd(i + 1, j)?, nd(i, j + 1)?, nd(i + 1, j + 1)?);
                    let block = (t00 * (1.0 - wx) + t10 * wx) * (1.0 - wy) + (t01 * (1.0 - wx) + t11 * wx) * wy;
                    Some((coarse_read, block, block))
                }
                .map(|(c, f, h)| (c, f, h))
            });
            let rows: Vec<(f64, f64, f64)> = rows.into_iter().flatten().collect();
            let report = |form: &str, mut e: Vec<f64>, spread: f64| {
                if e.is_empty() || !(spread > 0.0) {
                    return;
                }
                let over = 100.0 * e.iter().filter(|&&v| v > BOUND * spread).count() as f64 / e.len() as f64;
                let (p50, p95, mx) = (pct(&mut e, 0.5), pct(&mut e, 0.95), pct(&mut e, 1.0));
                let share = p95 / spread;
                let verdict = if share <= BOUND { "PASS" } else { "OVER" };
                println!("{name},{coarse}/{fine},{form},{},{p50:.4},{p95:.4},{mx:.4},{share:.3},{over:.2},{spread:.4},{verdict}", e.len());
            };
            // The steps as the plane's metres (the owner's bound, over the plane's own p5-p95 spread) and as the ground shading consumes them (both sides clamped to the look's input range, over the clamped plane's spread).
            for (tag, spread, clamp) in [("", spread, f64::INFINITY), (" [as shaded]", spread_shaded, cap)] {
                let d = |a: f64, b: f64| (a.min(clamp) - b.min(clamp)).abs();
                if coarse <= 10 {
                    report(
                        &format!("block10 vs the child's block quadrant at the end of its band (the blend){tag}"),
                        rows.iter().map(|r| d(r.0, r.1)).collect(),
                        spread,
                    );
                    report(
                        &format!("block10 vs the child's fine read (the hard step, no quadrant){tag}"),
                        rows.iter().map(|r| d(r.0, r.2)).collect(),
                        spread,
                    );
                } else {
                    report(&format!("level 13's exact read vs level 14's block{tag}"), rows.iter().map(|r| d(r.0, r.1)).collect(), spread);
                }
            }
        }
    }
}
