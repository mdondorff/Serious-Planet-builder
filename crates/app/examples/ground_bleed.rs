//! SPIKE-156 (S-GroundTex-1 E4, spike code, never merged): the bleed of the kind 21 channels (area and moisture on the 814 m regional cells, deposit and fill on the 102 m local cells) through three read forms, on a bench commit
//! after E5 (STRM-075). The nodes of a plane are read at the cell centres through `read_over` (at a centre the value is the decoded code); the strongest edges between adjacent nodes (the top 1 % of the neighbour differences) get
//! a profile along their axis in each read form: bilinear (today's read), cubic B-spline (the nodes as control points) and Catmull-Rom (reference). Per edge: the 10 % to 90 % width of the step between the two nodes in cells and m,
//! and the overshoot beyond the two node values as a share of the step. The terrain-gated form is not a function of the lattice alone: its width is that of the gating field (bounded in the record).
//! `cargo run --release -p planet --example ground_bleed -- COMMIT_DIR [--seed 14] [--half 256] [--threads 8]` (`--half`: half width in local cells of the window round the region's centre).
use std::path::PathBuf;
use std::sync::Arc;

use planet_cache::commit_channels::{read_over, Plane};
use planet_cache::global_store::GlobalWorld;
use planet_cache::l_layer::CommitLayer;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_world_def::WorldDefinition;

fn b3(t: f64) -> f64 {
    let t = t.abs();
    if t < 1.0 {
        2.0 / 3.0 - t * t + t * t * t / 2.0
    } else if t < 2.0 {
        (2.0 - t).powi(3) / 6.0
    } else {
        0.0
    }
}

/// The three reads along an axis at position `t` (cells from node 0; nodes at -1, 0, 1, 2 hold `v`).
fn bilinear(v: &[f64; 4], t: f64) -> f64 {
    if t <= 0.0 {
        v[0] * (-t) + v[1] * (1.0 + t)
    } else if t <= 1.0 {
        v[1] * (1.0 - t) + v[2] * t
    } else {
        v[2] * (2.0 - t) + v[3] * (t - 1.0)
    }
}

fn bspline(v: &[f64; 4], t: f64) -> f64 {
    (0..4).map(|k| v[k] * b3(t - (k as f64 - 1.0))).sum()
}

