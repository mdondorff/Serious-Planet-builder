//! TEST-181 / S-Erosion-4 E1: the basin reads of a window dump (`window_dump`'s `s0.f32`) over the land of the box (the dump's window less its margin), and, with `--main DIR`, the deepened-basin check against another dump.
//! Usage: `basin_read DIR [--file s0.f32] [--margin-cells 1600] [--main DIR2] [--limit 500]`. `DIR/window.txt` names the L window (`L window 8160 x 8160`); the grid is little-endian f32, row-major; land is a height above 0 m.
use planet_cache::basin_reads::{basin_reads, deepened_basins, BasinBox};

fn load(dir: &str, file: &str) -> (Vec<f64>, usize, usize) {
    let text = std::fs::read_to_string(format!("{dir}/window.txt")).expect("window.txt");
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = words.windows(2).position(|w| w == ["L", "window"]).expect("`L window` in window.txt");
    let (w, h): (usize, usize) = (words[at + 2].parse().expect("width"), words[at + 4].parse().expect("height"));
    let bytes = std::fs::read(format!("{dir}/{file}")).expect("the dump");
    assert_eq!(bytes.len(), w * h * 4, "{file} is {w} x {h} f32");
    let z = bytes.as_chunks::<4>().0.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect();
    (z, w, h)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().expect("DIR");
    let (mut file, mut margin, mut main_dir, mut limit) = ("s0.f32".to_string(), 1600usize, None, 500.0f64);
    let mut margin_given = false;
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--file" => file = it.next().expect("a file name").clone(),
            "--margin-cells" => {
                margin = it.next().expect("a number").parse().expect("a number");
                margin_given = true;
            }
            "--main" => main_dir = Some(it.next().expect("a folder").clone()),
            "--limit" => limit = it.next().expect("a number").parse().expect("a number"),
            other => panic!("unknown argument {other}"),
        }
    }
    let (z, w, h) = load(dir, &file);
        // SPIKE-148: a `bl_dump` window.txt names the region's box in the dump (`box (bx0, by0, bx1, by1)`, half open): read it when it is there and no margin was given
    let text = std::fs::read_to_string(format!("{dir}/window.txt")).expect("window.txt");
    let boxed = text.find("box (").and_then(|at| {
        let rest = &text[at + 5..];
        let v: Vec<usize> = rest[..rest.find(')')?].split(',').filter_map(|t| t.trim().parse().ok()).collect();
        (v.len() == 4).then(|| BasinBox { x0: v[0], y0: v[1], x1: v[2], y1: v[3] })
    });
    let b = match (boxed, margin_given) {
        (Some(b), false) => b,
        _ => BasinBox::inside(w, h, margin),
    };
    let r = basin_reads(&z, w, h, b);
    println!(
        "{dir} {file}: {w} x {h}, margin {margin}, land {}: basins {}, land in basins {:.2} %, mean fill depth {:.2} m, deeper than 500 m: {} basins on {:.2} % of land, deepest {:.0} m",
        r.land_cells,
        r.basins,
        100.0 * r.basin_share,
        r.mean_fill_depth,
        r.deep_basins,
        100.0 * r.deep_share,
        r.deepest
    );
    if let Some(m) = main_dir {
        let (zm, wm, hm) = load(&m, &file);
        assert!(wm == w && hm == h, "the two dumps have one window");
        let d = deepened_basins(&z, &zm, w, h, b, limit);
        println!("  against {m}: basins deeper than main's by more than {limit} m: {}, worst excess {:.1} m", d.basins, d.worst_excess);
    }
}
