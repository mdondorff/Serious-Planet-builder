//! SPIKE-150 (S-Erosion-7 E2; S-Erosion-6 D1 bars 1, 3, 4 and 6): the decoded surface of a bench commit as the viewer reads it (`WorldTerrain::open_commit_in_memory`, rivers off), with the roughness lever of
//! `PLANET_SPIKE_ROUGH*` on and off (E1's read), on one field, on a few windows of 64 x 64 samples at half a local cell (about 51 m): the region's centre, the first lake found and the first sea point.
//! Per window: bit equality on 1 and N threads and of a batch with single reads (bar 1), every sample inside the cap's bounds (bar 3), `delta_h` on the water and its 1-cell shore ring (bar 4: 0 required) and
//! at 2 and 3 cells; per commit: the 10 km and 2 km relief p50 of both reads (bar 6) and the gap across the first L tile edge (bar 2: the smoothed gap against the plain read's).
//! `PLANET_SPIKE_ROUGH=8 cargo run --release -p planet --example e2_bars -- COMMIT_DIR [--seed 14] [--threads 8]`.

use std::path::PathBuf;
use std::time::Instant;

use planet::worldfield::WorldTerrain;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::height::HeightField;
use planet_generators::rough::{set_for_tests, Rough};
use planet_world_def::WorldDefinition;

const WINDOW: usize = 64;
const PER_CELL: f64 = 2.0;

fn dir_of(face: Face, n: usize, x: f64, y: f64) -> Vec3 {
    face_to_direction(&TangentWarp, face, 2.0 * x / n as f64 - 1.0, 2.0 * y / n as f64 - 1.0)
}

