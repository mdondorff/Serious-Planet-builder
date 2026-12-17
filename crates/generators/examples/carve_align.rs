//! E1 step 0b (spike/local-relief, never merged): the four-fold alignment the pass-1 carve (jittered D8 receivers) leaves in its change, on an
//! isotropic synthetic surface. `PLANET_SPIKE_JITTER` sets the receiver jitter amplitude (0.5 today).
//! `cargo run --release -p planet-generators --example carve_align -- [n] [steps]`

use planet_generators::bake::carve::{carve, CarveParams};
use planet_generators::bake::thermal::{thermal, ThermalParams};
use planet_generators::bake::Grid;
use planet_generators::local_relief::perlin_world;

fn main() {
    let mut a = std::env::args().skip(1);
    let n: usize = a.next().and_then(|v| v.parse().ok()).unwrap_or(768);
    let steps: usize = a.next().and_then(|v| v.parse().ok()).unwrap_or(40);
    let amp: f64 = a.next().and_then(|v| v.parse().ok()).unwrap_or(400.0);
    let mode = a.next().unwrap_or("carve".into());
    let dx = 101.8;
    let grid = Grid::new(n, n, dx);
    let c = (n as f64 - 1.0) * 0.5;
    let mut z0 = vec![0.0f64; n * n];
    for y in 0..n {
        for x in 0..n {
            let p = [x as f64 * dx, y as f64 * dx, 1234.5];
            let (mut v, mut oa, mut cell) = (0.0, 1.0, 9000.0);
            for o in 0..7 {
                v += oa * perlin_world(p, cell, o, 77 + o as u32).0;
                oa *= 0.5;
                cell *= 0.5;
            }
            let r2 = ((x as f64 - c) * (x as f64 - c) + (y as f64 - c) * (y as f64 - c)) / (c * c);
            z0[y * n + x] = amp * v + 900.0 * (1.0 - r2).max(0.0) + 5.0;
        }
    }
    let mut z = z0.clone();
    let outlet = grid.outlets(&z, 0.0);
    let p = CarveParams { steps, ..CarveParams::default() };
    let t = std::time::Instant::now();
    if mode.contains("carve") {
        let _ = carve(&grid, &mut z, &outlet, &p, None, 14);
    }
    if mode.contains("thermal") {
        let _ = thermal(&grid, &mut z, &ThermalParams::default(), 8);
    }
    let steep = {
        let mut k = 0usize;
        for y in 1..n - 1 {
            for x in 1..n - 1 {
                let gx = (z[y * n + x + 1] - z[y * n + x - 1]) / (2.0 * dx);
                let gy = (z[(y + 1) * n + x] - z[(y - 1) * n + x]) / (2.0 * dx);
                if (gx * gx + gy * gy).sqrt() > 0.27 {
                    k += 1;
                }
            }
        }
        100.0 * k as f64 / (n * n) as f64
    };
    let align = |f: &dyn Fn(usize, usize) -> f64| {
        let (mut cc, mut ss, mut ee) = (0.0, 0.0, 0.0);
        let m = n / 8;
        for y in m..n - m {
            for x in m..n - m {
                let gx = f(x + 1, y) - f(x - 1, y);
                let gy = f(x, y + 1) - f(x, y - 1);
                let e = gx * gx + gy * gy;
                if e > 0.0 {
                    let th = libm::atan2(gy, gx);
                    cc += e * libm::cos(4.0 * th);
                    ss += e * libm::sin(4.0 * th);
                    ee += e;
                }
            }
        }
        (cc / ee, ss / ee)
    };
    let a0 = align(&|x, y| z0[y * n + x]);
    let a1 = align(&|x, y| z[y * n + x]);
    let ac = align(&|x, y| z[y * n + x] - z0[y * n + x]);
    let rms: f64 = (z.iter().zip(&z0).map(|(a, b)| (a - b) * (a - b)).sum::<f64>() / (n * n) as f64).sqrt();
    println!(
        "| {mode} | {amp} | {steep:.1} | {} | {n} | {steps} | {:+.3} ({:+.3}) | {:+.3} ({:+.3}) | {:+.3} ({:+.3}) | {rms:.1} | {:.1} |",
        std::env::var("PLANET_SPIKE_JITTER").unwrap_or("0.5".into()),
        a0.0,
        a0.1,
        a1.0,
        a1.1,
        ac.0,
        ac.1,
        t.elapsed().as_secs_f64()
    );
}
