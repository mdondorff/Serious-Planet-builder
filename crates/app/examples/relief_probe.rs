//! SPIKE-166 probe (spike/local-relief, never merged): CPU hillshade crops, tile-generation cost, the water guard's count and the grid check of the
//! local relief variants (main, noise, stamps, sub-12 m) on the regions world.
//! `cargo run --release -p planet --example relief_probe -- --regions FILE [--seed 14] [--out DIR] [--recipe FILE] [--task crops|timing|guard|grid|all] [--threads N]`

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use planet::worldfield::WorldTerrain;
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_generators::local_relief::{hash3, unit, LocalRelief, Method};
use planet_world_def::BodyId;

const R: f64 = planet_core::EARTH_RADIUS_M;

struct Cfg {
    regions: PathBuf,
    seed: u64,
    out: PathBuf,
    recipe: PathBuf,
    task: String,
    threads: usize,
    variants: String,
}

fn args() -> Result<Cfg, String> {
    let mut c = Cfg {
        regions: PathBuf::from("C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml"),
        seed: 14,
        out: PathBuf::from("C:/DEV/SeriousPlanetData/tmp/sgt8-e3/probe"),
        recipe: PathBuf::from("spikes/local-relief/recipes.txt"),
        task: "all".into(),
        threads: std::thread::available_parallelism().map_or(8, |n| n.get()),
        variants: "main,noise,stamps,sub12".into(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut v = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--regions" => c.regions = v()?.into(),
            "--seed" => c.seed = v()?.parse().map_err(|_| "--seed")?,
            "--out" => c.out = v()?.into(),
            "--recipe" => c.recipe = v()?.into(),
            "--task" => c.task = v()?,
            "--threads" => c.threads = v()?.parse().map_err(|_| "--threads")?,
            "--variants" => c.variants = v()?,
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(c)
}

/// A place: name and direction.
fn places(regions: &PathBuf) -> Result<Vec<(String, Vec3)>, String> {
    let mut out = vec![
        ("f35510".to_string(), Vec3::from_lat_lon((-38.259779f64).to_radians(), (-161.631079f64).to_radians())),
        ("f47911".to_string(), Vec3::from_lat_lon((-38.072516624f64).to_radians(), (-161.378062363f64).to_radians())),
    ];
    let text = std::fs::read_to_string(regions).map_err(|e| e.to_string())?;
    let v: toml::Value = toml::from_str(&text).map_err(|e| e.to_string())?;
    for r in v.get("region").and_then(|r| r.as_array()).ok_or("no [[region]]")? {
        let name = r["name"].as_str().unwrap_or("?").to_string();
        if name == "alpine" {
            continue; // the two owner frames are in it
        }
        let n = r["tiles_per_edge"].as_integer().unwrap() as f64;
        let face = r["face"].as_integer().unwrap() as u8;
        let s = ((r["i0"].as_integer().unwrap() + r["i1"].as_integer().unwrap() + 1) as f64 * 0.5 / n) * 2.0 - 1.0;
        let t = ((r["j0"].as_integer().unwrap() + r["j1"].as_integer().unwrap() + 1) as f64 * 0.5 / n) * 2.0 - 1.0;
        out.push((name, face_to_direction(&TangentWarp, Face(face), s, t)));
    }
    Ok(out)
}

/// The region boxes `(name, face, s0, s1, t0, t1)`.
fn boxes(regions: &PathBuf) -> Result<Vec<(String, u8, f64, f64, f64, f64)>, String> {
    let text = std::fs::read_to_string(regions).map_err(|e| e.to_string())?;
    let v: toml::Value = toml::from_str(&text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in v.get("region").and_then(|r| r.as_array()).ok_or("no [[region]]")? {
        let n = r["tiles_per_edge"].as_integer().unwrap() as f64;
        let st = |k: &str, plus: i64| (r[k].as_integer().unwrap() + plus) as f64 / n * 2.0 - 1.0;
        out.push((
            r["name"].as_str().unwrap_or("?").to_string(),
            r["face"].as_integer().unwrap() as u8,
            st("i0", 0),
            st("i1", 1),
            st("j0", 0),
            st("j1", 1),
        ));
    }
    Ok(out)
}

fn east_north(d: Vec3) -> (Vec3, Vec3) {
    let (lat, lon) = d.lat_lon();
    let east = Vec3::new(-libm::sin(lon), libm::cos(lon), 0.0);
    let north = Vec3::new(-libm::sin(lat) * libm::cos(lon), -libm::sin(lat) * libm::sin(lon), libm::cos(lat));
    (east, north)
}

fn par_map<T: Send, F: Fn(usize) -> T + Sync>(n: usize, threads: usize, f: F) -> Vec<T> {
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    let chunk = n.div_ceil(threads.max(1)).max(1);
    std::thread::scope(|s| {
        for (k, slot) in out.chunks_mut(chunk).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (i, o) in slot.iter_mut().enumerate() {
                    *o = Some(f(k * chunk + i));
                }
            });
        }
    });
    out.into_iter().map(|o| o.unwrap()).collect()
}

