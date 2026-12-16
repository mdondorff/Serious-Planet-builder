//! SPIKE-166: hillshades of the stamp exemplars of one family for tuning (spike/local-relief, never merged).
//! `cargo run --release -p planet-generators --example exemplars -- KIND OUT.png [tilt relief k_sp diffusion talus steps mfd_p]`

use planet_generators::local_relief::{make_exemplar_with, ExParams, EXEMPLARS_PER_KIND, EXEMPLAR_N};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let kind: u32 = a[0].parse().unwrap();
    let out = &a[1];
    let mut ep = ExParams::of(kind);
    let f = |i: usize| a.get(i).and_then(|s| s.parse::<f64>().ok());
    if let Some(v) = f(2) {
        ep.tilt = v;
    }
    if let Some(v) = f(3) {
        ep.relief_m = v;
    }
    if let Some(v) = f(4) {
        ep.k_sp = v;
    }
    if let Some(v) = f(5) {
        ep.diffusion = v;
    }
    if let Some(v) = f(6) {
        ep.talus = v;
    }
    if let Some(v) = f(7) {
        ep.steps = v as usize;
    }
    if let Some(v) = f(8) {
        ep.mfd_p = v;
    }
    eprintln!("{ep:?}");
    let n = EXEMPLAR_N;
    let k = EXEMPLARS_PER_KIND;
    let mut img = vec![0u8; n * k * n];
    let t = std::time::Instant::now();
    for e in 0..k {
        let ex = make_exemplar_with(14, kind, e, &ep);
        // light from the north-west, the exemplar at 4 m RMS over 2 m texels
        for y in 0..n {
            for x in 0..n {
                let at = |a: usize, b: usize| 4.0 * f64::from(ex.h[b.min(n - 1) * n + a.min(n - 1)]);
                let dx = (at(x + 1, y) - at(x.saturating_sub(1), y)) / 4.0;
                let dy = (at(x, y + 1) - at(x, y.saturating_sub(1))) / 4.0;
                let l = libm::sqrt(dx * dx + dy * dy + 1.0);
                let c = ((-dx * -0.6 + -dy * -0.6 + 0.53) / l).clamp(0.0, 1.0);
                img[y * n * k + e * n + x] = (30.0 + 225.0 * c) as u8;
            }
        }
    }
    eprintln!("{:.1} s", t.elapsed().as_secs_f64());
    let file = std::fs::File::create(out).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), (n * k) as u32, n as u32);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&img).unwrap();
}
