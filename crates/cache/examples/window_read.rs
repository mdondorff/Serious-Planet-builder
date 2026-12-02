//! TEST-182 / S-Erosion-5 E1: the reads of a B + L window dump (`bl_dump`'s `final.f32`, or any `window_dump` grid) over the land of its box: X8 by sign (TEST-177, TEST-179, TEST-181), the floor sharpness (TEST-182), the 10 km, 2 km and 1 km
//! relief p50 and p95 in floats (every 7th land cell of the box), and with `--spot X,Y` the rib bands of a 256-cell crop centred on the global L cell (X, Y) of the dump's face.
//! Usage: `window_read DIR [--file final.f32] [--margin-cells N] [--spot X,Y]`. `DIR/window.txt` names `L window W x H`, `origin (x0, y0)` (the dump's corner in global L cells) and, from `bl_dump`, `box (bx0, by0, bx1, by1)`
//! (the region in cells of the dump, half open); without a box the grid less `--margin-cells` (default 1600) is read. Land is a height above 0 m. The grid is little-endian f32, row-major.
use planet_cache::metric_calibration::{floor_sharpness_at, lattice_excess_at, lattice_excess_concave_at, lattice_excess_convex_at};
use planet_cache::window_reads::{
    axis_share, band_rms, crop_centred, direction_shares, lattice_share, percentile, relief_percentiles, square_cells, ReadBox,
};

