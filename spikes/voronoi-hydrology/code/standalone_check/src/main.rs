//! Self-contained, zero-dependency verification binary for `study-voronoi.zip`.
//!
//! Runs two deterministic checks inside an unpacked `study-voronoi/` directory:
//! 1. Voronoi CON-14 (1-thread == 4-thread bit-exact) & CON-30 (0-ULP tile-seam
//!    geometry invariance) using the exact fractional-coordinate clipping algorithm
//!    from `code/crates/cache/examples/hydro_promote/voronoi.rs`.
//! 2. Package & exported data integrity audit on `results/tables/*.csv` and
//!    any present `results/<region>/` rasters and `rivers.csv` files.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

#[inline]
fn hash_global_unit(seed: u64, face: u8, gx: i64, gy: i64, salt: u64) -> f64 {
    let mut h = seed ^ ((face as u64).wrapping_mul(0x517cc1b727220a95));
    h ^= (gx as u64).wrapping_mul(0x9e3779b97f4a7c15);
    h = splitmix64(h ^ (gy as u64).wrapping_mul(0xbf58476d1ce4e5b9));
    h = splitmix64(h ^ salt);
    (h >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))
}

#[inline]
fn raw_site_frac(seed: u64, face: u8, gx: i64, gy: i64) -> (f64, f64) {
    let jx = (hash_global_unit(seed, face, gx, gy, 0xA1) - 0.5) * 0.82;
    let jy = (hash_global_unit(seed, face, gx, gy, 0xB2) - 0.5) * 0.82;
    (0.5 + jx, 0.5 + jy)
}

fn clip_halfplane(
    poly: &[(f64, f64)],
    a: f64,
    b: f64,
    c: f64,
    out: &mut Vec<(f64, f64)>,
) {
    out.clear();
    let n = poly.len();
    if n == 0 {
        return;
    }
    let mut prev = poly[n - 1];
    let mut prev_d = a * prev.0 + b * prev.1 - c;
    for &curr in poly {
        let curr_d = a * curr.0 + b * curr.1 - c;
        let prev_in = prev_d <= 1e-12;
        let curr_in = curr_d <= 1e-12;
        if prev_in != curr_in {
            let denom = prev_d - curr_d;
            if denom.abs() > 1e-15 {
                let t = (prev_d / denom).clamp(0.0, 1.0);
                out.push((prev.0 + t * (curr.0 - prev.0), prev.1 + t * (curr.1 - prev.1)));
            }
        }
        if curr_in {
            out.push(curr);
        }
        prev = curr;
        prev_d = curr_d;
    }
}

fn voronoi_cell_frac(
    seed: u64,
    face: u8,
    gx: i64,
    gy: i64,
    use_lloyd: bool,
) -> (f64, f64, f64, usize) {
    let site_at = |ix: i64, iy: i64| -> (f64, f64) {
        if !use_lloyd {
            raw_site_frac(seed, face, ix, iy)
        } else {
            let (fx0, fy0) = raw_site_frac(seed, face, ix, iy);
            let (cx, cy, _, _) = voronoi_cell_frac(seed, face, ix, iy, false);
            let fx = (fx0 + 0.45 * (cx - fx0)).clamp(0.06, 0.94);
            let fy = (fy0 + 0.45 * (cy - fy0)).clamp(0.06, 0.94);
            (fx, fy)
        }
    };

    let (sx, sy) = site_at(gx, gy);
    let mut poly = vec![(-1.5, -1.5), (2.5, -1.5), (2.5, 2.5), (-1.5, 2.5)];
    let mut buf = Vec::with_capacity(16);
    let mut n_edges = 0usize;

    for dy in -2..=2i64 {
        for dx in -2..=2i64 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let (nx, ny) = site_at(gx + dx, gy + dy);
            let qx = dx as f64 + nx;
            let qy = dy as f64 + ny;
            let a = qx - sx;
            let b = qy - sy;
            let mx = 0.5 * (sx + qx);
            let my = 0.5 * (sy + qy);
            let c = a * mx + b * my;
            clip_halfplane(&poly, a, b, c, &mut buf);
            std::mem::swap(&mut poly, &mut buf);
            if poly.len() < 3 {
                return (sx, sy, 1.0, 0);
            }
        }
    }

    let m = poly.len();
    let mut a2 = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for k in 0..m {
        let p0 = poly[k];
        let p1 = poly[(k + 1) % m];
        let cross = p0.0 * p1.1 - p1.0 * p0.1;
        a2 += cross;
        cx += (p0.0 + p1.0) * cross;
        cy += (p0.1 + p1.1) * cross;
        let elen = ((p1.0 - p0.0).powi(2) + (p1.1 - p0.1).powi(2)).sqrt();
        if elen > 1e-9 {
            n_edges += 1;
        }
    }
    let area = 0.5 * a2.abs();
    if area > 1e-12 {
        (cx / (3.0 * a2), cy / (3.0 * a2), area, n_edges)
    } else {
        (sx, sy, 1.0, n_edges)
    }
}

