//! SPIKE-145 (E4 review): a crop store with the stages base and S0 of a window dump (`window_dump`: `base.f32`, `s0.f32`, `window.txt`) at named places, for `cargo xtask look-sheet STORE --steps`.
//! Usage: `place_crops DUMP_DIR OUT_DIR LABEL name:x:y [name:x:y ...]`, x and y window cells (128 cells a side).
use std::path::Path;

use planet_cache::look_sheet::{Crop, CropWriter};

fn read(p: &Path, n: usize) -> Vec<f32> {
    let b = std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    assert_eq!(b.len(), n * 4, "{}: {} bytes", p.display(), b.len());
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (dump, out, label) = (Path::new(&a[0]), Path::new(&a[1]), a[2].clone());
    let crops: Vec<Crop> = a[3..]
        .iter()
        .map(|s| {
            let p: Vec<&str> = s.split(':').collect();
            Crop { name: p[0].to_string(), x: p[1].parse().unwrap(), y: p[2].parse().unwrap(), size: 128 }
        })
        .collect();
    let window = std::fs::read_to_string(dump.join("window.txt")).expect("window.txt");
    let at = window.find("origin (").expect("the window's origin") + 8;
    let origin: Vec<i64> = window[at..].split(')').next().unwrap().split(',').map(|v| v.trim().parse().unwrap()).collect();
    const N: usize = 8160;
    let base = read(&dump.join("base.f32"), N * N);
    let s0 = read(&dump.join("s0.f32"), N * N);
    std::fs::create_dir_all(out).unwrap();
    let mut w = CropWriter::new(out, N, N, 8, &crops).expect("the crop store");
    w.stage("base", "base", &base).unwrap();
    w.stage("s0", "S0", &s0).unwrap();
    let chain = format!("stage-chain 1\nwindow {} {} {N} {N}\ncoarse 8\ncell_m 101.8\nsea_m 0\nlabel {label}\n", origin[0], origin[1]);
    w.manifest(&chain).unwrap();
    println!("place_crops {label}: {} crops, stages base s0", crops.len());
}