fn catmull(v: &[f64; 4], t: f64) -> f64 {
    let (p0, p1, p2, p3) = (v[0], v[1], v[2], v[3]);
    let t = t.clamp(0.0, 1.0);
    0.5 * ((2.0 * p1) + (-p0 + p2) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t * t * t)
}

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
    let (mut seed, mut threads, mut half) = (14u64, 8usize, 256usize);
    let mut it = a[1..].iter();
    while let Some(k) = it.next() {
        let v = it.next().expect("a value");
        match k.as_str() {
            "--seed" => seed = v.parse().unwrap(),
            "--threads" => threads = v.parse().unwrap(),
            "--half" => half = v.parse().unwrap(),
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
    let metre = |p: Vec3, q: Vec3| (p.x * q.x + p.y * q.y + p.z * q.z).clamp(-1.0, 1.0).acos() * SEED_WORLD_RADIUS_M;
    let local_m = metre(dir(2.0 * cx as f64 / n as f64 - 1.0, 2.0 * cy as f64 / n as f64 - 1.0), dir(2.0 * (cx + 1) as f64 / n as f64 - 1.0, 2.0 * cy as f64 / n as f64 - 1.0));
    println!("{}: face {} cells {n} tile {tile}; window centre local cell ({cx}, {cy}), half {half}; local cell {local_m:.1} m", commit_dir.display(), face.0);
    println!("plane,cell_m,nodes,strong_edges,step_p50,form,width_cells_p50,width_cells_p95,width_m_p50,width_m_p95,overshoot_p50,overshoot_p95,overshoot_max");
    for (plane, name, per) in [(Plane::Area, "area", 8usize), (Plane::Moisture, "moisture", 8), (Plane::Deposit, "deposit", 1), (Plane::Fill, "fill", 1)] {
        let m = n / per; // nodes a face edge
        let (c0, c1) = (cx / per, cy / per);
        let hw = (half / per).max(8);
        let (x0, y0) = (c0.saturating_sub(hw), c1.saturating_sub(hw));
        let w = 2 * hw;
        let cell_m = local_m * per as f64;
        let rows: Vec<Vec<f64>> = planet_core::par::map(&threads, w, &|r| {
            (0..w)
                .map(|c| {
                    let (i, j) = (x0 + c, y0 + r);
                    let d = dir(2.0 * (i as f64 + 0.5) / m as f64 - 1.0, 2.0 * (j as f64 + 0.5) / m as f64 - 1.0);
                    read_over(&[&ch], d, plane).unwrap_or(None).unwrap_or(f64::NAN)
                })
                .collect()
        });
        // the neighbour differences along both axes
        let mut diffs: Vec<(f64, usize, usize, bool)> = Vec::new();
        for r in 1..w - 2 {
            for c in 1..w - 2 {
                for (dx, dy, horizontal) in [(1usize, 0usize, true), (0, 1, false)] {
                    let (v0, v1) = (rows[r][c], rows[r + dy][c + dx]);
                    let d = (v1 - v0).abs();
                    let around = if horizontal { [rows[r][c - 1], rows[r][c + 2]] } else { [rows[r - 1][c], rows[r + 2][c]] };
                    if d.is_finite() && d > 0.0 && around.iter().all(|x| x.is_finite()) {
                        diffs.push((d, r, c, horizontal));
                    }
                }
            }
        }
        if diffs.is_empty() {
            println!("{name},{cell_m:.0},{},0,-,no edges (the plane is constant or absent in the window)", w * w);
            continue;
        }
        let mut ds: Vec<f64> = diffs.iter().map(|d| d.0).collect();
        let cut = pct(&mut ds, 0.99);
        let strong: Vec<&(f64, usize, usize, bool)> = diffs.iter().filter(|d| d.0 >= cut).collect();
        let mut steps: Vec<f64> = strong.iter().map(|d| d.0).collect();
        let step_p50 = pct(&mut steps, 0.5);
        for (form, f) in [("bilinear", bilinear as fn(&[f64; 4], f64) -> f64), ("bspline", bspline), ("catmull-rom", catmull)] {
            let (mut widths, mut over): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
            for &&(_, r, c, horizontal) in &strong {
                let v: [f64; 4] = if horizontal { [rows[r][c - 1], rows[r][c], rows[r][c + 1], rows[r][c + 2]] } else { [rows[r - 1][c], rows[r][c], rows[r + 1][c], rows[r + 2][c]] };
                let (lo, hi) = (v[1].min(v[2]), v[1].max(v[2]));
                let step = hi - lo;
                // the 10 % to 90 % width over [-1, 2] (the first rising crossing of 10 % and the first crossing of 90 % after it, from the low node's side) and the overshoot inside the pair [0, 1]
                let up = v[2] > v[1];
                let norm = |x: f64| if up { (x - lo) / step } else { (hi - x) / step };
                let (mut t10, mut t90) = (f64::NAN, f64::NAN);
                let mut prev = norm(f(&v, -1.0));
                for k in 1..=3000 {
                    let t = -1.0 + k as f64 * 0.001;
                    let cur = norm(f(&v, t));
                    if t10.is_nan() && prev < 0.1 && cur >= 0.1 {
                        t10 = t;
                    }
                    if t10.is_finite() && t90.is_nan() && prev < 0.9 && cur >= 0.9 {
                        t90 = t;
                    }
                    prev = cur;
                }
                if t10.is_finite() && t90.is_finite() {
                    widths.push(t90 - t10);
                }
                let mut o = 0.0f64;
                for k in 0..=1000 {
                    let x = f(&v, k as f64 * 0.001);
                    o = o.max((x - hi).max(lo - x));
                }
                over.push(o / step);
            }
            let (mut wm, mut w95) = (widths.clone(), widths.clone());
            println!(
                "{name},{cell_m:.0},{},{},{:.2},{form},{:.2},{:.2},{:.0},{:.0},{:.3},{:.3},{:.3}",
                w * w,
                strong.len(),
                step_p50,
                pct(&mut wm, 0.5),
                pct(&mut w95, 0.95),
                pct(&mut widths.clone(), 0.5) * cell_m,
                pct(&mut widths.clone(), 0.95) * cell_m,
                pct(&mut over.clone(), 0.5),
                pct(&mut over.clone(), 0.95),
                pct(&mut over, 1.0)
            );
        }
    }
}