fn build_tile(seed: u64, face: u8, ox: i64, oy: i64, w: usize, h: usize, threads: usize) -> Vec<(f64, f64, f64, usize)> {
    let n = w * h;
    if threads <= 1 {
        let mut out = Vec::with_capacity(n);
        for j in 0..h {
            for i in 0..w {
                out.push(voronoi_cell_frac(seed, face, ox + i as i64, oy + j as i64, true));
            }
        }
        return out;
    }
    let chunk = (h + threads - 1) / threads;
    let mut handles = Vec::new();
    for t in 0..threads {
        let j0 = t * chunk;
        let j1 = ((t + 1) * chunk).min(h);
        handles.push(thread::spawn(move || {
            let mut local = Vec::with_capacity((j1.saturating_sub(j0)) * w);
            for j in j0..j1 {
                for i in 0..w {
                    local.push(voronoi_cell_frac(seed, face, ox + i as i64, oy + j as i64, true));
                }
            }
            local
        }));
    }
    let mut out = Vec::with_capacity(n);
    for hnd in handles {
        out.extend(hnd.join().expect("worker thread panicked"));
    }
    out
}

fn audit_study_root(root: &Path) -> Result<(), String> {
    // 1. Check required files
    for rel in ["study-voronoi.md", "README.md", "MANIFEST.md", "MISSING.md", "regions.json", "repo.patch"] {
        let p = root.join(rel);
        if !p.exists() {
            return Err(format!("Missing required package file: {}", p.display()));
        }
    }

    // 2. Audit results/tables/*.csv
    let tables_dir = root.join("results/tables");
    let mut csv_files: Vec<PathBuf> = fs::read_dir(&tables_dir)
        .map_err(|e| format!("Failed to read {}: {e}", tables_dir.display()))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("csv"))
        .collect();
    csv_files.sort();
    println!("[tables] Found {} CSV tables in results/tables/:", csv_files.len());
    for csv in &csv_files {
        let text = fs::read_to_string(csv).map_err(|e| format!("read {}: {e}", csv.display()))?;
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.len() < 2 {
            return Err(format!("CSV {} has fewer than 2 lines", csv.display()));
        }
        println!("  - {:36} : {:3} data rows", csv.file_name().unwrap().to_string_lossy(), lines.len() - 1);
    }

    // 3. Audit exported results/<region>/ if present
    let res_dir = root.join("results");
    let mut region_dirs: Vec<PathBuf> = fs::read_dir(&res_dir)
        .map_err(|e| format!("read {}: {e}", res_dir.display()))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_dir() && p.file_name().and_then(|s| s.to_str()) != Some("tables"))
        .collect();
    region_dirs.sort();
    for rdir in &region_dirs {
        let rname = rdir.file_name().unwrap().to_string_lossy();
        let meta = rdir.join("meta.json");
        if !meta.exists() {
            return Err(format!("Missing meta.json in {}", rdir.display()));
        }
        let mut f32_count = 0usize;
        let mut river_files = 0usize;
        for entry in fs::read_dir(rdir).map_err(|e| format!("read {}: {e}", rdir.display()))? {
            let p = entry.map_err(|e| e.to_string())?.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if name.ends_with(".f32") {
                let bytes = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
                if bytes.len() % 4 != 0 {
                    return Err(format!("{} byte length {} not multiple of 4", p.display(), bytes.len()));
                }
                let n_vals = bytes.len() / 4;
                let mut nan_count = 0usize;
                for ch in bytes.chunks_exact(4) {
                    let v = f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]);
                    if !v.is_finite() {
                        nan_count += 1;
                    }
                }
                f32_count += 1;
                println!("  [data:{rname}] {:34} : {:7} f32 samples (non-finite={})", name, n_vals, nan_count);
            } else if name.ends_with(".rivers.csv") {
                let text = fs::read_to_string(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
                let mut lines = text.lines();
                let hdr = lines.next().unwrap_or("");
                if hdr != "river_id,order,x,y,bed_m,area_km2,flow_m3s,downstream_id" {
                    return Err(format!("Unexpected rivers.csv header in {}: {hdr}", p.display()));
                }
                let mut rows = 0usize;
                let mut min_bed: HashMap<String, f64> = HashMap::new();
                let mut rise_gt_5m = 0usize;
                for line in lines {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let cols: Vec<&str> = line.split(',').collect();
                    if cols.len() != 8 {
                        return Err(format!("Malformed rivers.csv row in {}", p.display()));
                    }
                    let rid = cols[0].to_string();
                    let bed: f64 = cols[4].parse().map_err(|e| format!("bed parse: {e}"))?;
                    let entry_min = min_bed.entry(rid).or_insert(bed);
                    if bed - *entry_min > 5.0 {
                        rise_gt_5m += 1;
                    }
                    if bed < *entry_min {
                        *entry_min = bed;
                    }
                    rows += 1;
                }
                river_files += 1;
                println!(
                    "  [data:{rname}] {:34} : {:7} vertices, {:5} rivers, bed_rise>5m={}",
                    name, rows, min_bed.len(), rise_gt_5m
                );
            }
        }
        println!("[region:{rname}] OK ({f32_count} f32 rasters, {river_files} rivers.csv files)");
    }
    Ok(())
}

