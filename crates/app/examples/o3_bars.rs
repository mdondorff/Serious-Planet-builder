//! SPIKE-149 (S-Erosion-6 D1 bars 1 to 6): the decoded surface of a bench commit under the process's `PLANET_SPIKE_O3_*` levers, as the viewer reads it (`WorldTerrain::open_commit_in_memory`, rivers off),
//! on a few windows of 64 x 64 samples at half a local cell (about 51 m): the region's centre, the first lake found, and (where there is one) the first sea point.
//! For each window: the heights on 1 thread and on N threads (bit equality, bar 1), the bounds of the window's cap (every sample inside, bar 3), the time per window on each (bar 6), and the heights written to
//! `OUT/<window>.f64` with the distance in cells to the nearest lake cell (`<window>.lake` as u8, 255: none within 20) for the comparison with main's run (`o3_compare.py`: bars 4 and 5). The seams (bar 2):
//! pairs of points 1e-9 rad apart across the first L tile edge of the region, `OUT/seam.f64`.
//! `cargo run --release -p planet --example o3_bars -- COMMIT_DIR OUT_DIR [--seed 14] [--threads 8]`.

use std::path::PathBuf;
use std::time::Instant;

use planet::worldfield::WorldTerrain;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_world_def::WorldDefinition;

const WINDOW: usize = 64;
/// Samples per local cell along an axis.
const PER_CELL: f64 = 2.0;

