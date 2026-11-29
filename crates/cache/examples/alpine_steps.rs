//! SPIKE (S-Erosion-1 E3 compare): a crop store with the stages base, S0 and final of the alpine box, for `cargo xtask look-sheet RUN --steps`.
//! The R1h window dump (`window_dump r1h`: `base.f32`, `s0.f32`, 8,160 x 8,160 L cells, origin (62848, 4480)) gives base and S0; the alpine commit's stored ground B + L
//! (`commit_ground`: 3,072 x 3,072 L cells, origin (66816, 5376)) is laid over S0 as `final`. Crops are given as `name:x:y` window cells (128 cells a side).
//! Usage: `alpine_steps DUMP_DIR GROUND.f32 OUT_DIR LABEL name:x:y [name:x:y ...]`
use std::path::Path;

use planet_cache::look_sheet::{Crop, CropWriter};

const N: usize = 8160;
const BOX: usize = 3072;
const BOX_X: usize = 66816 - 62848;
const BOX_Y: usize = 5376 - 4480;

fn read(p: &Path, n: usize) -> Vec<f32> {
    let b = std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    assert_eq!(b.len(), n * 4, "{}: {} bytes", p.display(), b.len());
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (dump, ground, out, label) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]), a[3].clone());
    let crops: Vec<Crop> = a[4..]
        .iter()
        .map(|s| {
            let p: Vec<&str> = s.split(':').collect();
            Crop { name: p[0].to_string(), x: p[1].parse().unwrap(), y: p[2].parse().unwrap(), size: 128 }
        })
        .collect();
    let base = read(&dump.join("base.f32"), N * N);
    let s0 = read(&dump.join("s0.f32"), N * N);
    let g = read(ground, BOX * BOX);
    let mut fin = s0.clone();
    for y in 0..BOX {
        for x in 0..BOX {
            fin[(BOX_Y + y) * N + BOX_X + x] = g[y * BOX + x];
        }
    }
    std::fs::create_dir_all(out).unwrap();
    let mut w = CropWriter::new(out, N, N, 8, &crops).expect("the crop store");
    w.stage("base", "base", &base).unwrap();
    w.stage("s0", "S0", &s0).unwrap();
    w.stage("final", "final", &fin).unwrap();
    // the window line: the regional solve window of R1h (origin 62848, 4480)
    let chain = format!("stage-chain 1\nwindow 62848 4480 {N} {N}\ncoarse 8\ncell_m 101.8\nsea_m 0\nlabel {label}\n");
    w.manifest(&chain).unwrap();
    println!("alpine_steps {label}: {} crops, stages base s0 final", crops.len());
}
