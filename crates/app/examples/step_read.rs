//! S-Erosion-6 D1 bar 7 (reported only, no calibration): the 102 m lattice peak of the decoded slope spectrum on a bench commit, under the process's `PLANET_SPIKE_O3_*` levers.
//! `cargo run --release -p planet --example step_read -- COMMIT_DIR [--seed 14] [--threads 8]` prints, per window, the peak and its ratio; one process reads one variant (the levers are read once).
//!
//! A window is 256 x 256 samples at 8 samples a local cell (12.7 m: Nyquist 25 m), 32 cells a side, so the lattice's frequency (one cycle a cell) is the integer bin 32 and its second harmonic bin 64. The
//! slope is the central difference of the decoded heights (both components, metres of height a metre); each component is Hann-windowed and transformed at the bins read (separably, only the bins needed);
//! `P(kx, ky) = |Gx|^2 + |Gy|^2`. The lattice peak is the largest `P` in a 3 x 3 neighbourhood of the four bins `(+-32, 0)` and `(0, +-32)`, the background the median `P` of the bins of the annulus
//! 24 to 40 away from the axes (beyond 3 bins of an axis) and the ratio their quotient (1: no peak); the harmonic likewise at 64 with the annulus 56 to 72. A window with more than 10 % sea (a height
//! at or under 0) is read as `sea` and not counted: a coast's step dominates its spectrum.
use std::path::PathBuf;

use planet::worldfield::WorldTerrain;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_world_def::WorldDefinition;

const N: usize = 256;
const PER_CELL: f64 = 8.0;

fn dir_of(face: Face, n: usize, x: f64, y: f64) -> Vec3 {
    face_to_direction(&TangentWarp, face, 2.0 * x / n as f64 - 1.0, 2.0 * y / n as f64 - 1.0)
}

/// The Hann-windowed DFT of a `N x N` field at the bins `(kx, ky)` of `kmin..=kmax` (both axes): `out[(ky - kmin) * span + (kx - kmin)]` as `(re, im)`.
fn dft_bins(f: &[f64], kmin: i64, kmax: i64) -> Vec<(f64, f64)> {
    let span = (kmax - kmin + 1) as usize;
    let hann: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * libm::cos(2.0 * core::f64::consts::PI * (i as f64 + 0.5) / N as f64)).collect();
    let (cos, sin): (Vec<f64>, Vec<f64>) = (0..N * span)
        .map(|q| {
            let (i, k) = (q % N, kmin + (q / N) as i64);
            let a = -2.0 * core::f64::consts::PI * (k * i as i64 % N as i64) as f64 / N as f64;
            (libm::cos(a), libm::sin(a))
        })
        .unzip();
    // rows: R[y][kx]
    let mut rows = vec![(0.0f64, 0.0f64); N * span];
    for y in 0..N {
        for kx in 0..span {
            let (mut re, mut im) = (0.0, 0.0);
            for x in 0..N {
                let v = f[y * N + x] * hann[x];
                re += v * cos[kx * N + x];
                im += v * sin[kx * N + x];
            }
            rows[y * span + kx] = (re, im);
        }
    }
    let mut out = vec![(0.0f64, 0.0f64); span * span];
    for ky in 0..span {
        for kx in 0..span {
            let (mut re, mut im) = (0.0, 0.0);
            for y in 0..N {
                let (rr, ri) = rows[y * span + kx];
                let (c, s) = (cos[ky * N + y] * hann[y], sin[ky * N + y] * hann[y]);
                re += rr * c - ri * s;
                im += rr * s + ri * c;
            }
            out[ky * span + kx] = (re, im);
        }
    }
    out
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() {
        f64::NAN
    } else {
        v[v.len() / 2]
    }
}