fn write_png(path: &PathBuf, w: usize, h: usize, rgb: &[u8]) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(rgb)).map_err(|e| e.to_string())
}

/// A hillshade of a height grid (sun azimuth 225 deg, 25 deg up), `step` metres apart, east right, north up.
fn hillshade(h: &[f64], n: usize, step: f64) -> Vec<u8> {
    let (az, el) = (225f64.to_radians(), 25f64.to_radians());
    let sun = [libm::cos(el) * libm::sin(az), libm::cos(el) * libm::cos(az), libm::sin(el)];
    let mut out = vec![0u8; n * n * 3];
    for y in 0..n {
        for x in 0..n {
            let at = |a: usize, b: usize| h[b.min(n - 1) * n + a.min(n - 1)];
            let (xm, xp, ym, yp) = (x.saturating_sub(1), x + 1, y.saturating_sub(1), y + 1);
            let dx = (at(xp, y) - at(xm, y)) / ((xp.min(n - 1) - xm) as f64 * step);
            let dy = (at(x, yp) - at(x, ym)) / ((yp.min(n - 1) - ym) as f64 * step);
            let nn = [-dx, -dy, 1.0];
            let l = libm::sqrt(nn[0] * nn[0] + nn[1] * nn[1] + 1.0);
            let c = ((nn[0] * sun[0] + nn[1] * sun[1] + nn[2] * sun[2]) / l).max(0.0);
            let v = (30.0 + 225.0 * c).min(255.0) as u8;
            // image row 0 is north
            let k = ((n - 1 - y) * n + x) * 3;
            out[k] = v;
            out[k + 1] = v;
            out[k + 2] = v;
        }
    }
    out
}

fn variant(name: &str, text: &str, world: &WorldTerrain, seed: u64, guard: bool) -> Result<Option<Arc<LocalRelief>>, String> {
    let table = world.definition().surface_material(BodyId::PLANET).into_owned();
    let (m, sub) = match name {
        "main" => return Ok(None),
        "noise" => (Method::Noise, false),
        "stamps" => (Method::Stamps, false),
        "sub12" => (Method::Noise, true),
        other => return Err(format!("variant {other}")),
    };
    Ok(Some(Arc::new(LocalRelief::new(m, sub, text, table, seed, R, guard)?)))
}