fn main() {
    let root = env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("../.."));

    // Check A: CON-14 (1T == 4T bit-exact) + CON-30 (0-ULP tile-seam invariance)
    let seed = 14u64;
    let face = 2u8;
    let (w, h) = (48usize, 48usize);
    let tile_a_1t = build_tile(seed, face, 5600, 4200, w, h, 1);
    let tile_a_4t = build_tile(seed, face, 5600, 4200, w, h, 4);
    assert_eq!(tile_a_1t.len(), tile_a_4t.len());
    let mut con14_diff_bits = 0usize;
    for (u, v) in tile_a_1t.iter().zip(tile_a_4t.iter()) {
        if u.0.to_bits() != v.0.to_bits()
            || u.1.to_bits() != v.1.to_bits()
            || u.2.to_bits() != v.2.to_bits()
            || u.3 != v.3
        {
            con14_diff_bits += 1;
        }
    }
    assert_eq!(con14_diff_bits, 0, "CON-14 bit-exact violation!");

    // Shifted tile B overlapping tile A on interior seam cells
    let (shift_x, shift_y) = (16usize, 12usize);
    let tile_b = build_tile(seed, face, 5600 + shift_x as i64, 4200 + shift_y as i64, w, h, 4);
    let mut shared = 0usize;
    let mut con30_diff_bits = 0usize;
    for j in shift_y..h {
        for i in shift_x..w {
            let a = tile_a_4t[j * w + i];
            let b = tile_b[(j - shift_y) * w + (i - shift_x)];
            shared += 1;
            if a.0.to_bits() != b.0.to_bits()
                || a.1.to_bits() != b.1.to_bits()
                || a.2.to_bits() != b.2.to_bits()
                || a.3 != b.3
            {
                con30_diff_bits += 1;
            }
        }
    }
    assert_eq!(con30_diff_bits, 0, "CON-30 seam invariance violation!");
    println!(
        "[invariants] PASS CON-14 (1T == 4T bit-exact across {} sites) & CON-30 ({} shared seam cells, 0-ULP exact)",
        w * h, shared
    );

    // Check B: Audit unpacked study package tables & exported data
    if let Err(e) = audit_study_root(&root) {
        eprintln!("[audit] FAIL: {e}");
        std::process::exit(1);
    }
    println!("[audit] PASS: study-voronoi package verified cleanly.");
}
