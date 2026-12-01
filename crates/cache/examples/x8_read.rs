//! TEST-179 / S-Erosion-3 E2: reads X8, X8 convex and X8 concave (TEST-181) of a window dump (`window_dump`'s `s0.f32`, or `base.f32`) over the land cells of the box (the dump's window less its margin),
//! the sanity read of a gate window (a measure, not a gate: the gate's own rules are in the sprint file).
//! Usage: `x8_read DIR [--file s0.f32] [--margin-cells 1600]`. `DIR/window.txt` names the L window (`L window 8160 x 8160`); the grid is little-endian f32, row-major;
//! land is a height above 0 m; the phases are local (the origin of a dump is a multiple of 8).
use planet_cache::metric_calibration::{lattice_excess_at, lattice_excess_concave_at, lattice_excess_convex_at};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().expect("DIR");
    let mut file = "s0.f32".to_string();
    let mut margin = 1600usize;
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--file" => file = it.next().expect("a file name").clone(),
            "--margin-cells" => margin = it.next().expect("a number").parse().expect("a number"),
            other => panic!("unknown argument {other}"),
        }
    }
    let text = std::fs::read_to_string(format!("{dir}/window.txt")).expect("window.txt");
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = words.windows(2).position(|w| w == ["L", "window"]).expect("`L window` in window.txt");
    let (w, h): (usize, usize) = (words[at + 2].parse().expect("width"), words[at + 4].parse().expect("height"));
    assert!(2 * margin < w && 2 * margin < h, "the margin leaves a box");
    let bytes = std::fs::read(format!("{dir}/{file}")).expect("the dump");
    assert_eq!(bytes.len(), w * h * 4, "{file} is {w} x {h} f32");
    let z: Vec<f64> = bytes.as_chunks::<4>().0.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect();
    let mask: Vec<bool> = (0..w * h)
        .map(|k| {
            let (x, y) = (k % w, k / w);
            x >= margin && y >= margin && x < w - margin && y < h - margin && z[k] > 0.0
        })
        .collect();
    let land = mask.iter().filter(|&&m| m).count();
    println!(
        "{dir} {file}: {w} x {h}, margin {margin}, land cells {land}: X8 {:.4}, X8 convex {:.4}, X8 concave {:.4}",
        lattice_excess_at(&z, w, h, &mask, 8),
        lattice_excess_convex_at(&z, w, h, &mask, 8),
        lattice_excess_concave_at(&z, w, h, &mask, 8)
    );
}
