//! S-Erosion-6 E2: the fit of the learned directional read (RAISR) on USGS 3DEP 1 m tiles, with CON-27 provenance. CPU only, read only. `raisr_fit inspect FILE...` reads tiles and prints what they hold.
use std::path::PathBuf;
use std::time::Instant;

use planet_testkit::dem3dep;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("inspect") => {
            for f in &args[1..] {
                let t0 = Instant::now();
                let dem = dem3dep::read(&PathBuf::from(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
                let (mut lo, mut hi, mut sum, mut n, mut nodata) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64, 0u64, 0u64);
                for &v in &dem.data {
                    if v.is_nan() {
                        nodata += 1;
                    } else {
                        lo = lo.min(f64::from(v));
                        hi = hi.max(f64::from(v));
                        sum += f64::from(v);
                        n += 1;
                    }
                }
                // the mean absolute step to the east neighbour, a smoothness check of the decode (a wrong decode is noise)
                let (mut step, mut m) = (0.0f64, 0u64);
                for r in (0..dem.height).step_by(7) {
                    for c in 0..dem.width - 1 {
                        let (a, b) = (dem.data[r * dem.width + c], dem.data[r * dem.width + c + 1]);
                        if !a.is_nan() && !b.is_nan() {
                            step += f64::from((a - b).abs());
                            m += 1;
                        }
                    }
                }
                println!(
                    "{f}: {}x{} px of {} m, origin {:?}, {nodata} no-data, heights {lo:.1} to {hi:.1} m (mean {:.1}), mean east step {:.3} m, decoded in {:.1} s",
                    dem.width,
                    dem.height,
                    dem.pixel_m,
                    dem.origin,
                    sum / n.max(1) as f64,
                    step / m.max(1) as f64,
                    t0.elapsed().as_secs_f64()
                );
            }
        }
        _ => eprintln!("usage: raisr_fit inspect FILE..."),
    }
}