fn dir_of(face: Face, n: usize, x: f64, y: f64) -> Vec3 {
    face_to_direction(&TangentWarp, face, 2.0 * x / n as f64 - 1.0, 2.0 * y / n as f64 - 1.0)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (commit_dir, out) = (PathBuf::from(&a[0]), PathBuf::from(&a[1]));
    let (mut seed, mut threads) = (14u64, 8usize);
    let mut it = a[2..].iter();
    while let Some(k) = it.next() {
        match k.as_str() {
            "--seed" => seed = it.next().expect("a seed").parse().expect("a number"),
            "--threads" => threads = it.next().expect("a count").parse().expect("a number"),
            other => panic!("unknown argument {other}"),
        }
    }
    std::fs::create_dir_all(&out).expect("the output folder");
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let commit = Commit::read(&commit_dir).expect("the commit").expect("a commit of the new chain");
    let spec = commit.spec;
    let (n, tile) = (spec.cells as usize, spec.tile as usize);
    let tiles: Vec<(u8, u32, u32)> = commit.tiles.keys().copied().collect();
    let face = Face(tiles[0].0);
    let (ti0, ti1) = (tiles.iter().map(|t| t.1).min().unwrap() as usize, tiles.iter().map(|t| t.1).max().unwrap() as usize);
    let (tj0, tj1) = (tiles.iter().map(|t| t.2).min().unwrap() as usize, tiles.iter().map(|t| t.2).max().unwrap() as usize);
    let (x0, x1, y0, y1) = (ti0 * tile, (ti1 + 1) * tile, tj0 * tile, (tj1 + 1) * tile);
    let started = Instant::now();
    let world = WorldTerrain::open_commit_in_memory(def, &commit_dir, threads).expect("the commit opens in memory");
    println!("opened in {:.1} s; region cells x {x0}..{x1}, y {y0}..{y1} of face {}", started.elapsed().as_secs_f64(), face.0);
    let field = world.field().expect("the height field");
    let lakes = world.lake_masks();

    // windows: the centre of the region, the first lake, the first sea point
    let mut windows: Vec<(String, f64, f64)> = vec![("centre".into(), (x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0)];
    if let Some(l) = lakes {
        'scan: for j in (y0..y1).step_by(48) {
            for i in (x0..x1).step_by(48) {
                if matches!(l.lake_at(face, i as i64, j as i64), Ok(Some(_))) {
                    windows.push(("lake".into(), i as f64, j as f64));
                    break 'scan;
                }
            }
        }
    }
    'sea: for j in (y0..y1).step_by(96) {
        for i in (x0..x1).step_by(96) {
            if field.height(dir_of(face, n, i as f64 + 0.5, j as f64 + 0.5)) <= 0.0 {
                windows.push(("sea".into(), i as f64, j as f64));
                break 'sea;
            }
        }
    }
    let half = WINDOW as f64 / PER_CELL / 2.0;
    let mut report = String::new();
    for (name, cx, cy) in &windows {
        let dirs: Vec<Vec3> = (0..WINDOW * WINDOW)
            .map(|k| dir_of(face, n, cx - half + (k % WINDOW) as f64 / PER_CELL + 0.25, cy - half + (k / WINDOW) as f64 / PER_CELL + 0.25))
            .collect();
        let t = Instant::now();
        let h1 = field.heights_threaded_until(&dirs, &|| false, &1usize);
        let ms1 = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let hn = field.heights_threaded_until(&dirs, &|| false, &threads);
        let msn = t.elapsed().as_secs_f64() * 1e3;
        let same = h1.iter().zip(&hn).all(|(a, b)| a.to_bits() == b.to_bits());
        // a second, fresh evaluation of one point per sample on the single-read path: incremental (batch) equals fresh (single)
        let fresh = dirs.iter().step_by(37).zip(h1.iter().step_by(37)).all(|(d, h)| field.height(*d).to_bits() == h.to_bits());
        let centre_dir = dir_of(face, n, *cx, *cy);
        let radius = half * core::f64::consts::FRAC_PI_2 / n as f64 * 1.5;
        let (lo, hi) = field.height_bounds(centre_dir, radius);
        let inside = h1.iter().all(|h| *h >= lo - 1e-6 && *h <= hi + 1e-6);
        let finite = h1.iter().all(|h| h.is_finite());
        let mut bytes = Vec::with_capacity(h1.len() * 8);
        for h in &h1 {
            bytes.extend_from_slice(&h.to_le_bytes());
        }
        std::fs::write(out.join(format!("{name}.f64")), bytes).expect("the heights");
        // the distance in cells to the nearest lake cell (255: none within 20 cells)
        let mut lake = vec![255u8; WINDOW * WINDOW];
        if let Some(l) = lakes {
            let wet = |i: i64, j: i64| matches!(l.lake_at(face, i, j), Ok(Some(_)));
            let mut memo = std::collections::HashMap::new();
            for (k, v) in lake.iter_mut().enumerate() {
                let (ci, cj) = (
                    (cx - half + (k % WINDOW) as f64 / PER_CELL).floor() as i64,
                    (cy - half + (k / WINDOW) as f64 / PER_CELL).floor() as i64,
                );
                let mut best = f64::INFINITY;
                for dj in -20..=20i64 {
                    for di in -20..=20i64 {
                        let d = ((di * di + dj * dj) as f64).sqrt();
                        if d < best && d <= 20.0 && *memo.entry((ci + di, cj + dj)).or_insert_with(|| wet(ci + di, cj + dj)) {
                            best = d;
                        }
                    }
                }
                if best.is_finite() {
                    *v = best.round() as u8;
                }
            }
        }
        std::fs::write(out.join(format!("{name}.lake")), lake).expect("the lake distances");
        let line = format!(
            "window {name} at cell ({cx:.0}, {cy:.0}): bit-identical on 1 and {threads} threads {same}, batch equals single reads {fresh}, all finite {finite}, bounds [{lo:.2}, {hi:.2}] hold every sample {inside}, {ms1:.0} ms on 1 thread, {msn:.0} ms on {threads} ({:.2} ms per 1000 samples on 1)",
            ms1 / (WINDOW * WINDOW) as f64 * 1000.0
        );
        println!("{line}");
        report.push_str(&line);
        report.push('\n');
    }

    // bar 6: 10 km and 2 km relief p50 of the decoded surface (a window of 512 x 512 samples at half a cell, 26 km, decimated to 102 m cells; the windows move by 7 cells, land centres only)
    {
        let big = 512usize;
        let (ccx, ccy) = ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0);
        let dirs: Vec<Vec3> = (0..big * big)
            .map(|k| dir_of(face, n, ccx - 128.0 + (k % big) as f64 / PER_CELL + 0.25, ccy - 128.0 + (k / big) as f64 / PER_CELL + 0.25))
            .collect();
        let t = Instant::now();
        let h = field.heights_threaded_until(&dirs, &|| false, &threads);
        let secs = t.elapsed().as_secs_f64();
        let cells = big / 2;
        let g = |x: usize, y: usize| h[(2 * y) * big + 2 * x];
        let relief_p50 = |win: usize| {
            let mut v = Vec::new();
            let mut y = 0;
            while y + win <= cells {
                let mut x = 0;
                while x + win <= cells {
                    if g(x + win / 2, y + win / 2) > 0.0 {
                        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                        for yy in y..y + win {
                            for xx in x..x + win {
                                let z = g(xx, yy);
                                lo = lo.min(z);
                                hi = hi.max(z);
                            }
                        }
                        v.push(hi - lo);
                    }
                    x += 7;
                }
                y += 7;
            }
            v.sort_by(|a, b| a.total_cmp(b));
            if v.is_empty() {
                f64::NAN
            } else {
                v[v.len() / 2]
            }
        };
        let line = format!(
            "relief 10 km p50 {:.3} m, 2 km p50 {:.3} m ({:.1} s for {} samples on {threads} threads)",
            relief_p50(98),
            relief_p50(20),
            secs,
            big * big
        );
        println!("{line}");
        report.push_str(&line);
        report.push('\n');
    }

    // a viewer-like tile batch: 129 x 129 points over `TILE_CELLS` cells, in tiles side by side (the time of the first and of the next, on 1 thread and on N)
    if std::env::var("O3_TILES").is_ok() {
        let cells_per_tile = 24.0;
        let (ccx, ccy) = ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0);
        for t in 0..4 {
            let (ox, oy) = (ccx + (t % 2) as f64 * cells_per_tile, ccy + (t / 2) as f64 * cells_per_tile);
            let dirs: Vec<Vec3> = (0..129 * 129)
                .map(|k| dir_of(face, n, ox + (k % 129) as f64 * cells_per_tile / 128.0, oy + (k / 129) as f64 * cells_per_tile / 128.0))
                .collect();
            let th = if t < 2 { 1usize } else { threads };
            let started = Instant::now();
            let h = field.heights_threaded_until(&dirs, &|| false, &th);
            println!("tile {t} on {th} threads: {:.0} ms (first height {:.3})", started.elapsed().as_secs_f64() * 1e3, h[0]);
        }
    }

    if std::env::var("O3_TILES").is_ok() {
        let (ccx, ccy) = ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0);
        for km in [1.2f64, 5.0, 20.0, 80.0] {
            let r = km * 1000.0 / 6.4e6;
            let started = Instant::now();
            let mut last = (0.0, 0.0);
            for k in 0..20 {
                last = field.height_bounds(dir_of(face, n, ccx + k as f64 * 3.0, ccy), r);
            }
            println!("bounds cap {km} km: {:.1} ms per call ({:.1}, {:.1})", started.elapsed().as_secs_f64() * 1e3 / 20.0, last.0, last.1);
        }
    }

    // O3_SCAN: an incised hillside: a 10 km window with a relief of 70 to 120 m whose steepest 2 km window has a relief of at least 45 m (heights every 4 cells, about 400 m); prints the middle of that 2 km window
    if std::env::var("O3_SCAN").is_ok() {
        let step = 4usize;
        let (nx, ny) = ((x1 - x0) / step, (y1 - y0) / step);
        let dirs: Vec<Vec3> =
            (0..nx * ny).map(|k| dir_of(face, n, (x0 + (k % nx) * step) as f64 + 0.5, (y0 + (k / nx) * step) as f64 + 0.5)).collect();
        let h = field.heights_threaded_until(&dirs, &|| false, &threads);
        let (big, small) = (25usize, 5usize);
        // O3_SCAN_NEAR=lat,lon,km: only windows within km of that place (any 10 km relief from 20 m)
        let near: Option<(Vec3, f64)> = std::env::var("O3_SCAN_NEAR").ok().and_then(|v| {
            let p: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (p.len() == 3).then(|| (Vec3::from_lat_lon(p[0].to_radians(), p[1].to_radians()), p[2]))
        });
        let relief = |x: usize, y: usize, w: usize| {
            let (mut lo, mut hi, mut land) = (f64::INFINITY, f64::NEG_INFINITY, true);
            for yy in y..y + w {
                for xx in x..x + w {
                    let z = h[yy * nx + xx];
                    land &= z > 60.0;
                    lo = lo.min(z);
                    hi = hi.max(z);
                }
            }
            (hi - lo, land)
        };
        let mut found: Vec<(f64, f64, usize, usize, f64)> = Vec::new();
        let mut y = 0;
        while y + big <= ny {
            let mut x = 0;
            while x + big <= nx {
                let (r10, land) = relief(x, y, big);
                let near_ok = near.is_none_or(|(c, km)| {
                    let mid = dirs[(y + big / 2) * nx + x + big / 2];
                    libm::acos(mid.dot(c).clamp(-1.0, 1.0)) * SEED_WORLD_RADIUS_M / 1000.0 <= km
                });
                if land && near_ok && (if near.is_some() { (20.0..=400.0).contains(&r10) } else { (70.0..=120.0).contains(&r10) }) {
                    let mut best = (0.0, 0, 0);
                    for yy in (y..=y + big - small).step_by(2) {
                        for xx in (x..=x + big - small).step_by(2) {
                            let (r2, _) = relief(xx, yy, small);
                            if r2 > best.0 {
                                best = (r2, xx, yy);
                            }
                        }
                    }
                    if best.0 >= 45.0 {
                        // the curvature of the ground in that 2 km window: the rms of the Laplacian of the heights 400 m apart (incision: valleys and ridges, not a plain slope)
                        let (mut sum, mut cnt) = (0.0, 0.0);
                        for yy in best.2.max(1)..(best.2 + small).min(ny - 1) {
                            for xx in best.1.max(1)..(best.1 + small).min(nx - 1) {
                                let l = h[yy * nx + xx + 1] + h[yy * nx + xx - 1] + h[(yy + 1) * nx + xx] + h[(yy - 1) * nx + xx]
                                    - 4.0 * h[yy * nx + xx];
                                sum += l * l;
                                cnt += 1.0;
                            }
                        }
                        found.push((r10, best.0, best.1, best.2, libm::sqrt(sum / cnt)));
                    }
                }
                x += 6;
            }
            y += 6;
        }
        println!("scan: {} windows of 10 km with a relief of 70 to 120 m and a 2 km window of 45 m or more", found.len());
        found.sort_by(|a, b| b.4.total_cmp(&a.4));
        for (r10, r2, xs, ys, curv) in found.iter().take(10) {
            let (cx, cy) = (xs + small / 2, ys + small / 2);
            let (lat, lon) = dirs[cy * nx + cx].lat_lon();
            println!(
                "scan: 10 km relief {r10:.0} m, steepest 2 km relief {r2:.0} m, curvature rms {curv:.1} m, at lat {:.4} lon {:.4}, height {:.0} m",
                lat.to_degrees(),
                lon.to_degrees(),
                h[cy * nx + cx]
            );
        }
    }

    // the seams: pairs 1e-9 rad apart across the first L tile edge inside the region (the line i = (ti0 + 1) * tile), along 64 samples
    let edge_i = ((ti0 + ti1) / 2 + 1) as f64 * tile as f64;
    let ncells = n as f64;
    let mut seam = Vec::new();
    for k in 0..64 {
        let j = (y0 + y1) as f64 / 2.0 + k as f64 * 3.1;
        let p = dir_of(face, n, edge_i, j);
        let t = (dir_of(face, n, edge_i + 1.0, j) - p).normalized();
        let (a, b) = ((p + t * 1e-9).normalized(), (p - t * 1e-9).normalized());
        let (ha, hb) = (field.height(a), field.height(b));
        seam.extend_from_slice(&ha.to_le_bytes());
        seam.extend_from_slice(&hb.to_le_bytes());
    }
    let _ = ncells;
    // D1 bar 2 at identical boundary points: the point of the tile edge read in the batch of the tile on one side and in the batch of the tile on the other (the points of two tiles' meshes
    // around the edge), and by a single read; and pairs 1 mm apart (+-0.5 mm) across the edge
    {
        let (mut worst_identical, mut bit_identical, mut worst_probe) = (0.0f64, true, 0.0f64);
        let probe_rad = 0.5e-3 / SEED_WORLD_RADIUS_M;
        for k in 0..64 {
            let j = (y0 + y1) as f64 / 2.0 + k as f64 * 3.1;
            let p = dir_of(face, n, edge_i, j);
            let left: Vec<Vec3> = (0..33).map(|m| dir_of(face, n, edge_i - m as f64 * 0.5, j)).collect();
            let right: Vec<Vec3> = (0..33).map(|m| dir_of(face, n, edge_i + m as f64 * 0.5, j)).collect();
            let (hl, hr) =
                (field.heights_threaded_until(&left, &|| false, &1usize), field.heights_threaded_until(&right, &|| false, &1usize));
            let single = field.height(p);
            worst_identical = worst_identical.max((hl[0] - hr[0]).abs()).max((hl[0] - single).abs());
            bit_identical &= hl[0].to_bits() == hr[0].to_bits() && hl[0].to_bits() == single.to_bits();
            let t = (dir_of(face, n, edge_i + 1.0, j) - p).normalized();
            let (a, b) = ((p + t * probe_rad).normalized(), (p - t * probe_rad).normalized());
            worst_probe = worst_probe.max((field.height(a) - field.height(b)).abs());
        }
        let line = format!("seam identical points (the tile edge read in each side's batch and singly): 64 points, bit-identical {bit_identical}, largest gap {worst_identical:.3e} m; pairs +-0.5 mm: largest gap {worst_probe:.3e} m");
        println!("{line}");
        report.push_str(&line);
        report.push('\n');
    }
    std::fs::write(out.join("seam.f64"), seam).expect("the seams");
    {
        use planet_generators::o3::stats::{LG_HIT, LG_MISS, LG_NONE};
        use std::sync::atomic::Ordering::Relaxed;
        println!(
            "fast steering: memo hits {}, computed {}, fell back {}",
            LG_HIT.load(Relaxed),
            LG_MISS.load(Relaxed),
            LG_NONE.load(Relaxed)
        );
    }
    std::fs::write(out.join("report.txt"), report).expect("the report");
}