fn numbers(text: &str, key: &str) -> Option<Vec<usize>> {
    let at = text.find(key)? + key.len();
    let rest = &text[at..];
    let open = rest.find('(')?;
    let close = rest[open..].find(')')? + open;
    rest[open + 1..close].split(',').map(|v| v.trim().parse().ok()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().expect("DIR");
    let (mut file, mut margin, mut spot) = ("final.f32".to_string(), 1600usize, None);
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--file" => file = it.next().expect("a file name").clone(),
            "--margin-cells" => margin = it.next().expect("a number").parse().expect("a number"),
            "--spot" => {
                let v: Vec<usize> = it.next().expect("X,Y").split(',').map(|s| s.parse().expect("a number")).collect();
                spot = Some((v[0], v[1]));
            }
            other => panic!("unknown argument {other}"),
        }
    }
    let text = std::fs::read_to_string(format!("{dir}/window.txt")).expect("window.txt");
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = words.windows(2).position(|w| w == ["L", "window"]).expect("`L window` in window.txt");
    let (w, h): (usize, usize) = (words[at + 2].parse().expect("width"), words[at + 4].parse().expect("height"));
    let bytes = std::fs::read(format!("{dir}/{file}")).expect("the dump");
    assert_eq!(bytes.len(), w * h * 4, "{file} is {w} x {h} f32");
    let z: Vec<f64> = bytes.as_chunks::<4>().0.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect();
    // `box (bx0, by0, bx1, by1)`: the order of the file is x0, y0, x1, y1
    let b = match numbers(&text, "box") {
        Some(v) if v.len() == 4 => ReadBox { x0: v[0], y0: v[1], x1: v[2], y1: v[3] },
        _ => {
            assert!(2 * margin < w && 2 * margin < h, "the margin of {margin} cells leaves no box in {w} x {h}");
            ReadBox { x0: margin, x1: w - margin, y0: margin, y1: h - margin }
        }
    };
    let origin = numbers(&text, "origin").filter(|v| v.len() == 2).map_or((0, 0), |v| (v[0], v[1]));
    let mask: Vec<bool> =
        (0..w * h).map(|k| (k % w) >= b.x0 && (k % w) < b.x1 && (k / w) >= b.y0 && (k / w) < b.y1 && z[k] > 0.0).collect();
    let land = mask.iter().filter(|&&m| m).count();
    println!("{dir} {file}: {w} x {h}, origin {origin:?}, box ({}, {}) to ({}, {}), land cells {land}", b.x0, b.y0, b.x1, b.y1);
    println!(
        "  X8 {:.4}, X8 convex {:.4}, X8 concave {:.4}",
        lattice_excess_at(&z, w, h, &mask, 8),
        lattice_excess_convex_at(&z, w, h, &mask, 8),
        lattice_excess_concave_at(&z, w, h, &mask, 8)
    );
    println!("  floor sharpness (median S over the box's floor cells, TEST-182): {:.3} m", floor_sharpness_at(&z, w, h, &mask));
    for km in [10.0, 2.0, 1.0] {
        let r = relief_percentiles(&z, w, h, b, square_cells(km), 7);
        println!("  {km} km relief ({} cells): p50 {:.3} m, p95 {:.3} m ({} samples)", r.k, r.p50, r.p95, r.samples);
    }
    // the dominant grid axis' share of the fine band over the box's 256-cell crops that lie wholly on land (non-overlapping, row-major from the box's corner)
    let (mut shares, mut lattice): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    let mut y = b.y0;
    while y + 256 <= b.y1 {
        let mut x = b.x0;
        while x + 256 <= b.x1 {
            let crop: Vec<f64> = (0..256 * 256).map(|k| z[(y + k / 256) * w + x + k % 256]).collect();
            if crop.iter().all(|&v| v.is_finite() && v > 0.0) {
                shares.push(axis_share(&crop, 256, 2.5, 6.5));
                lattice.push(lattice_share(&crop, 256, 2.5, 6.5));
            }
            x += 256;
        }
        y += 256;
    }
    if shares.is_empty() {
        println!("  fine band axis share over the box's land crops: none");
    } else {
        shares.sort_by(f64::total_cmp);
        lattice.sort_by(f64::total_cmp);
        println!(
            "  fine band axis share (dominant grid axis, within 20 degrees) over {} land crops of 256 cells: median {:.3}, p10 {:.3}, p90 {:.3}",
            shares.len(),
            percentile(&shares, 50.0),
            percentile(&shares, 10.0),
            percentile(&shares, 90.0)
        );
        println!(
            "  fine band lattice-direction share (axes and diagonals) over the same crops: median {:.3}, p10 {:.3}, p90 {:.3}",
            percentile(&lattice, 50.0),
            percentile(&lattice, 10.0),
            percentile(&lattice, 90.0)
        );
    }
    if let Some((sx, sy)) = spot {
        let crop = sx.checked_sub(origin.0).zip(sy.checked_sub(origin.1)).and_then(|(cx, cy)| crop_centred(&z, w, h, cx, cy, 256));
        match crop {
            Some(c) => {
                let angles = [0.0, 22.5, 40.0, 45.0, 67.5, 90.0, 112.5, 135.0, 157.5];
                let sh = direction_shares(&c, 256, 2.5, 6.5, &angles, 20.0);
                let list: Vec<String> = angles.iter().zip(&sh).map(|(a, s)| format!("{a}: {s:.3}")).collect();
                println!("  fine band direction share at ({sx}, {sy}) (rib angle in the grid frame, 0 = along +x, y down; within 20 degrees; isotropic 0.222): dominant grid axis {:.3}, lattice directions (axes and diagonals) {:.3}; {}", axis_share(&c, 256, 2.5, 6.5), lattice_share(&c, 256, 2.5, 6.5), list.join(", "));
                println!(

                "  rib bands at ({sx}, {sy}) over 256 x 256: fine 2.5-6.5 cells (250-660 m) {:.3} m, mid 6.5-11 {:.3} m, coarse 11-30 {:.3} m",
                band_rms(&c, 256, 2.5, 6.5),
                band_rms(&c, 256, 6.5, 11.0),
                band_rms(&c, 256, 11.0, 30.0)
                );
            }
            None => println!("  rib bands: the 256-cell crop at ({sx}, {sy}) leaves the dump"),
        }
    }
}
