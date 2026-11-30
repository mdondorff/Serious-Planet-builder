//! SPIKE-145: the registered X8 (TEST-177, `planet_cache::metric_calibration::lattice_excess_at`, period 8) on a window dump's S0: the counted box (L cells 1600..6560 a side of the 8,160-cell dump) over its
//! land cells. Usage: `x8_check DUMP_DIR [LABEL]`; prints X8 and the number of cells the mask holds.
use planet_cache::metric_calibration::{lattice_excess_at, lattice_excess_convex_at};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = &a[0];
    let label = a.get(1).cloned().unwrap_or_else(|| dir.clone());
    const N: usize = 8160;
    let (lo, hi) = (1600usize, 6560usize);
    let raw = std::fs::read(format!("{dir}/s0.f32")).expect("s0.f32");
    assert_eq!(raw.len(), N * N * 4);
    let w = hi - lo;
    let mut z = Vec::with_capacity(w * w);
    for y in lo..hi {
        for x in lo..hi {
            let k = (y * N + x) * 4;
            z.push(f64::from(f32::from_le_bytes([raw[k], raw[k + 1], raw[k + 2], raw[k + 3]])));
        }
    }
    let mask: Vec<bool> = z.iter().map(|&v| v > 0.0).collect();
    let n = mask.iter().filter(|&&m| m).count();
    println!(
        "{label}: X8 {:.4} X8 convex {:.4} over {n} land cells of the {w} x {w} box (the registered lattice_excess_at and lattice_excess_convex_at, period 8)",
        lattice_excess_at(&z, w, w, &mask, 8),
        lattice_excess_convex_at(&z, w, w, &mask, 8)
    );
}