/// `(peak, background, ratio)` of the lattice line at bin `k0` (the annulus `k0 - 8 ..= k0 + 8`).
fn peak_ratio(p: &dyn Fn(i64, i64) -> f64, k0: i64) -> (f64, f64, f64) {
    let near = |kx: i64, ky: i64| {
        (-1..=1i64).flat_map(|a| (-1..=1i64).map(move |b| (a, b))).map(|(a, b)| p(kx + a, ky + b)).fold(0.0f64, f64::max)
    };
    let peak = near(k0, 0).max(near(-k0, 0)).max(near(0, k0)).max(near(0, -k0));
    let mut bg = Vec::new();
    for ky in -(k0 + 8)..=k0 + 8 {
        for kx in -(k0 + 8)..=k0 + 8 {
            let r = libm::sqrt((kx * kx + ky * ky) as f64);
            if r >= (k0 - 8) as f64 && r <= (k0 + 8) as f64 && kx.abs() > 3 && ky.abs() > 3 {
                bg.push(p(kx, ky));
            }
        }
    }
    let b = median(bg);
    (peak, b, peak / b)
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
    let world = WorldTerrain::open_commit_in_memory(def, &commit_dir, threads).expect("the commit opens in memory");
    let field = world.field().expect("the height field");
    let (cx, cy) = ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0);
    let q = (x1 - x0) as f64 / 4.0;
    let windows: Vec<(String, f64, f64)> = vec![
        ("centre".into(), cx, cy),
        ("nw".into(), cx - q, cy - q),
        ("ne".into(), cx + q, cy - q),
        ("sw".into(), cx - q, cy + q),
        ("se".into(), cx + q, cy + q),
    ];
    let cell_m = spec.radius_m * core::f64::consts::FRAC_PI_2 / n as f64;
    let dx = cell_m / PER_CELL;
    let sw: Vec<String> = std::env::vars().filter(|(k, _)| k.starts_with("PLANET_SPIKE")).map(|(k, v)| format!("{k}={v}")).collect();
    println!("variant {}", if sw.is_empty() { "main".to_string() } else { sw.join(" ") });
    let half = N as f64 / PER_CELL / 2.0;
    let (mut ratios1, mut ratios2) = (Vec::new(), Vec::new());
    for (name, wx, wy) in &windows {
        let dirs: Vec<Vec3> = (0..N * N)
            .map(|k| {
                dir_of(
                    face,
                    n,
                    wx - half + (k % N) as f64 / PER_CELL + 0.5 / PER_CELL,
                    wy - half + (k / N) as f64 / PER_CELL + 0.5 / PER_CELL,
                )
            })
            .collect();
        let h = field.heights_threaded_until(&dirs, &|| false, &threads);
        let sea = h.iter().filter(|&&v| v <= 0.0).count() as f64 / h.len() as f64;
        if sea > 0.10 || h.iter().any(|v| !v.is_finite()) {
            println!("window {name} at cell ({wx:.0}, {wy:.0}): sea {:.0} %, not read", sea * 100.0);
            continue;
        }
        let (mut gx, mut gy) = (vec![0.0f64; N * N], vec![0.0f64; N * N]);
        for y in 1..N - 1 {
            for x in 1..N - 1 {
                gx[y * N + x] = (h[y * N + x + 1] - h[y * N + x - 1]) / (2.0 * dx);
                gy[y * N + x] = (h[(y + 1) * N + x] - h[(y - 1) * N + x]) / (2.0 * dx);
            }
        }
        let kmax = 73i64;
        let (fx, fy) = (dft_bins(&gx, -kmax, kmax), dft_bins(&gy, -kmax, kmax));
        let span = (2 * kmax + 1) as usize;
        let p = |kx: i64, ky: i64| -> f64 {
            let at = (ky + kmax) as usize * span + (kx + kmax) as usize;
            fx[at].0 * fx[at].0 + fx[at].1 * fx[at].1 + fy[at].0 * fy[at].0 + fy[at].1 * fy[at].1
        };
        let (p1, b1, r1) = peak_ratio(&p, 32);
        let (p2, b2, r2) = peak_ratio(&p, 64);
        let rms_slope = libm::sqrt(gx.iter().zip(&gy).map(|(a, b)| a * a + b * b).sum::<f64>() / (N * N) as f64);
        println!("window {name} at cell ({wx:.0}, {wy:.0}): rms slope {rms_slope:.3}; 102 m peak {p1:.3e} over background {b1:.3e}: ratio {r1:.2}; 51 m harmonic {p2:.3e} over {b2:.3e}: ratio {r2:.2}");
        ratios1.push(r1);
        ratios2.push(r2);
    }
    println!("summary: windows read {}, median ratio at 102 m {:.2}, at 51 m {:.2}", ratios1.len(), median(ratios1), median(ratios2));
}
