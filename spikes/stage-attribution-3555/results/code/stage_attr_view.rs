//! SPIKE (S-Erosion-3 E1, branch spike/stage-attribution-3555; throwaway, not production code): the readings of `stage_attr`'s dumps (`base.f32`, `s0.f32`, `final.f32`, `box.txt` of a folder).
//! Coordinates are absolute L cells of the face (the dump's `origin` is added back), x to the right, y down, an azimuth is clockwise from the image's top (the grid's own frame, as the SPIKE-143 sheets).
//!   `x8 DIR CX CY SIZE [SIZE...]`: the registered X8 (`lattice_excess_at`, period 8, land mask) of B, S0, B + L, and of the two stage deltas, over the square of SIZE cells centred on (CX, CY).
//!   `sheet DIR OUT.png CX CY SIZE AZ ZOOM PANELS [--d5 M] [--d7 M] [--exag K]`: PANELS a comma list of base, s0, final, d5c, d7c, d5s, d7s (shaded B, S0, B + L; colour of S0 - B and of B + L - S0, red lower and blue
//!   higher, saturating at --d5/--d7 metres; shaded relief of each delta at exaggeration K).
//!   `spec DIR CX CY SIZE [LAMBDA_LO LAMBDA_HI]`: the orientation spectrum (energy by direction of the wave vector, 15-degree bins, in the wavelength band) of the high-passed S0, B + L and the K7 delta.
//!   `diff DIRA DIRB LAYER CX CY SIZE`: the largest and RMS difference of a layer between two dumps over the square.
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

use std::path::{Path, PathBuf};

use planet_cache::metric_calibration::lattice_excess_at;

const CELL_M: f64 = 101.802;

struct Dump {
    face: u8,
    w: usize,
    h: usize,
    x0: i64,
    y0: i64,
    base: Vec<f32>,
    s0: Vec<f32>,
    fin: Vec<f32>,
}