fn bits(v: &[f64]) -> Vec<u64> {
    v.iter().map(|h| h.to_bits()).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let commit_dir = PathBuf::from(&a[0]);
    let (mut seed, mut threads) = (14u64, 8usize);
    let mut it = a[1..].iter();
    while let Some(k) = it.next() {
        match k.as_str() {
            "--seed" => seed = it.next().expect("a seed").parse().expect("a number"),
            "--threads" => threads = it.next().expect("a count").parse().expect("a number"),
            other => panic!("unknown argument {other}"),
        }
    }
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
    let on = Rough::from_env();
    assert!(!on.is_off(), "set PLANET_SPIKE_ROUGH to the amplitude in metres");
    set_for_tests(Some(on));
    let world = WorldTerrain::open_commit_in_memory(def, &commit_dir, threads).expect("the commit opens in memory");
    println!(
        "{}: opened in {:.1} s; region cells x {x0}..{x1}, y {y0}..{y1} of face {}",
        commit_dir.display(),
        started.elapsed().as_secs_f64(),
        face.0
    );
    // one field: the lever on, then (set_for_tests) off
    let smooth = world.field().expect("the height field");
    let mut windows: Vec<(String, f64, f64)> = vec![("centre".into(), (x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0)];
    if let Some(l) = world.lake_masks() {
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
            if smooth.height(dir_of(face, n, i as f64 + 0.5, j as f64 + 0.5)) <= 0.0 {
                windows.push(("sea".into(), i as f64, j as f64));
                break 'sea;
            }
        }
    }
    let half = WINDOW as f64 / PER_CELL / 2.0;
    let mut smooth_heights: Vec<(Vec<Vec3>, Vec<f64>)> = Vec::new();
    for (name, cx, cy) in &windows {
        let dirs: Vec<Vec3> = (0..WINDOW * WINDOW)
            .map(|k| dir_of(face, n, cx - half + (k % WINDOW) as f64 / PER_CELL + 0.25, cy - half + (k / WINDOW) as f64 / PER_CELL + 0.25))
            .collect();
        let t = Instant::now();
        let h1 = smooth.heights_threaded_until(&dirs, &|| false, &1usize);
        let ms1 = t.elapsed().as_secs_f64() * 1e3;
        let hn = smooth.heights_threaded_until(&dirs, &|| false, &threads);
        let same = bits(&h1) == bits(&hn);
        let fresh = dirs.iter().step_by(37).zip(h1.iter().step_by(37)).all(|(d, h)| smooth.height(*d).to_bits() == h.to_bits());
        let radius = half * core::f64::consts::FRAC_PI_2 / n as f64 * 1.5;
        let (lo, hi) = smooth.height_bounds(dir_of(face, n, *cx, *cy), radius);
        let inside = h1.iter().all(|h| *h >= lo - 1e-6 && *h <= hi + 1e-6);
        let finite = h1.iter().all(|h| h.is_finite());
        println!(
            "window {name} at cell ({cx:.0}, {cy:.0}): bar 1 bit-identical on 1 and {threads} threads {same}, batch equals single reads {fresh}, finite {finite}; bar 3 bounds [{lo:.2}, {hi:.2}] hold every sample {inside}; {:.2} ms per 1000 samples on 1 thread",
            ms1 / (WINDOW * WINDOW) as f64 * 1000.0
        );
        smooth_heights.push((dirs, h1));
    }
    // bar 6 (the smoothed read's relief) and bar 2
    let big = 512usize;
    let (ccx, ccy) = ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0);
    let relief_dirs: Vec<Vec3> = (0..big * big)
        .map(|k| dir_of(face, n, ccx - 128.0 + (k % big) as f64 / PER_CELL + 0.25, ccy - 128.0 + (k / big) as f64 / PER_CELL + 0.25))
        .collect();
    let relief = |h: &[f64], win: usize| {
        let cells = big / 2;
        let g = |x: usize, y: usize| h[(2 * y) * big + 2 * x];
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
    let t = Instant::now();
    let rs = smooth.heights_threaded_until(&relief_dirs, &|| false, &threads);
    let secs = t.elapsed().as_secs_f64();
    let edge = ((ti0 + 1) * tile) as f64;
    let seam_pairs: Vec<(Vec3, Vec3)> = (0..64)
        .map(|k| {
            let y = y0 as f64 + 8.0 + k as f64 * ((y1 - y0) as f64 - 16.0) / 64.0;
            (dir_of(face, n, edge - 1e-7, y + 0.5), dir_of(face, n, edge + 1e-7, y + 0.5))
        })
        .collect();
    let gap = |f: &dyn HeightField| seam_pairs.iter().map(|(a, b)| (f.height(*a) - f.height(*b)).abs()).fold(0.0f64, f64::max);
    let seam_smooth = gap(smooth.as_ref());
    set_for_tests(Some(Rough::OFF));
    let plain = &smooth;
    let rp = plain.heights_threaded_until(&relief_dirs, &|| false, &threads);
    let seam_plain = gap(plain.as_ref());
    println!(
        "bar 6: relief 10 km p50 {:.3} m lever on against {:.3} m off (ratio {:.4}), 2 km p50 {:.3} against {:.3} (ratio {:.4}); {:.1} s for {} samples on {threads} threads",
        relief(&rs, 98),
        relief(&rp, 98),
        relief(&rs, 98) / relief(&rp, 98),
        relief(&rs, 20),
        relief(&rp, 20),
        relief(&rs, 20) / relief(&rp, 20),
        secs,
        big * big
    );
    println!("bar 2: the largest gap across the first L tile edge, 2e-7 cells apart: {seam_smooth:.6} m lever on, {seam_plain:.6} m off (within the off gap plus 1 mm: {})", seam_smooth <= seam_plain + 1e-3);
    // bar 4: the lever on against the plain read on the water and its 1-cell shore ring (by the distance in cells to the nearest lake cell; the sea: where the plain surface is at or under 0)
    for ((name, cx, cy), (dirs, hs)) in windows.iter().zip(&smooth_heights) {
        let hp = plain.heights_threaded_until(dirs, &|| false, &threads);
        let mut by_distance = [(0usize, 0.0f64); 8];
        let mut moves: Vec<f64> = hs.iter().zip(&hp).map(|(s, p)| (s - p).abs()).collect();
        moves.sort_by(|a, b| a.total_cmp(b));
        let q = |f: f64| moves[((moves.len() - 1) as f64 * f) as usize];
        println!(
            "window {name}: |lever on - off| p50 {:.3} m, p90 {:.3}, p99 {:.3}, max {:.3}; {:.1} % of the samples move by over 0.5 m",
            q(0.5),
            q(0.9),
            q(0.99),
            q(1.0),
            100.0 * moves.iter().filter(|m| **m > 0.5).count() as f64 / moves.len() as f64
        );
        let (mut wet_n, mut wet_off) = (0usize, 0usize);
        for (k, (s, p)) in hs.iter().zip(&hp).enumerate() {
            let (ci, cj) =
                ((cx - half + (k % WINDOW) as f64 / PER_CELL).floor() as i64, (cy - half + (k / WINDOW) as f64 / PER_CELL).floor() as i64);
            let mut best = f64::INFINITY;
            if let Some(l) = world.lake_masks() {
                for dj in -3..=3i64 {
                    for di in -3..=3i64 {
                        let d = ((di * di + dj * dj) as f64).sqrt();
                        if d < best && matches!(l.lake_at(face, ci + di, cj + dj), Ok(Some(_))) {
                            best = d;
                        }
                    }
                }
            }
            if *p <= 0.0 {
                best = 0.0;
            }
            if best.is_finite() {
                let c = (best.round() as usize).min(7);
                by_distance[c].0 += 1;
                by_distance[c].1 = by_distance[c].1.max((s - p).abs());
                if best <= 1.5 {
                    wet_n += 1;
                    wet_off += usize::from(s.to_bits() != p.to_bits());
                }
            }
        }
        println!(
            "window {name}: bar 4 delta_h on the water and its ring: {wet_off} of {wet_n} samples differ; largest |lever on - off| by cell distance from the water (0, 1, 2, 3 cells): {:?}",
            by_distance.iter().take(4).map(|(n, d)| (*n, (d * 1000.0).round() / 1000.0)).collect::<Vec<_>>()
        );
    }
}