fn crops(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let n = 512usize;
    let step = 1.5;
    let pl = places(&cfg.regions)?;
    let mut sheet_rows: Vec<Vec<u8>> = Vec::new();
    let mut report =
        String::from("| place | variant | relief RMS m | relief p1 / p99 m | slope RMS (relief only) |\n|---|---|---|---|---|\n");
    for (pname, d) in &pl {
        let (east, north) = east_north(*d);
        let dirs: Vec<Vec3> = (0..n * n)
            .map(|k| {
                let (x, y) = ((k % n) as f64 - n as f64 / 2.0, (k / n) as f64 - n as f64 / 2.0);
                (*d + (east * (x * step) + north * (y * step)) * (1.0 / R)).normalized()
            })
            .collect();
        let mut row = vec![0u8; n * names.len() * n * 3];
        for (vi, vname) in names.iter().enumerate() {
            let lr = variant(vname, text, world, cfg.seed, true)?;
            let field = world.spike166_field(lr)?;
            let t = Instant::now();
            let probes = par_map(dirs.len(), cfg.threads, |k| field.relief_probe(dirs[k]));
            let secs = t.elapsed().as_secs_f64();
            let h: Vec<f64> = probes.iter().map(|p| p.h).collect();
            let det: Vec<f64> = probes.iter().map(|p| p.detail).collect();
            let mut sorted = det.clone();
            sorted.sort_by(f64::total_cmp);
            let rms = libm::sqrt(det.iter().map(|v| v * v).sum::<f64>() / det.len() as f64);
            let mut gs = 0.0;
            let mut gc = 0;
            for y in 1..n - 1 {
                for x in 1..n - 1 {
                    let gx = (det[y * n + x + 1] - det[y * n + x - 1]) / (2.0 * step);
                    let gy = (det[(y + 1) * n + x] - det[(y - 1) * n + x]) / (2.0 * step);
                    gs += gx * gx + gy * gy;
                    gc += 1;
                }
            }
            report.push_str(&format!(
                "| {pname} | {vname} | {rms:.2} | {:.1} / {:.1} | {:.3} |\n",
                sorted[det.len() / 100],
                sorted[det.len() * 99 / 100],
                libm::sqrt(gs / gc as f64)
            ));
            eprintln!("crop {pname} {vname}: {secs:.1} s, relief rms {rms:.2} m");
            let img = hillshade(&h, n, step);
            write_png(&cfg.out.join(format!("crop-{pname}-{vname}.png")), n, n, &img)?;
            for y in 0..n {
                let dst = (y * n * names.len() + vi * n) * 3;
                row[dst..dst + n * 3].copy_from_slice(&img[y * n * 3..(y + 1) * n * 3]);
            }
        }
        sheet_rows.push(row);
    }
    let all: Vec<u8> = sheet_rows.concat();
    write_png(&cfg.out.join("crops-sheet.png"), n * names.len(), n * pl.len(), &all)?;
    std::fs::write(
        cfg.out.join("crops.md"),
        format!(
            "Columns: {}. Rows: {}. 768 m square at 1.5 m, CPU hillshade, north up.\n\n{report}",
            names.join(", "),
            pl.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(", ")
        ),
    )
    .map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

fn timing(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let pl = places(&cfg.regions)?;
    let mut tiles = Vec::new();
    for (_, d) in &pl {
        for level in 12u8..=17 {
            let c = TileId::from_direction(&TangentWarp, *d, level);
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if let Some(t) = TileId::new(c.face(), level, (c.x() as i64 + dx) as u32, (c.y() as i64 + dy) as u32) {
                        tiles.push(t);
                    }
                }
            }
        }
    }
    let mut report = format!("{} tiles (levels 12-17, 3x3 around each of {} places), 32 cells; ms a tile\n\n| variant | 1 thread | {} threads (wall / tile) | vs main 1T | vs main {}T |\n|---|---|---|---|---|\n", tiles.len(), pl.len(), cfg.threads, cfg.threads);
    let mut base: Option<(f64, f64)> = None;
    let order: Vec<&str> = names.iter().copied().chain(std::iter::once("main")).collect();
    for vname in order {
        let lr = variant(vname, text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr.clone())?;
        let t = Instant::now();
        for tile in &tiles {
            let _ = planet_generators::mesh::tile_mesh_field(&field, &TangentWarp, *tile, 32, R);
        }
        let one = t.elapsed().as_secs_f64() * 1000.0 / tiles.len() as f64;
        let field = world.spike166_field(lr)?;
        let t = Instant::now();
        let _ = par_map(tiles.len(), cfg.threads, |k| {
            planet_generators::mesh::tile_mesh_field(&field, &TangentWarp, tiles[k], 32, R).vertices.len()
        });
        let many = t.elapsed().as_secs_f64() * 1000.0 / tiles.len() as f64;
        if vname == "main" && base.is_none() {
            base = Some((one, many));
        }
        let (b1, bn) = base.unwrap_or((one, many));
        report.push_str(&format!(
            "| {vname} | {one:.2} | {many:.3} | {:+.0} % | {:+.0} % |\n",
            (one / b1 - 1.0) * 100.0,
            (many / bn - 1.0) * 100.0
        ));
        eprintln!("timing {vname}: {one:.2} ms 1T, {many:.3} ms {}T", cfg.threads);
    }
    std::fs::write(cfg.out.join("timing.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// Random points of a region box (deterministic).
fn box_points(b: &(String, u8, f64, f64, f64, f64), count: usize, salt: u32) -> Vec<Vec3> {
    (0..count)
        .map(|k| {
            let s = b.2 + (b.3 - b.2) * unit(hash3(k as i64, 1, 0, salt));
            let t = b.4 + (b.5 - b.4) * unit(hash3(k as i64, 2, 0, salt));
            face_to_direction(&TangentWarp, Face(b.1), s, t)
        })
        .collect()
}

fn guard(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let bx = boxes(&cfg.regions)?;
    let per = 300_000usize;
    let mut report = format!("{per} random points a region; band: the guard's weight 1 (a lake's bowl within a cell of all four centres around the point); a violation: the drawn ground below the level where the ground without the detail is at or above it\n\n| variant | region | band points | partial band | violations (drawn) | violations (unguarded) | worst cut m |\n|---|---|---|---|---|---|---|\n");
    for vname in names {
        let lr = variant(vname, text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr)?;
        for b in &bx {
            let pts = box_points(b, per, 0x6775);
            let probes = par_map(pts.len(), cfg.threads, |k| field.relief_probe(pts[k]));
            let (mut band, mut part, mut v, mut vu, mut worst) = (0, 0, 0, 0, 0.0f64);
            for p in &probes {
                if p.band <= 0.0 {
                    continue;
                }
                if p.band < 1.0 {
                    part += 1;
                    continue;
                }
                band += 1;
                let pre = p.h_unguarded - p.detail;
                if pre >= p.level {
                    if p.h < p.level - 1e-9 {
                        v += 1;
                        worst = worst.max(p.level - p.h);
                    }
                    if p.h_unguarded < p.level - 1e-9 {
                        vu += 1;
                    }
                }
            }
            report.push_str(&format!("| {vname} | {} | {band} | {part} | {v} | {vu} | {worst:.2} |\n", b.0));
            eprintln!("guard {vname} {}: band {band}, violations {v} (unguarded {vu})", b.0);
        }
    }
    std::fs::write(cfg.out.join("guard.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// The grid check: the pinned detail's RMS by the point's phase in the layer cell (8 x 8 bins), and the four-fold alignment of its gradient with the face axes.
fn grid(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let bx = boxes(&cfg.regions)?;
    let per = 120_000usize;
    let mut report = format!("{per} random land points a region (the detail not 0); bins: the point's phase in the layer cell, 8 x 8; modulation: highest bin RMS over lowest outside the centre bins; centre: the RMS of the bins nearest a centre over the mean; alignment: sum |g|^2 cos 4 theta over sum |g|^2 (theta the gradient's angle to the face axes; 0 isotropic, 1 all along the axes)\n\n| variant | region | points | detail RMS m | modulation | centre / mean | alignment |\n|---|---|---|---|---|---|---|\n");
    for vname in names {
        let lr = variant(vname, text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr)?;
        let (cells, _) = field.layer_cells_and_sea().ok_or("no layer")?;
        let nf = cells as f64;
        for b in &bx {
            let pts = box_points(b, per, 0x6772);
            let step_st = 2.0 / (R * core::f64::consts::FRAC_PI_2); // about 2 m in face units
            let rows = par_map(pts.len(), cfg.threads, |k| {
                let d = pts[k];
                let (face, s, t) = direction_to_face(&TangentWarp, d);
                let det = |s: f64, t: f64| field.relief_probe(face_to_direction(&TangentWarp, face, s, t)).detail;
                let v = det(s, t);
                let gs = det(s + step_st, t) - det(s - step_st, t);
                let gt = det(s, t + step_st) - det(s, t - step_st);
                let (x, y) = ((s + 1.0) * 0.5 * nf - 0.5, (t + 1.0) * 0.5 * nf - 0.5);
                (v, gs, gt, x - libm::floor(x), y - libm::floor(y))
            });
            let mut ss = [[0.0f64; 8]; 8];
            let mut cnt = [[0usize; 8]; 8];
            let (mut num, mut den, mut tot, mut tn) = (0.0, 0.0, 0.0, 0usize);
            for (v, gs, gt, fx, fy) in rows {
                if v == 0.0 || !v.is_finite() {
                    continue;
                }
                let (bi, bj) = (((fx * 8.0) as usize).min(7), ((fy * 8.0) as usize).min(7));
                ss[bj][bi] += v * v;
                cnt[bj][bi] += 1;
                tot += v * v;
                tn += 1;
                let g2 = gs * gs + gt * gt;
                let th = libm::atan2(gt, gs);
                num += g2 * libm::cos(4.0 * th);
                den += g2;
            }
            let rms = |i: usize, j: usize| if cnt[j][i] > 0 { libm::sqrt(ss[j][i] / cnt[j][i] as f64) } else { f64::NAN };
            let mut hi: f64 = 0.0;
            let mut lo = f64::INFINITY;
            let mut centre = 0.0;
            for j in 0..8 {
                for i in 0..8 {
                    let r = rms(i, j);
                    let near = (i == 0 || i == 7) && (j == 0 || j == 7);
                    if near {
                        centre += r / 4.0;
                    } else if r.is_finite() {
                        hi = hi.max(r);
                        lo = lo.min(r);
                    }
                }
            }
            let mean = libm::sqrt(tot / tn.max(1) as f64);
            report.push_str(&format!(
                "| {vname} | {} | {tn} | {mean:.2} | {:.2} | {:.2} | {:+.3} |\n",
                b.0,
                hi / lo,
                centre / mean,
                num / den
            ));
            eprintln!("grid {vname} {}: modulation {:.2}, alignment {:+.3}", b.0, hi / lo, num / den);
        }
    }
    std::fs::write(cfg.out.join("grid.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// Pose spots: per region the land point (base and change at least 30 m above the sea, no lake within a cell) whose rock and meadow weights are
/// closest to an even mix at a slope of 15-35 degrees, from 6,000 random points.
fn spots(cfg: &Cfg, world: &WorldTerrain, text: &str) -> Result<(), String> {
    let lr = variant("noise", text, world, cfg.seed, true)?;
    let field = world.spike166_field(lr)?;
    let mut out = String::new();
    for b in &boxes(&cfg.regions)? {
        let pts = box_points(b, 6000, 0x7370);
        let rows = par_map(pts.len(), cfg.threads, |k| (field.relief_inputs(pts[k]), field.relief_probe(pts[k])));
        let mut best: Option<(f64, Vec3, f64, f64, f64)> = None;
        for (k, (pi, pr)) in rows.iter().enumerate() {
            let Some(pi) = pi else { continue };
            let sd = planet_generators::local_relief::slope_deg(pi.grad);
            if pi.height_over_sea_m < 10.0 || pr.band > 0.0 || !(4.0..=35.0).contains(&sd) {
                continue;
            }
            let (rk, md) = (pi.recipe_weights[0], pi.recipe_weights[1]);
            let score = (rk - 0.5).abs() + (md - 0.5).abs() * 0.5;
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, pts[k], rk, md, sd));
            }
        }
        if let Some((_, d, rk, md, sd)) = best {
            let (lat, lon) = d.lat_lon();
            out.push_str(&format!(
                "{} lat {:.6} lon {:.6} rock {rk:.2} meadow {md:.2} slope {sd:.1}
",
                b.0,
                lat.to_degrees(),
                lon.to_degrees()
            ));
        }
    }
    std::fs::write(cfg.out.join("spots.txt"), &out).map_err(|e| e.to_string())?;
    println!("{out}");
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("relief_probe: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let cfg = args()?;
    std::fs::create_dir_all(&cfg.out).map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(&cfg.recipe).map_err(|e| format!("{}: {e}", cfg.recipe.display()))?;
    let t = Instant::now();
    let world = planet::streamperf::spike166_open_regions(&cfg.regions, cfg.seed, cfg.threads)?;
    eprintln!("world open in {:.1} s", t.elapsed().as_secs_f64());
    let names: Vec<&str> = cfg.variants.split(',').collect();
    let all = cfg.task == "all";
    if all || cfg.task == "spots" {
        spots(&cfg, &world, &text)?;
    }
    if all || cfg.task == "crops" {
        crops(&cfg, &world, &text, &names)?;
    }
    if all || cfg.task == "grid" {
        grid(&cfg, &world, &text, &names)?;
    }
    if all || cfg.task == "guard" {
        guard(&cfg, &world, &text, &names)?;
    }
    if all || cfg.task == "timing" {
        timing(&cfg, &world, &text, &names)?;
    }
    Ok(())
}
