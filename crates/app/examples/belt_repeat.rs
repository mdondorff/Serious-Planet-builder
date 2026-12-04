//! S-Erosion-7 E5 (O4, spike): the 300 km repetition read of the belts' height, D2's measure. Opens the world's base `B` (the in-memory bake at `--res` cells a face edge, as the viewer's `--global-res`), samples the cell
//! centres of the interior of each face (|s|, |t| <= `--interior`, so the cells are within a few per cent of one size), and reads the masked normalised autocovariance of `B` over the belt land (cells above `--min-h`,
//! the local mean of a 600 km box removed) along the four lattice directions (x, y and the two diagonals) at lags up to `--max-lag-km`. A repetition at 300 km shows as a bump of the autocorrelation at that lag over its
//! neighbours at 150-250 and 350-450 km. `--synthetic AMP` adds a plane wave of 300 km wavelength and AMP metres to the belt cells first (the calibrated case: the measure's response to a known repetition).
//! Usage: `belt_repeat --seed 14 --res 1024 [--min-h 1500] [--interior 0.7] [--max-lag-km 700] [--synthetic AMP] [--csv FILE]`. CPU only, read only.
use planet::worldfield::WorldTerrain;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, EARTH_RADIUS_M as R};
use planet_world_def::WorldDefinition;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| a.iter().position(|x| x == k).map(|i| a[i + 1].clone());
    let seed: u64 = get("--seed").map_or(14, |s| s.parse().expect("--seed"));
    let res: u32 = get("--res").map_or(1024, |s| s.parse().expect("--res"));
    let min_h: f64 = get("--min-h").map_or(1500.0, |s| s.parse().expect("--min-h"));
    let interior: f64 = get("--interior").map_or(0.7, |s| s.parse().expect("--interior"));
    let max_lag_km: f64 = get("--max-lag-km").map_or(700.0, |s| s.parse().expect("--max-lag-km"));
    let synthetic: f64 = get("--synthetic").map_or(0.0, |s| s.parse().expect("--synthetic"));
    let t0 = std::time::Instant::now();
    let def = WorldDefinition::single_planet(R, seed);
    let world = WorldTerrain::open(def, res).unwrap_or_else(|e| panic!("opening the world: {e}"));
    eprintln!("world opened ({:.0} s)", t0.elapsed().as_secs_f64());
    let n = res as usize;
    // the edge of a face is 2 pi R / 4 long: the cell at the centre of a face
    let cell_km = std::f64::consts::FRAC_PI_2 * R / 1000.0 / f64::from(res);
    let lo = ((0.5 - 0.5 * interior) * n as f64) as usize;
    let hi = ((0.5 + 0.5 * interior) * n as f64) as usize;
    let side = hi - lo;
    let max_lag = (max_lag_km / cell_km).ceil() as usize;
    let box_cells = (600.0 / cell_km).round() as usize | 1;
    let map = TangentWarp;
    let mut acc = vec![[0.0f64; 4]; max_lag + 1];
    let mut wgt = vec![[0.0f64; 4]; max_lag + 1];
    let (mut belt_cells, mut land_cells) = (0usize, 0usize);
    let mut var_sum = (0.0f64, 0.0f64);
    for face in 0..6u8 {
        // B at the interior cell centres
        let mut h = vec![f64::NAN; side * side];
        for j in 0..side {
            for i in 0..side {
                let d = face_to_direction(&map, Face(face), 2.0 * ((lo + i) as f64 + 0.5) / n as f64 - 1.0, 2.0 * ((lo + j) as f64 + 0.5) / n as f64 - 1.0);
                if let Some(v) = world.base_elevation_c1(d) {
                    h[j * side + i] = v;
                }
            }
        }
        land_cells += h.iter().filter(|v| **v > 0.0).count();
        let mask: Vec<bool> = h.iter().map(|&v| v >= min_h).collect();
        belt_cells += mask.iter().filter(|m| **m).count();
        // the synthetic repetition: a plane wave of 300 km wavelength along x and along y on the belt cells
        if synthetic != 0.0 {
            let k = 2.0 * std::f64::consts::PI * cell_km / 300.0;
            for j in 0..side {
                for i in 0..side {
                    if mask[j * side + i] {
                        h[j * side + i] += synthetic * 0.5 * (libm::sin(k * i as f64) + libm::sin(k * j as f64));
                    }
                }
            }
        }
        // the local mean over a 600 km box (box filter over the belt cells), removed
        let half = box_cells / 2;
        let mut sum = vec![0.0f64; (side + 1) * (side + 1)];
        let mut cnt = vec![0.0f64; (side + 1) * (side + 1)];
        for j in 0..side {
            for i in 0..side {
                let (v, m) = if mask[j * side + i] { (h[j * side + i], 1.0) } else { (0.0, 0.0) };
                sum[(j + 1) * (side + 1) + i + 1] = v + sum[j * (side + 1) + i + 1] + sum[(j + 1) * (side + 1) + i] - sum[j * (side + 1) + i];
                cnt[(j + 1) * (side + 1) + i + 1] = m + cnt[j * (side + 1) + i + 1] + cnt[(j + 1) * (side + 1) + i] - cnt[j * (side + 1) + i];
            }
        }
        let boxed = |t: &[f64], x0: usize, y0: usize, x1: usize, y1: usize| t[y1 * (side + 1) + x1] - t[y0 * (side + 1) + x1] - t[y1 * (side + 1) + x0] + t[y0 * (side + 1) + x0];
        let mut anom = vec![0.0f64; side * side];
        for j in 0..side {
            for i in 0..side {
                if !mask[j * side + i] {
                    continue;
                }
                let (x0, y0, x1, y1) = (i.saturating_sub(half), j.saturating_sub(half), (i + half + 1).min(side), (j + half + 1).min(side));
                let c = boxed(&cnt, x0, y0, x1, y1);
                anom[j * side + i] = h[j * side + i] - boxed(&sum, x0, y0, x1, y1) / c.max(1.0);
            }
        }
        for j in 0..side {
            for i in 0..side {
                if mask[j * side + i] {
                    var_sum.0 += anom[j * side + i] * anom[j * side + i];
                    var_sum.1 += 1.0;
                }
            }
        }
        for (dir, (dx, dy)) in [(1i64, 0i64), (0, 1), (1, 1), (1, -1)].into_iter().enumerate() {
            for lag in 0..=max_lag {
                let (ox, oy) = (dx * lag as i64, dy * lag as i64);
                let (mut s, mut w) = (0.0f64, 0.0f64);
                for j in 0..side as i64 {
                    let j2 = j + oy;
                    if j2 < 0 || j2 >= side as i64 {
                        continue;
                    }
                    for i in 0..side as i64 {
                        let i2 = i + ox;
                        if i2 < 0 || i2 >= side as i64 {
                            continue;
                        }
                        let (p, q) = ((j as usize) * side + i as usize, (j2 as usize) * side + i2 as usize);
                        if mask[p] && mask[q] {
                            s += anom[p] * anom[q];
                            w += 1.0;
                        }
                    }
                }
                acc[lag][dir] += s;
                wgt[lag][dir] += w;
            }
        }
        eprintln!("face {face} done ({:.0} s)", t0.elapsed().as_secs_f64());
    }
    let var = var_sum.0 / var_sum.1.max(1.0);
    println!(
        "seed {seed}, res {res} ({cell_km:.2} km a cell at a face centre), belt cells (B >= {min_h} m) {belt_cells} of {land_cells} land cells in the interior of the faces, anomaly std {:.1} m, synthetic {synthetic} m",
        var.sqrt()
    );
    let mut rows: Vec<(f64, f64)> = Vec::new();
    for lag in 0..=max_lag {
        // the lag in km along the axes; the diagonals are sqrt 2 longer: averaged on the axes' km only the x and y directions
        let r: f64 = (0..2).map(|d| if wgt[lag][d] > 0.0 { acc[lag][d] / wgt[lag][d] / var } else { 0.0 }).sum::<f64>() / 2.0;
        rows.push((lag as f64 * cell_km, r));
    }
    let band = |a: f64, b: f64| {
        let v: Vec<f64> = rows.iter().filter(|(k, _)| *k >= a && *k <= b).map(|(_, r)| *r).collect();
        (v.iter().sum::<f64>() / v.len().max(1) as f64, v.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    };
    let (mid_mean, mid_max) = band(260.0, 340.0);
    let (lo_mean, _) = band(150.0, 230.0);
    let (hi_mean, _) = band(370.0, 450.0);
    println!("autocorrelation of the belt anomaly (x and y lags): 0 km 1.000; 100 km {:.3}; 200 km {:.3}; 300 km {:.3}; 400 km {:.3}; 500 km {:.3}; 600 km {:.3}", at(&rows, 100.0), at(&rows, 200.0), at(&rows, 300.0), at(&rows, 400.0), at(&rows, 500.0), at(&rows, 600.0));
    println!(
        "the 300 km bump: mean over 260-340 km {mid_mean:.3} (max {mid_max:.3}) against the neighbours' mean {:.3} (150-230 km {lo_mean:.3}, 370-450 km {hi_mean:.3}): bump {:+.3}",
        0.5 * (lo_mean + hi_mean),
        mid_mean - 0.5 * (lo_mean + hi_mean)
    );
    if let Some(path) = get("--csv") {
        let text: String = rows.iter().map(|(k, r)| format!("{k:.2},{r:.5}\n")).collect();
        std::fs::write(path, format!("km,autocorrelation\n{text}")).expect("csv");
    }
}

fn at(rows: &[(f64, f64)], km: f64) -> f64 {
    rows.iter().min_by(|a, b| (a.0 - km).abs().total_cmp(&(b.0 - km).abs())).map_or(f64::NAN, |r| r.1)
}