fn read_f32(p: &Path) -> Vec<f32> {
    std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn load(dir: &str) -> Dump {
    let d = PathBuf::from(dir);
    let txt = std::fs::read_to_string(d.join("box.txt")).expect("box.txt");
    // "face 1 tiles [..] origin (X, Y) size W x H ..."
    let num = |key: &str| -> Vec<i64> {
        let i = txt.find(key).unwrap_or_else(|| panic!("{key} in box.txt"));
        txt[i + key.len()..].split(|c: char| !(c.is_ascii_digit() || c == '-')).filter(|s| !s.is_empty()).take(2).map(|s| s.parse().unwrap()).collect()
    };
    let o = num("origin (");
    let s = num("size ");
    let (w, h) = (s[0] as usize, s[1] as usize);
    let base = read_f32(&d.join("base.f32"));
    assert_eq!(base.len(), w * h, "the dump's size");
    Dump { face: num("face ")[0] as u8, w, h, x0: o[0], y0: o[1], base, s0: read_f32(&d.join("s0.f32")), fin: read_f32(&d.join("final.f32")) }
}

impl Dump {
    /// The square's box coordinates (x, y, size), clipped to the dump (refused when it does not fit).
    fn square(&self, cx: i64, cy: i64, size: usize) -> (usize, usize) {
        let (x, y) = (cx - self.x0 - (size / 2) as i64, cy - self.y0 - (size / 2) as i64);
        assert!(x >= 0 && y >= 0 && x as usize + size <= self.w && y as usize + size <= self.h, "the square {size} at ({cx}, {cy}) is not inside the dump");
        (x as usize, y as usize)
    }
    fn layer(&self, name: &str) -> Vec<f32> {
        match name {
            "base" => self.base.clone(),
            "s0" => self.s0.clone(),
            "final" => self.fin.clone(),
            "d5" => self.s0.iter().zip(&self.base).map(|(a, b)| a - b).collect(),
            "d7" => self.fin.iter().zip(&self.s0).map(|(a, b)| a - b).collect(),
            _ => panic!("layer {name}: base, s0, final, d5, d7"),
        }
    }
}

fn crop(z: &[f32], w: usize, x: usize, y: usize, size: usize) -> Vec<f64> {
    (0..size).flat_map(|j| (0..size).map(move |i| f64::from(z[(y + j) * w + x + i]))).collect()
}

/// The metres east and north of one L cell step along +x and along +y at an L cell: ((ex, nx), (ey, ny)).
fn jacobian(face: u8, x: f64, y: f64) -> ((f64, f64), (f64, f64)) {
    let n = 98304.0;
    let dir = |x: f64, y: f64| planet_core::cube::face_to_direction(&planet_core::TangentWarp, planet_core::Face(face), 2.0 * (x + 0.5) / n - 1.0, 2.0 * (y + 0.5) / n - 1.0);
    let c = dir(x, y);
    let e = (-c.y, c.x, 0.0);
    let el = (e.0 * e.0 + e.1 * e.1).sqrt();
    let e = (e.0 / el, e.1 / el, 0.0);
    let nn = (-c.x * c.z, -c.y * c.z, 1.0 - c.z * c.z);
    let nl = (nn.0 * nn.0 + nn.1 * nn.1 + nn.2 * nn.2).sqrt();
    let nn = (nn.0 / nl, nn.1 / nl, nn.2 / nl);
    let r = 6_371_000.0;
    let step = |dx: f64, dy: f64| {
        let d = dir(x + dx, y + dy);
        let v = (d.x - c.x, d.y - c.y, d.z - c.z);
        ((v.0 * e.0 + v.1 * e.1 + v.2 * e.2) * r / 10.0 / CELL_M, (v.0 * nn.0 + v.1 * nn.1 + v.2 * nn.2) * r / 10.0 / CELL_M)
    };
    (step(10.0, 0.0), step(0.0, 10.0))
}

/// A square of `size` cells in the frame whose top is compass bearing `frame` (handedness as a map: right is bearing frame + 90), centred on (cx, cy) of the dump, bilinear.
fn rotated(z: &[f32], d: &Dump, cx: f64, cy: f64, size: usize, frame: f64) -> Vec<f64> {
    let ((ex, nx), (ey, ny)) = jacobian(d.face, cx, cy);
    let det = ex * ny - ey * nx;
    let (fr, up) = ((frame + 90.0).to_radians(), frame.to_radians());
    let mut out = vec![0.0; size * size];
    for v in 0..size {
        for u in 0..size {
            let (du, dv) = (u as f64 - size as f64 / 2.0 + 0.5, v as f64 - size as f64 / 2.0 + 0.5);
            let (e, n) = (du * fr.sin() - dv * up.sin(), du * fr.cos() - dv * up.cos());
            let dx = (e * ny - ey * n) / det;
            let dy = (ex * n - e * nx) / det;
            let (gx, gy) = (cx + dx - d.x0 as f64 - 0.5, cy + dy - d.y0 as f64 - 0.5);
            let (ix, iy) = (gx.floor(), gy.floor());
            assert!(ix >= 0.0 && iy >= 0.0 && (ix as usize) + 1 < d.w && (iy as usize) + 1 < d.h, "the rotated square leaves the dump");
            let (fx, fy) = (gx - ix, gy - iy);
            let at = |i: usize, j: usize| f64::from(z[j * d.w + i]);
            let (i, j) = (ix as usize, iy as usize);
            out[v * size + u] = at(i, j) * (1.0 - fx) * (1.0 - fy) + at(i + 1, j) * fx * (1.0 - fy) + at(i, j + 1) * (1.0 - fx) * fy + at(i + 1, j + 1) * fx * fy;
        }
    }
    out
}

fn x8(z: &[f64], mask: &[bool], size: usize) -> f64 {
    lattice_excess_at(z, size, size, mask, 8)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a[0].as_str() {
        "x8" => {
            let d = load(&a[1]);
            let (cx, cy): (i64, i64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
            for s in a[4..].iter().map(|s| s.parse::<usize>().unwrap()) {
                let (x, y) = d.square(cx, cy, s);
                let s0 = crop(&d.s0, d.w, x, y, s);
                let mask: Vec<bool> = s0.iter().map(|&v| v > 0.0).collect();
                let land = mask.iter().filter(|&&m| m).count();
                let row = |n: &str| {
                    let z = crop(&d.layer(n), d.w, x, y, s);
                    x8(&z, &mask, s)
                };
                let (zb, z0, zf) = (crop(&d.base, d.w, x, y, s), &s0, crop(&d.fin, d.w, x, y, s));
                let range = |z: &[f64]| z.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - z.iter().cloned().fold(f64::INFINITY, f64::min);
                println!(
                    "size {s:>4} at ({cx}, {cy}) land {land:>7} X8: base {:.3} S0 {:.3} final {:.3} | d5 (S0-B) {:.3} d7 (final-S0) {:.3} | range m: S0 {:.0} final {:.0}",
                    row("base"),
                    row("s0"),
                    row("final"),
                    row("d5"),
                    row("d7"),
                    range(z0),
                    range(&zf)
                );
                let _ = zb;
            }
        }
        "diff" => {
            let (da, db) = (load(&a[1]), load(&a[2]));
            let (cx, cy): (i64, i64) = (a[4].parse().unwrap(), a[5].parse().unwrap());
            let s: usize = a[6].parse().unwrap();
            let (xa, ya) = da.square(cx, cy, s);
            let (xb, yb) = db.square(cx, cy, s);
            let (la, lb) = (da.layer(&a[3]), db.layer(&a[3]));
            let (za, zb) = (crop(&la, da.w, xa, ya, s), crop(&lb, db.w, xb, yb, s));
            let diffs: Vec<f64> = za.iter().zip(&zb).map(|(p, q)| p - q).collect();
            let max = diffs.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let rms = (diffs.iter().map(|v| v * v).sum::<f64>() / diffs.len() as f64).sqrt();
            println!("{} over {s} x {s} at ({cx}, {cy}): max |diff| {max:.4} m, rms {rms:.4} m", a[3]);
        }
        "bearing" => {
            // compass bearing (clockwise from north) of the +x and +y (image down) L axes at an L cell of a face
            let face = planet_core::Face(a[1].parse().unwrap());
            let (x, y): (f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
            let n = 98304.0;
            let dir = |x: f64, y: f64| planet_core::cube::face_to_direction(&planet_core::TangentWarp, face, 2.0 * (x + 0.5) / n - 1.0, 2.0 * (y + 0.5) / n - 1.0);
            let c = dir(x, y);
            let up = planet_core::Vec3::new(0.0, 0.0, 1.0);
            let east = { let e = planet_core::Vec3::new(-c.y, c.x, 0.0); let l = (e.x * e.x + e.y * e.y).sqrt(); planet_core::Vec3::new(e.x / l, e.y / l, 0.0) };
            let north = planet_core::Vec3::new(up.x - c.x * c.z, up.y - c.y * c.z, up.z - c.z * c.z);
            let nl = (north.x * north.x + north.y * north.y + north.z * north.z).sqrt();
            let north = planet_core::Vec3::new(north.x / nl, north.y / nl, north.z / nl);
            for (name, d) in [("+x", dir(x + 10.0, y)), ("+y (image down)", dir(x, y + 10.0))] {
                let v = (d.x - c.x, d.y - c.y, d.z - c.z);
                let (e, nn) = (v.0 * east.x + v.1 * east.y + v.2 * east.z, v.0 * north.x + v.1 * north.y + v.2 * north.z);
                let mut b = e.atan2(nn).to_degrees();
                if b < 0.0 { b += 360.0; }
                println!("{name}: bearing {b:.1} deg");
            }
        }
        "sheet" => sheet(&a[1..]),
        "spec" => spec(&a[1..]),
        "ribs" => ribs(&a[1..]),
        "align" => align(&a[1..]),
        _ => eprintln!("x8 | sheet | spec | diff"),
    }
}

fn shade(z: &[f64], size: usize, az_deg: f64, exag: f64) -> Vec<f64> {
    let (az, el) = (az_deg.to_radians(), 10f64.to_radians());
    // light vector with x right, y down, z up; north (the image's top) is -y
    let l = (az.sin() * el.cos(), -az.cos() * el.cos(), el.sin());
    let gain: f64 = std::env::var("STAGE_GAIN").ok().and_then(|v| v.parse().ok()).unwrap_or(2.4);
    let mut out = vec![0.5; size * size];
    for y in 0..size {
        for x in 0..size {
            let at = |i: usize, j: usize| z[j * size + i];
            let (x1, x2, y1, y2) = (x.saturating_sub(1), (x + 1).min(size - 1), y.saturating_sub(1), (y + 1).min(size - 1));
            let zx = exag * (at(x2, y) - at(x1, y)) / ((x2 - x1) as f64 * CELL_M);
            let zy = exag * (at(x, y2) - at(x, y1)) / ((y2 - y1) as f64 * CELL_M);
            let n = (-zx, zy, 1.0);
            let nl = (n.0 * n.0 + n.1 * n.1 + n.2 * n.2).sqrt();
            let g = (n.0 * l.0 + n.1 * l.1 + n.2 * l.2) / nl;
            out[y * size + x] = (0.5 + gain * (g - el.sin())).clamp(0.0, 1.0);
        }
    }
    out
}

fn diff_colour(d: f64, sat: f64) -> [f64; 3] {
    let t = (d / sat).clamp(-1.0, 1.0);
    if t < 0.0 {
        [1.0, 1.0 + t, 1.0 + t] // red: lower
    } else {
        [1.0 - t, 1.0 - t, 1.0] // blue: higher
    }
}

fn sheet(a: &[String]) {
    let d = load(&a[0]);
    let out = PathBuf::from(&a[1]);
    let (cx, cy): (i64, i64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let size: usize = a[4].parse().unwrap();
    let az: f64 = a[5].parse().unwrap();
    let zoom: usize = a[6].parse().unwrap();
    let panels: Vec<&str> = a[7].split(',').collect();
    let get = |k: &str, dflt: f64| a.iter().position(|x| x == k).map_or(dflt, |i| a[i + 1].parse().unwrap());
    let (d5, d7, exag) = (get("--d5", 20.0), get("--d7", 5.0), get("--exag", 4.0));
    let frame = get("--frame", f64::NAN);
    let (x, y) = if frame.is_nan() { d.square(cx, cy, size) } else { (0, 0) };
    let cropz = |name: &str| -> Vec<f64> { if frame.is_nan() { crop(&d.layer(name), d.w, x, y, size) } else { rotated(&d.layer(name), &d, cx as f64, cy as f64, size, frame) } };
    let mut imgs: Vec<Vec<[f64; 3]>> = Vec::new();
    for p in &panels {
        let rgb: Vec<[f64; 3]> = match *p {
            "base" | "s0" | "final" => shade(&cropz(p), size, az, 1.0).into_iter().map(|v| [v; 3]).collect(),
            "d5c" => cropz("d5").into_iter().map(|v| diff_colour(v, d5)).collect(),
            "d7c" => cropz("d7").into_iter().map(|v| diff_colour(v, d7)).collect(),
            "d5s" => shade(&cropz("d5"), size, az, exag).into_iter().map(|v| [v; 3]).collect(),
            "d7s" => shade(&cropz("d7"), size, az, exag).into_iter().map(|v| [v; 3]).collect(),
            other => panic!("panel {other}"),
        };
        imgs.push(rgb);
    }
    let (gap, pz) = (4usize, size * zoom);
    let (w, h) = (panels.len() * pz + (panels.len() + 1) * gap, pz + 2 * gap);
    let mut buf = vec![24u8; w * h * 3];
    for (k, img) in imgs.iter().enumerate() {
        for py in 0..pz {
            for px in 0..pz {
                let c = img[(py / zoom) * size + px / zoom];
                let o = ((gap + py) * w + gap + k * (pz + gap) + px) * 3;
                for ch in 0..3 {
                    buf[o + ch] = (c[ch].clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
    }
    let mut png_bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_bytes, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        enc.write_header().unwrap().write_image_data(&buf).unwrap();
    }
    std::fs::create_dir_all(out.parent().unwrap()).ok();
    std::fs::write(&out, &png_bytes).expect("the png");
    println!("{} ({w} x {h} px, {} bytes): panels {}, size {size} at ({cx}, {cy}), az {az}, zoom {zoom}, d5 {d5} m, d7 {d7} m, exag {exag}", out.display(), png_bytes.len(), a[7]);
}

/// In-place radix-2 FFT of `re`, `im` (length a power of two).
fn fft(re: &mut [f64], im: &mut [f64], inv: bool) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = 2.0 * std::f64::consts::PI / len as f64 * if inv { 1.0 } else { -1.0 };
        let (wr, wi) = (ang.cos(), ang.sin());
        for s in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (ur, ui) = (re[s + k], im[s + k]);
                let (vr, vi) = (re[s + k + len / 2] * cr - im[s + k + len / 2] * ci, re[s + k + len / 2] * ci + im[s + k + len / 2] * cr);
                re[s + k] = ur + vr;
                im[s + k] = ui + vi;
                re[s + k + len / 2] = ur - vr;
                im[s + k + len / 2] = ui - vi;
                let t = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = t;
            }
        }
        len <<= 1;
    }
}

/// The power spectrum (n x n, fftshift not applied) of a Hann-windowed square with its plane removed.
fn power(z: &[f64], n: usize) -> Vec<f64> {
    let m = z.iter().sum::<f64>() / z.len() as f64;
    let hann = |i: usize| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * (i as f64 + 0.5) / n as f64).cos();
    let mut re: Vec<f64> = (0..n * n).map(|c| (z[c] - m) * hann(c % n) * hann(c / n)).collect();
    let mut im = vec![0.0; n * n];
    for r in 0..n {
        fft(&mut re[r * n..(r + 1) * n], &mut im[r * n..(r + 1) * n], false);
    }
    let (mut cr, mut ci) = (vec![0.0; n], vec![0.0; n]);
    for c in 0..n {
        for r in 0..n {
            cr[r] = re[r * n + c];
            ci[r] = im[r * n + c];
        }
        fft(&mut cr, &mut ci, false);
        for r in 0..n {
            re[r * n + c] = cr[r];
            im[r * n + c] = ci[r];
        }
    }
    re.iter().zip(&im).map(|(a, b)| a * a + b * b).collect()
}

/// The orientation spectrum: the share of the energy in the wavelength band `[lo, hi]` cells by direction of the wave vector (the ribs run across it), in 15-degree bins of [0, 180).
/// A wave vector along +x (0 degrees) is a pattern that varies along x: ribs that run along y (north-south in the grid's frame). Wave vector at 90 degrees: ribs that run along x (east-west in the grid).
fn spec(a: &[String]) {
    let d = load(&a[0]);
    let (cx, cy): (i64, i64) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let n: usize = a[3].parse().unwrap();
    let lo: f64 = a.get(4).map_or(4.0, |s| s.parse().unwrap());
    let hi: f64 = a.get(5).map_or(40.0, |s| s.parse().unwrap());
    let (x, y) = d.square(cx, cy, n);
    println!("orientation spectra over {n} x {n} at ({cx}, {cy}), wavelength {lo}-{hi} cells ({:.0}-{:.0} m); bins by the RIB direction as a compass bearing, centres 0, 15, ... 165 (0 = ribs run north-south, 90 = ribs run east-west)", lo * CELL_M, hi * CELL_M);
    let bins = 12usize;
    let (jx, jy) = jacobian(d.face, cx as f64, cy as f64);
    println!("{:<8} {:>9} | share of the band's energy per 15-degree bin from 0", "layer", "band var");
    for name in ["s0", "final", "d7", "d5"] {
        let z = crop(&d.layer(name), d.w, x, y, n);
        let p = power(&z, n);
        let mut e = vec![0.0; bins];
        let mut total_all = 0.0;
        for r in 0..n {
            for c in 0..n {
                let (kx, ky) = (if c <= n / 2 { c as f64 } else { c as f64 - n as f64 }, if r <= n / 2 { r as f64 } else { r as f64 - n as f64 });
                let k = (kx * kx + ky * ky).sqrt();
                if k == 0.0 {
                    continue;
                }
                total_all += p[r * n + c];
                let lam = n as f64 / k;
                if lam < lo || lam > hi {
                    continue;
                }
                // ribs run across the wave vector: the rib direction in the grid is (-ky, kx); its compass bearing through the grid jacobian
                let (rx, ry) = (-ky, kx);
                let (e_m, n_m) = (rx * jx.0 + ry * jy.0, rx * jx.1 + ry * jy.1);
                let bearing = ((e_m.atan2(n_m).to_degrees() % 180.0) + 180.0) % 180.0;
                e[(((bearing + 7.5) % 180.0) / 15.0) as usize] += p[r * n + c];
            }
        }
        let band: f64 = e.iter().sum();
        let line: Vec<String> = e.iter().map(|v| format!("{:>5.1}", 100.0 * v / band.max(1e-30))).collect();
        println!("{name:<8} {:>8.1}% | {}", 100.0 * band / total_all.max(1e-30), line.join(" "));
    }
}

/// `ribs DIR CX CY N BEARING TOL`: per wavelength band, the RMS (m) of each layer's rib component whose rib direction lies within TOL degrees of the compass BEARING (mod 180), and of all directions.
/// Hann-windowed N x N square (N a power of two) of the grid at (CX, CY); the RMS comes from the band's share of the windowed power (Parseval, Hann energy 3/8).
fn ribs(a: &[String]) {
    let d = load(&a[0]);
    let (cx, cy): (i64, i64) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let n: usize = a[3].parse().unwrap();
    let (bearing, tol): (f64, f64) = (a[4].parse().unwrap(), a[5].parse().unwrap());
    let (x, y) = d.square(cx, cy, n);
    let (jx, jy) = jacobian(d.face, cx as f64, cy as f64);
    let edges = [2.5, 3.5, 4.5, 5.5, 6.5, 7.5, 8.5, 9.5, 11.0, 13.0, 16.0, 20.0, 30.0];
    println!("rib RMS (m) by wavelength (cells; 1 cell = 101.8 m) over {n} x {n} at ({cx}, {cy}); ribs within {tol} deg of bearing {bearing} (all directions in brackets)");
    print!("{:<8}", "layer");
    for w in edges.windows(2) {
        print!(" {:>11}", format!("{}-{}", w[0], w[1]));
    }
    println!();
    for name in ["base", "s0", "final", "d5", "d7"] {
        let z = crop(&d.layer(name), d.w, x, y, n);
        let p = power(&z, n);
        let mut sel = vec![0.0; edges.len() - 1];
        let mut all = vec![0.0; edges.len() - 1];
        for r in 0..n {
            for c in 0..n {
                let (kx, ky) = (if c <= n / 2 { c as f64 } else { c as f64 - n as f64 }, if r <= n / 2 { r as f64 } else { r as f64 - n as f64 });
                let k = (kx * kx + ky * ky).sqrt();
                if k == 0.0 {
                    continue;
                }
                let lam = n as f64 / k;
                let Some(b) = edges.windows(2).position(|w| lam >= w[0] && lam < w[1]) else { continue };
                let (rx, ry) = (-ky, kx);
                let (e_m, n_m) = (rx * jx.0 + ry * jy.0, rx * jx.1 + ry * jy.1);
                let br = ((e_m.atan2(n_m).to_degrees() % 180.0) + 180.0) % 180.0;
                let dd = ((br - bearing).rem_euclid(180.0)).min((bearing - br).rem_euclid(180.0));
                all[b] += p[r * n + c];
                if dd <= tol {
                    sel[b] += p[r * n + c];
                }
            }
        }
        let norm = (n as f64).powi(4) * 0.375;
        print!("{name:<8}");
        for b in 0..sel.len() {
            print!(" {:>5.2}({:>4.2})", (sel[b] / norm).sqrt(), (all[b] / norm).sqrt());
        }
        println!();
    }
}

/// Box blur of an `n` x `n` square with half-width `r` (edges clamped), by an integral image.
fn blur(z: &[f64], n: usize, r: usize) -> Vec<f64> {
    let mut sat = vec![0.0; (n + 1) * (n + 1)];
    for y in 0..n {
        for x in 0..n {
            sat[(y + 1) * (n + 1) + x + 1] = z[y * n + x] + sat[y * (n + 1) + x + 1] + sat[(y + 1) * (n + 1) + x] - sat[y * (n + 1) + x];
        }
    }
    let mut out = vec![0.0; n * n];
    for y in 0..n {
        for x in 0..n {
            let (x0, x1, y0, y1) = (x.saturating_sub(r), (x + r + 1).min(n), y.saturating_sub(r), (y + r + 1).min(n));
            let s = sat[y1 * (n + 1) + x1] - sat[y0 * (n + 1) + x1] - sat[y1 * (n + 1) + x0] + sat[y0 * (n + 1) + x0];
            out[y * n + x] = s / ((x1 - x0) * (y1 - y0)) as f64;
        }
    }
    out
}

/// `align DIR CX CY N`: how the fine ribs of each layer lie against the slope. The ribs' wave direction is the principal direction of the structure tensor of the layer's band-passed field (box 9 minus box 33
/// half-widths 4 and 16), over 17 x 17 windows; the slope is the gradient of S0 blurred (half-width 8). cos2 = (rib wave direction . slope direction)^2, energy-weighted over cells whose slope is over 0.15:
/// 1 means the ribs run along the contours (the wave vector is the fall line), 0 means they run down the fall line, 0.5 is no preference.
fn align(a: &[String]) {
    let d = load(&a[0]);
    let (cx, cy): (i64, i64) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let n: usize = a[3].parse().unwrap();
    let (x, y) = d.square(cx, cy, n);
    let s0 = crop(&d.s0, d.w, x, y, n);
    let sm = blur(&s0, n, 8);
    let grad = |z: &[f64], i: usize, j: usize| -> (f64, f64) {
        let (i1, i2, j1, j2) = (i.saturating_sub(1), (i + 1).min(n - 1), j.saturating_sub(1), (j + 1).min(n - 1));
        ((z[j * n + i2] - z[j * n + i1]) / ((i2 - i1) as f64 * CELL_M), (z[j2 * n + i] - z[j1 * n + i]) / ((j2 - j1) as f64 * CELL_M))
    };
    for name in ["s0", "final", "d7", "d5"] {
        let z = crop(&d.layer(name), d.w, x, y, n);
        let (b4, b16) = (blur(&z, n, 4), blur(&z, n, 16));
        let band: Vec<f64> = (0..n * n).map(|k| b4[k] - b16[k]).collect();
        let (mut gxx, mut gxy, mut gyy) = (vec![0.0; n * n], vec![0.0; n * n], vec![0.0; n * n]);
        for j in 0..n {
            for i in 0..n {
                let (gx, gy) = grad(&band, i, j);
                gxx[j * n + i] = gx * gx;
                gxy[j * n + i] = gx * gy;
                gyy[j * n + i] = gy * gy;
            }
        }
        let (txx, txy, tyy) = (blur(&gxx, n, 8), blur(&gxy, n, 8), blur(&gyy, n, 8));
        let (mut num, mut den) = (0.0, 0.0);
        for j in 20..n - 20 {
            for i in 20..n - 20 {
                let (sx, sy) = grad(&sm, i, j);
                let sl = (sx * sx + sy * sy).sqrt();
                if sl < 0.15 {
                    continue;
                }
                let k = j * n + i;
                // principal eigenvector of [[txx, txy], [txy, tyy]]
                let ang = 0.5 * (2.0 * txy[k]).atan2(txx[k] - tyy[k]);
                let (vx, vy) = (ang.cos(), ang.sin());
                let c = (vx * sx + vy * sy) / sl;
                let wgt = txx[k] + tyy[k];
                num += wgt * c * c;
                den += wgt;
            }
        }
        println!("{name:<6} cos2 (ribs along the contour = 1, down the fall line = 0): {:.3}", num / den.max(1e-30));
    }
}
