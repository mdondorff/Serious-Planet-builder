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
    reloads: usize,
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
        reloads: 1,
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
            "--reloads" => c.reloads = v()?.parse().map_err(|_| "--reloads")?,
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
    // `noise+pin=0+pin_compensation=0`: a variant with run keys over the recipe file
    let mut parts = name.split('+');
    let name = parts.next().unwrap_or("");
    // `r2noise`, `r2stamps`, `r2sub12`: the round-2 recipe file (spikes/local-relief/recipes-r2.txt or PLANET_RELIEF_RECIPE2)
    let (name, mut text) = match name.strip_prefix("r2") {
        Some(rest) => {
            let path = std::env::var("PLANET_RELIEF_RECIPE2").unwrap_or_else(|_| "spikes/local-relief/recipes-r2.txt".into());
            (rest, std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?)
        }
        None => (name, text.to_string()),
    };
    for kv in parts {
        if kv == "band=1" {
            continue;
        }
        let (k, v) = kv.split_once('=').ok_or(format!("variant key {kv}: k=v"))?;
        text.push_str(&format!(
            "
[run]
{k} = {v}
"
        ));
    }
    let text = text.as_str();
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
    let mut report = format!("{} tiles (levels 12-17, 3x3 around each of {} places), 32 cells; ms a tile\n\n| variant | 1 thread | {} threads (wall / tile) | vs main 1T | vs main {}T | tiles bit-equal on 1 and N threads |\n|---|---|---|---|---|---|\n", tiles.len(), pl.len(), cfg.threads, cfg.threads);
    // three rounds, the variants interleaved, the least time of each kept (the machine is shared: the least is the least disturbed)
    let mut best: Vec<(f64, f64, bool)> = vec![(f64::INFINITY, f64::INFINITY, true); names.len()];
    let digest = |m: &planet_generators::mesh::TileMesh| {
        let w: Vec<u64> = m.vertices.iter().map(|v| u64::from(v.height.to_bits()) ^ (u64::from(v.pos[0].to_bits()) << 32)).collect();
        planet_core::hash::hash_u64s(1, &w)
    };
    // PLANET_PROBE_COMPACT=1: the viewer's compact tile (its parent block, driver block and bounds) instead of the mesh tile
    let compact = std::env::var("PLANET_PROBE_COMPACT").is_ok_and(|v| v == "1");
    let cdigest = |c: &planet_generators::compact::CompactTile| {
        planet_core::hash::hash_u64s(2, &[u64::from(c.h_origin.to_bits()), u64::from(c.hr_min.to_bits()), c.origin.0.x.to_bits(), c.key])
    };
    let mut levels: Vec<[f64; 6]> = vec![[f64::INFINITY; 6]; names.len()];
    for round in 0..3 {
        for (vi, vname) in names.iter().enumerate() {
            let lr = variant(vname, text, world, cfg.seed, true)?;
            let field = world.spike166_field(lr.clone())?;
            let t = Instant::now();
            let mut d1 = Vec::with_capacity(tiles.len());
            let mut per = [0.0f64; 6];
            let band = vname.contains("+band=1");
            let spacing = |t: &TileId| R * core::f64::consts::FRAC_PI_2 / f64::from(1u32 << t.level()) / 32.0;
            for tile in &tiles {
                planet_generators::local_relief::set_band_min_cell(if band { 2.0 * spacing(tile) } else { 0.0 });
                let tt = Instant::now();
                d1.push(if compact {
                    cdigest(&planet_generators::compact::compact_tile_field(&field, &TangentWarp, *tile, 32, R))
                } else {
                    digest(&planet_generators::mesh::tile_mesh_field(&field, &TangentWarp, *tile, 32, R))
                });
                per[(tile.level() as usize).saturating_sub(12).min(5)] += tt.elapsed().as_secs_f64() * 1000.0;
            }
            for (l, v) in per.iter().enumerate() {
                levels[vi][l] = levels[vi][l].min(*v * 6.0 / tiles.len() as f64);
            }
            let one = t.elapsed().as_secs_f64() * 1000.0 / tiles.len() as f64;
            let field = world.spike166_field(lr)?;
            let t = Instant::now();
            planet_generators::local_relief::set_band_min_cell(0.0);
            let dn = par_map(tiles.len(), cfg.threads, |k| {
                planet_generators::local_relief::set_band_min_cell(if band { 2.0 * spacing(&tiles[k]) } else { 0.0 });
                if compact {
                    cdigest(&planet_generators::compact::compact_tile_field(&field, &TangentWarp, tiles[k], 32, R))
                } else {
                    digest(&planet_generators::mesh::tile_mesh_field(&field, &TangentWarp, tiles[k], 32, R))
                }
            });
            let many = t.elapsed().as_secs_f64() * 1000.0 / tiles.len() as f64;
            let same = d1 == dn;
            best[vi] = (best[vi].0.min(one), best[vi].1.min(many), best[vi].2 && same);
            eprintln!("timing round {round} {vname}: {one:.2} ms 1T, {many:.3} ms {}T, bit-equal {same}", cfg.threads);
        }
    }
    let base = names.iter().position(|n| *n == "main").map(|i| (best[i].0, best[i].1));
    for (vi, vname) in names.iter().enumerate() {
        let (one, many, same) = best[vi];
        let (b1, bn) = base.unwrap_or((one, many));
        report.push_str(&format!(
            "| {vname} | {one:.2} | {many:.3} | {:+.0} % | {:+.0} % | {} |
",
            (one / b1 - 1.0) * 100.0,
            (many / bn - 1.0) * 100.0,
            if same { "yes" } else { "NO" }
        ));
    }
    report.push_str(
        "
One thread, ms a tile by level (least of the rounds):

| variant | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|
",
    );
    for (vi, vname) in names.iter().enumerate() {
        let l = levels[vi];
        report.push_str(&format!(
            "| {vname} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} |
",
            l[0], l[1], l[2], l[3], l[4], l[5]
        ));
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
    let mut report = format!("{per} random land points a region (the detail not 0); bins: the point's phase in the layer cell, 8 x 8; modulation: highest bin RMS over lowest outside the centre bins; centre: the RMS of the bins nearest a centre over the mean; alignment: sum |g|^2 cos 4 theta over sum |g|^2 (theta the gradient's angle to the face axes; 0 isotropic, 1 all along the axes)\n\n| variant | region | points | detail RMS m | modulation | centre / mean | alignment | 2-cell modulation |\n|---|---|---|---|---|---|---|---|\n");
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
                (v, gs, gt, x - libm::floor(x), y - libm::floor(y), x * 0.5 - libm::floor(x * 0.5), y * 0.5 - libm::floor(y * 0.5))
            });
            let mut ss = [[0.0f64; 8]; 8];
            let mut cnt = [[0usize; 8]; 8];
            // the same over the driver lattice's 2-cell phase (all bins)
            let mut ss2 = [[0.0f64; 8]; 8];
            let mut cnt2 = [[0usize; 8]; 8];
            let (mut num, mut den, mut tot, mut tn) = (0.0, 0.0, 0.0, 0usize);
            for (v, gs, gt, fx, fy, fx2, fy2) in rows {
                if v == 0.0 || !v.is_finite() {
                    continue;
                }
                let (b2i, b2j) = (((fx2 * 8.0) as usize).min(7), ((fy2 * 8.0) as usize).min(7));
                ss2[b2j][b2i] += v * v;
                cnt2[b2j][b2i] += 1;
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
            let (mut hi2, mut lo2) = (0.0f64, f64::INFINITY);
            for j in 0..8 {
                for i in 0..8 {
                    if cnt2[j][i] > 0 {
                        let r = libm::sqrt(ss2[j][i] / cnt2[j][i] as f64);
                        hi2 = hi2.max(r);
                        lo2 = lo2.min(r);
                    }
                }
            }
            report.push_str(&format!(
                "| {vname} | {} | {tn} | {mean:.2} | {:.2} | {:.2} | {:+.3} | {:.2} |\n",
                b.0,
                hi / lo,
                centre / mean,
                num / den,
                hi2 / lo2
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

/// The recipe loop: watches the recipe file; on each change re-reads it, regenerates the tiles of the owner's frame f47911 (levels 13-17, 3 x 3)
/// for each variant and prints the cost readout against main, and redraws that place's crops. Stops after `--reloads N` changes (default 1).
fn watch(cfg: &Cfg, world: &WorldTerrain, names: &[&str]) -> Result<(), String> {
    let d = Vec3::from_lat_lon((-38.072516624f64).to_radians(), (-161.378062363f64).to_radians());
    let mut tiles = Vec::new();
    for level in 13u8..=17 {
        let c = TileId::from_direction(&TangentWarp, d, level);
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                if let Some(t) = TileId::new(c.face(), level, (c.x() as i64 + dx) as u32, (c.y() as i64 + dy) as u32) {
                    tiles.push(t);
                }
            }
        }
    }
    let gen = |lr: Option<Arc<LocalRelief>>| -> Result<f64, String> {
        let field = world.spike166_field(lr)?;
        let t = Instant::now();
        let _ = par_map(tiles.len(), cfg.threads, |k| {
            planet_generators::mesh::tile_mesh_field(&field, &TangentWarp, tiles[k], 32, R).vertices.len()
        });
        Ok(t.elapsed().as_secs_f64() * 1000.0)
    };
    let _ = gen(None)?; // warm the caches first: the readout compares warm tiles
    let main_ms = gen(None)?;
    let stamp = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut last = stamp(&cfg.recipe);
    eprintln!("watching {} ({} tiles of f47911; main {main_ms:.0} ms)", cfg.recipe.display(), tiles.len());
    let mut reloads = 0;
    while reloads < cfg.reloads {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let now = stamp(&cfg.recipe);
        if now == last {
            continue;
        }
        last = now;
        reloads += 1;
        let text = match std::fs::read_to_string(&cfg.recipe) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("reload: {e}");
                continue;
            }
        };
        let t0 = Instant::now();
        for v in names.iter().filter(|v| **v != "main") {
            match variant(v, &text, world, cfg.seed, true) {
                Ok(lr) => {
                    let ms = gen(lr)?;
                    println!(
                        "reload {reloads}: {v}: {} tiles regenerated in {ms:.0} ms ({:+.0} % against main's {main_ms:.0} ms, {} threads)",
                        tiles.len(),
                        (ms / main_ms - 1.0) * 100.0,
                        cfg.threads
                    );
                }
                Err(e) => println!("reload {reloads}: {v}: the recipe is refused: {e}"),
            }
        }
        eprintln!("reload {reloads} done in {:.1} s", t0.elapsed().as_secs_f64());
    }
    Ok(())
}

/// The cost split: one thread, 30,000 heights of the alpine box per variant, in microseconds a height.
fn cost(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    // a 180 x 180 grid at 2 m around f47911, twice (the second pass is timed: warm caches, as a tile's neighbours find them)
    let c = Vec3::from_lat_lon((-38.072516624f64).to_radians(), (-161.378062363f64).to_radians());
    let (east, north) = east_north(c);
    let pts: Vec<Vec3> = (0..180 * 180)
        .map(|k| (c + (east * (((k % 180) as f64 - 90.0) * 2.0) + north * (((k / 180) as f64 - 90.0) * 2.0)) * (1.0 / R)).normalized())
        .collect();
    for v in names {
        let lr = variant(v, text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr)?;
        for d in pts.iter().step_by(7) {
            let _ = planet_generators::height::HeightField::height(&field, *d);
        }
        let field = world.spike166_field(variant(v, text, world, cfg.seed, true)?)?;
        let t = Instant::now();
        let mut acc = 0.0;
        for d in &pts {
            acc += planet_generators::height::HeightField::height(&field, *d);
        }
        println!(
            "cost {v} prof {}: {:.2} us a height ({acc:.0})",
            planet_generators::local_relief::prof(),
            t.elapsed().as_secs_f64() * 1e6 / pts.len() as f64
        );
    }
    Ok(())
}

/// The store check: at 4,000 random layer cell centres a region the drawn ground minus base and change (the pinned detail) must be exactly 0 (SPIKE-113's rule).
fn pin(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let bx = boxes(&cfg.regions)?;
    let mut report = String::from("| variant | region | centres | detail exactly 0 |\n|---|---|---|---|\n");
    for vname in names {
        let lr = variant(vname, text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr)?;
        let (cells, _) = field.layer_cells_and_sea().ok_or("no layer")?;
        let n = cells as f64;
        for b in &bx {
            let (i0, i1) = (((b.2 + 1.0) * 0.5 * n) as i64, ((b.3 + 1.0) * 0.5 * n) as i64);
            let (j0, j1) = (((b.4 + 1.0) * 0.5 * n) as i64, ((b.5 + 1.0) * 0.5 * n) as i64);
            let dirs: Vec<Vec3> = (0..4000i64)
                .map(|k| {
                    let i = i0 + (unit(hash3(k, 1, 0, 0x7069)) * (i1 - i0) as f64) as i64;
                    let j = j0 + (unit(hash3(k, 2, 0, 0x7069)) * (j1 - j0) as f64) as i64;
                    face_to_direction(&TangentWarp, Face(b.1), 2.0 * (i as f64 + 0.5) / n - 1.0, 2.0 * (j as f64 + 0.5) / n - 1.0)
                })
                .collect();
            let zero = par_map(dirs.len(), cfg.threads, |k| field.relief_probe(dirs[k]).detail == 0.0).iter().filter(|z| **z).count();
            report.push_str(&format!("| {vname} | {} | {} | {zero} |\n", b.0, dirs.len()));
        }
    }
    std::fs::write(cfg.out.join("pin.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// Round 2: the drivers' spread per region (20,000 land points): pre-relief slope, curvature, hardness and the rock weight's share.
fn drivers(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let lr = variant(names.get(1).copied().unwrap_or("noise"), text, world, cfg.seed, true)?.ok_or("drivers needs a relief variant")?;
    let field = world.spike166_field(Some(lr.clone()))?;
    let mut out = String::from("| region | slope p5 / p50 / p95 deg | curvature p5 / p50 / p95 1/m | hardness p5 / p50 / p95 | rock weight > 0.5 share |\n|---|---|---|---|---|\n");
    for b in &boxes(&cfg.regions)? {
        let pts = box_points(b, 20000, 0x6472);
        let rows = par_map(pts.len(), cfg.threads, |k| {
            field
                .relief_r2_debug(pts[k])
                .map(|(s, c, w)| (s, c, w.first().copied().unwrap_or(0.0), lr.lithology.as_ref().map_or(f64::NAN, |l| l.hardness(pts[k]))))
        });
        let mut sl: Vec<f64> = rows.iter().flatten().map(|r| r.0).collect();
        let mut cu: Vec<f64> = rows.iter().flatten().map(|r| r.1).filter(|x| x.is_finite()).collect();
        let mut ha: Vec<f64> = rows.iter().flatten().map(|r| r.3).filter(|x| x.is_finite()).collect();
        let rock = rows.iter().flatten().filter(|r| r.2 > 0.5).count() as f64 / rows.iter().flatten().count().max(1) as f64;
        let q = |v: &mut Vec<f64>, f: f64| {
            v.sort_by(f64::total_cmp);
            if v.is_empty() {
                f64::NAN
            } else {
                v[((v.len() - 1) as f64 * f) as usize]
            }
        };
        out.push_str(&format!(
            "| {} | {:.1} / {:.1} / {:.1} | {:.5} / {:.5} / {:.5} | {:.2} / {:.2} / {:.2} | {:.3} |\n",
            b.0,
            q(&mut sl, 0.05),
            q(&mut sl, 0.5),
            q(&mut sl, 0.95),
            q(&mut cu, 0.05),
            q(&mut cu, 0.5),
            q(&mut cu, 0.95),
            q(&mut ha, 0.05),
            q(&mut ha, 0.5),
            q(&mut ha, 0.95),
            rock
        ));
    }
    std::fs::write(cfg.out.join("drivers.md"), &out).map_err(|e| e.to_string())?;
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
    match cfg.task.as_str() {
        "shore" => return shore(&cfg, &world, &text, &names),
        "shore-a" => return shore_a(&cfg, &world, &text, &names),
        "strips" => return strips(&cfg, &world, &text, &names),
        "strips-regions" => return strips_regions(&cfg, &world, &text, &names),
        "dimples" => return dimples(&cfg, &world, &text, &names),
        "slope-cost" => return slope_cost(&cfg, &world, &text, &names),
        "line" => return line(&cfg, &world, &text, &names),
        "align" => return align(&cfg, &world, &text, &names),
        "lattice" => return lattice(&cfg, &world, &text, &names),
        _ => {}
    }
    if cfg.task == "drivers" {
        return drivers(&cfg, &world, &text, &names);
    }
    if cfg.task == "pin" {
        return pin(&cfg, &world, &text, &names);
    }
    if cfg.task == "cost" {
        return cost(&cfg, &world, &text, &names);
    }
    if cfg.task == "watch" {
        return watch(&cfg, &world, &names);
    }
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

// ---------------------------------------------------------------------------------------------------------------------------------------------------
// S-Erosion-10 E1 step 0: the shore fade, the slope source (strips) and the dimples.

const FLIGHT: &str = "C:/DEV/SeriousPlanetData/lanes/digest/sprints/S-GroundTex-8/flight-2026-12-17";

/// The camera of a flight frame: its last path sample (position m, forward, radial up, altitude).
fn frame_camera(frame: &str) -> Result<(Vec3, Vec3, Vec3, f64), String> {
    let path = format!("{FLIGHT}/frame-{frame}-path.txt");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let last = text.lines().filter(|l| l.split_whitespace().count() >= 11).last().ok_or("no sample")?;
    let v: Vec<f64> = last.split_whitespace().map(|x| x.parse::<f64>().unwrap_or(f64::NAN)).collect();
    Ok((Vec3::new(v[1], v[2], v[3]), Vec3::new(v[4], v[5], v[6]), Vec3::new(v[7], v[8], v[9]), v[10]))
}

/// Marches a ray from `p` along `dir` (unit) until it meets the ground; the ground direction, or None within 5 km.
fn ray_hit(field: &dyn planet_generators::height::HeightField, p: Vec3, dir: Vec3) -> Option<Vec3> {
    let above = |q: Vec3| q.length() - R - field.height(q.normalized());
    let mut t = 0.0;
    let mut prev = above(p);
    while t < 5000.0 {
        let step = (prev * 0.3).clamp(0.05, 5.0);
        let q = p + dir * (t + step);
        let a = above(q);
        if a <= 0.0 {
            // bisect
            let (mut lo, mut hi) = (t, t + step);
            for _ in 0..40 {
                let m = 0.5 * (lo + hi);
                if above(p + dir * m) > 0.0 {
                    lo = m
                } else {
                    hi = m
                }
            }
            return Some((p + dir * hi).normalized());
        }
        t += step;
        prev = a;
    }
    None
}

/// The pixel ray of a 1280 x 720 frame (vertical fov 60 degrees, the camera's up in the plane of forward and the radial up).
fn pixel_ray(fwd: Vec3, up: Vec3, px: f64, py: f64) -> Vec3 {
    let f = fwd.normalized();
    let r = f.cross(up).normalized();
    let u = r.cross(f);
    let th = libm::tan(30f64.to_radians());
    let (w, h) = (1280.0, 720.0);
    let x = ((2.0 * px + 1.0) / w - 1.0) * th * (w / h);
    let y = (1.0 - (2.0 * py + 1.0) / h) * th;
    (f + r * x + u * y).normalized()
}

/// The layer cell coordinates of a direction (centres at `i + 0.5`): face, x, y.
fn cell_xy(d: Vec3, cells: usize) -> (u8, f64, f64) {
    let (f, s, t) = direction_to_face(&TangentWarp, d);
    let n = cells as f64;
    (f.0, (s + 1.0) * 0.5 * n, (t + 1.0) * 0.5 * n)
}

/// A face-aligned grid of `n` x `n` points `step` metres apart centred at `d`: x along the face's u axis, y along v.
fn face_grid(d: Vec3, n: usize, step: f64) -> (Vec<Vec3>, u8, f64, f64, f64) {
    let (f, s, t) = direction_to_face(&TangentWarp, d);
    // the metres a unit of face coordinate spans here (numerically)
    let e = 1e-6;
    let a = face_to_direction(&TangentWarp, f, s + e, t);
    let b = face_to_direction(&TangentWarp, f, s - e, t);
    let ms = (a - b).length() * R / (2.0 * e);
    let a = face_to_direction(&TangentWarp, f, s, t + e);
    let b = face_to_direction(&TangentWarp, f, s, t - e);
    let mt = (a - b).length() * R / (2.0 * e);
    let pts = (0..n * n)
        .map(|k| {
            let (x, y) = ((k % n) as f64 - n as f64 / 2.0, (k / n) as f64 - n as f64 / 2.0);
            face_to_direction(&TangentWarp, f, s + x * step / ms, t + y * step / mt)
        })
        .collect();
    (pts, f.0, s, t, ms)
}

/// A grey image of a scalar grid in [lo, hi], row 0 at the top (+v up).
fn grey(v: &[f64], n: usize, lo: f64, hi: f64) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 3];
    for y in 0..n {
        for x in 0..n {
            let t = ((v[y * n + x] - lo) / (hi - lo)).clamp(0.0, 1.0);
            let g = (t * 255.0) as u8;
            let k = ((n - 1 - y) * n + x) * 3;
            out[k] = g;
            out[k + 1] = g;
            out[k + 2] = g;
        }
    }
    out
}

/// Marks the layer's cell-centre lines (red dots every 4th pixel) on an image of a face grid.
fn mark_centres(img: &mut [u8], pts: &[Vec3], n: usize, cells: usize) {
    let xy: Vec<(f64, f64)> = pts
        .iter()
        .map(|d| {
            let (_, x, y) = cell_xy(*d, cells);
            (x - 0.5, y - 0.5)
        })
        .collect();
    for y in 0..n {
        for x in 0..n {
            let (cx, cy) = xy[y * n + x];
            let crosses = |a: f64, b: f64| libm::floor(a) != libm::floor(b);
            let on_x = x + 1 < n && crosses(cx, xy[y * n + x + 1].0);
            let on_y = y + 1 < n && crosses(cy, xy[(y + 1) * n + x].1);
            if (on_x && y % 4 == 0) || (on_y && x % 4 == 0) {
                let k = ((n - 1 - y) * n + x) * 3;
                img[k] = 255;
                img[k + 1] = 40;
                img[k + 2] = 40;
            }
        }
    }
}

/// Side by side images (each n x n) into one row.
fn row_of(imgs: &[Vec<u8>], n: usize) -> Vec<u8> {
    let mut row = vec![0u8; n * imgs.len() * n * 3];
    for (i, img) in imgs.iter().enumerate() {
        for y in 0..n {
            let dst = (y * n * imgs.len() + i * n) * 3;
            row[dst..dst + n * 3].copy_from_slice(&img[y * n * 3..(y + 1) * n * 3]);
        }
    }
    row
}

/// The strip statistics of a scalar grid on a face grid: the four-fold alignment of its gradient with the face axes (`sum |g|^2 cos 4 theta / sum |g|^2`),
/// and the phase modulation of its across-line gradient energy: `|g_x|^2` binned by the x phase in the layer cell (16 bins) and `|g_y|^2` by the
/// y phase, the highest bin over the mean, and the phase of that bin (0 = a cell-centre line).
fn strip_stats(v: &[f64], pts: &[Vec3], n: usize, cells: usize) -> (f64, f64, f64, f64) {
    let mut num = 0.0;
    let mut den = 0.0;
    let mut bx = [0.0f64; 16];
    let mut by = [0.0f64; 16];
    for y in 1..n - 1 {
        for x in 1..n - 1 {
            let gx = v[y * n + x + 1] - v[y * n + x - 1];
            let gy = v[(y + 1) * n + x] - v[(y - 1) * n + x];
            let g2 = gx * gx + gy * gy;
            if !g2.is_finite() {
                continue;
            }
            let th = libm::atan2(gy, gx);
            num += g2 * libm::cos(4.0 * th);
            den += g2;
            let (_, cx, cy) = cell_xy(pts[y * n + x], cells);
            let px = (cx - 0.5) - libm::floor(cx - 0.5);
            let py = (cy - 0.5) - libm::floor(cy - 0.5);
            bx[((px * 16.0) as usize).min(15)] += gx * gx;
            by[((py * 16.0) as usize).min(15)] += gy * gy;
        }
    }
    let modu = |b: &[f64; 16]| {
        let mean = b.iter().sum::<f64>() / 16.0;
        let (k, mx) = b.iter().enumerate().fold((0, 0.0), |a, (k, v)| if *v > a.1 { (k, *v) } else { a });
        (if mean > 0.0 { mx / mean } else { f64::NAN }, (k as f64 + 0.5) / 16.0)
    };
    let (mx, kx) = modu(&bx);
    let (my, _ky) = modu(&by);
    (if den > 0.0 { num / den } else { f64::NAN }, mx, my, kx)
}

/// The places of the flight frames: the ground point the frame's centre pixel sees (or under the camera when the ray misses).
fn frame_places(world: &WorldTerrain, text: &str, cfg: &Cfg, frames: &[&str]) -> Result<Vec<(String, Vec3)>, String> {
    let lr = variant("r2noise", text, world, cfg.seed, true)?;
    let field = world.spike166_field(lr)?;
    let mut out = Vec::new();
    for fr in frames {
        let (p, f, u, alt) = frame_camera(fr)?;
        let hit = ray_hit(&field, p, f.normalized()).unwrap_or(p.normalized());
        let (lat, lon) = hit.lat_lon();
        let (cells, _) = field.layer_cells_and_sea().ok_or("no layer")?;
        let (face, x, y) = cell_xy(hit, cells);
        let under = p.normalized();
        let alt_m = p.length() - R - planet_generators::height::HeightField::height(&field, under);
        eprintln!(
            "frame {fr}: camera alt {alt:.1} m (path) / {alt_m:.1} m (field); look point lat {:.6} lon {:.6} face {face} cell x {x:.3} y {y:.3}, {:.0} m away; up.radial {:.4}",
            lat.to_degrees(),
            lon.to_degrees(),
            (hit * (R) - p).length(),
            u.normalized().dot(p.normalized())
        );
        out.push((format!("f{fr}"), hit));
    }
    Ok(out)
}

/// E1 step 0 (b): the slope source. For each place: face-aligned crops of the pre-relief slope driver, the rock weight and the drawn ground for the
/// plain-read slope (variant A) and the smoothed-read slope (variant B), their strip statistics, and a sheet.
fn strips(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let n = 512usize;
    let step: f64 = std::env::var("STRIP_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.5);
    let mut pl = frame_places(world, text, cfg, &["12418", "13341", "51129"])?;
    pl.extend(places(&cfg.regions)?.into_iter().filter(|p| p.0 == "f47911" || p.0 == "piedmont"));
    let mut report = String::from("Face-aligned 768 m squares at 1.5 m around each place (x along the face's u axis). align: sum |g|^2 cos 4theta / sum |g|^2 of the field's gradient (0 isotropic, 1 all along the face axes); mod x / mod y: the across-line gradient energy binned by the phase in the layer cell (16 bins), highest bin over the mean (1 flat); peak: the phase of the highest x bin (0 or 1 = a cell-centre line, 0.5 = a cell edge).\n\n| place | variant | field | align | mod x | mod y | peak phase |\n|---|---|---|---|---|---|---|\n");
    let mut sheet: Vec<Vec<u8>> = Vec::new();
    for (pname, d) in &pl {
        let (pts, _, _, _, _) = face_grid(*d, n, step);
        let mut imgs = Vec::new();
        for vname in names {
            let lr = variant(vname, text, world, cfg.seed, true)?;
            let field = world.spike166_field(lr)?;
            let (cells, _) = field.layer_cells_and_sea().ok_or("no layer")?;
            let rows = par_map(pts.len(), cfg.threads, |k| {
                let dbg = field.relief_r2_debug(pts[k]);
                let pr = field.relief_probe(pts[k]);
                (dbg, pr.h, pr.h_pre)
            });
            let slope: Vec<f64> = rows.iter().map(|r| r.0.as_ref().map_or(f64::NAN, |x| x.0)).collect();
            let rock: Vec<f64> = rows.iter().map(|r| r.0.as_ref().map_or(f64::NAN, |x| x.2.first().copied().unwrap_or(0.0))).collect();
            let curv: Vec<f64> = rows.iter().map(|r| r.0.as_ref().map_or(f64::NAN, |x| x.1)).collect();
            let h: Vec<f64> = rows.iter().map(|r| r.1).collect();
            let hpre: Vec<f64> = rows.iter().map(|r| r.2).collect();
            let rel: Vec<f64> = h.iter().zip(&hpre).map(|(a, b)| a - b).collect();
            for (fname, v) in [("slope", &slope), ("curvature", &curv), ("rock weight", &rock), ("relief", &rel), ("drawn", &h)] {
                let (al, mx, my, pk) = strip_stats(v, &pts, n, cells);
                report.push_str(&format!("| {pname} | {vname} | {fname} | {al:+.3} | {mx:.2} | {my:.2} | {pk:.2} |\n"));
            }
            let mut hs = stretch(hillshade_high(&h, n, step));
            let mut sl = grey(&slope, n, 10.0, 45.0);
            let mut rk = grey(&rock, n, 0.0, 1.0);
            mark_centres(&mut sl, &pts, n, cells);
            mark_centres(&mut rk, &pts, n, cells);
            write_png(&cfg.out.join(format!("strip-{pname}-{}-hill.png", vname.replace(['+', '='], "_"))), n, n, &hs)?;
            mark_centres(&mut hs, &pts, n, cells);
            imgs.push(hs);
            imgs.push(sl);
            imgs.push(rk);
            eprintln!("strips {pname} {vname} done");
        }
        let row = row_of(&imgs, n);
        write_png(&cfg.out.join(format!("strips-{pname}.png")), n * imgs.len(), n, &row)?;
        sheet.push(row);
    }
    std::fs::write(cfg.out.join("strips.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// E1 step 0 (b): the strip statistics over random land points of every region (each point's 5-point stencil 1.5 m apart along the face axes):
/// the across-line gradient energy of the slope driver and the rock weight by phase.
fn strips_regions(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let per = 40_000usize;
    let mut report = format!("{per} random points a region (rock weight or slope driver defined); per point a 5-point face-axis stencil 1.5 m apart; mod: the across-line gradient energy binned by the phase in the layer cell (16 bins), highest bin over the mean; centre share: the energy in the 4 bins around a cell-centre line over 4/16; align: the four-fold alignment of the gradient\n\n| variant | region | field | align | mod x | mod y | centre-line share x / y |\n|---|---|---|---|---|---|---|\n");
    for vname in names {
        let lr = variant(vname, text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr)?;
        let (cells, _) = field.layer_cells_and_sea().ok_or("no layer")?;
        for b in &boxes(&cfg.regions)? {
            let pts = box_points(b, per, 0x7374);
            let rows = par_map(pts.len(), cfg.threads, |k| {
                let d = pts[k];
                let (f, s, t) = direction_to_face(&TangentWarp, d);
                let e = 1.5 / (R * core::f64::consts::FRAC_PI_4);
                let at = |ds: f64, dt: f64| field.relief_r2_debug(face_to_direction(&TangentWarp, f, s + ds, t + dt));
                let c = at(0.0, 0.0)?;
                let (xp, xm, yp, ym) = (at(e, 0.0)?, at(-e, 0.0)?, at(0.0, e)?, at(0.0, -e)?);
                let w = |r: &(f64, f64, Vec<f64>)| r.2.first().copied().unwrap_or(0.0);
                let (_, cx, cy) = cell_xy(d, cells);
                Some((c.0, xp.0 - xm.0, yp.0 - ym.0, w(&xp) - w(&xm), w(&yp) - w(&ym), cx, cy))
            });
            for (fname, sel) in [("slope", 0usize), ("rock weight", 1usize)] {
                let (mut bx, mut by) = ([0.0f64; 16], [0.0f64; 16]);
                let (mut num, mut den) = (0.0, 0.0);
                for r in rows.iter().flatten() {
                    let (gx, gy) = if sel == 0 { (r.1, r.2) } else { (r.3, r.4) };
                    if !(gx.is_finite() && gy.is_finite()) {
                        continue;
                    }
                    let px = (r.5 - 0.5) - libm::floor(r.5 - 0.5);
                    let py = (r.6 - 0.5) - libm::floor(r.6 - 0.5);
                    bx[((px * 16.0) as usize).min(15)] += gx * gx;
                    by[((py * 16.0) as usize).min(15)] += gy * gy;
                    let th = libm::atan2(gy, gx);
                    num += (gx * gx + gy * gy) * libm::cos(4.0 * th);
                    den += gx * gx + gy * gy;
                }
                let stat = |b: &[f64; 16]| {
                    let tot: f64 = b.iter().sum();
                    let mx = b.iter().cloned().fold(0.0, f64::max);
                    let centre = b[0] + b[1] + b[14] + b[15];
                    (mx / (tot / 16.0), centre / tot * 4.0)
                };
                let (mx, cxs) = stat(&bx);
                let (my, cys) = stat(&by);
                report.push_str(&format!(
                    "| {vname} | {} | {fname} | {:+.3} | {mx:.2} | {my:.2} | {cxs:.2} / {cys:.2} |\n",
                    b.0,
                    if den > 0.0 { num / den } else { f64::NAN }
                ));
            }
            eprintln!("strips-regions {vname} {} done", b.0);
        }
    }
    std::fs::write(cfg.out.join("strips-regions.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// E1 step 0 (a): the shore fade's counts per variant and region. The first variant is the reference of the wet test (its halo weights are compared
/// with every other variant's at the coast points).
fn shore(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let bx = boxes(&cfg.regions)?;
    let per = 400_000usize;
    let mut report = format!("{per} random points a region. Lake zone: a bowl cell within 2 cells (reach weight > 0, the nearest bowl's lake). rim: lake-zone points with h_pre at or above the level; bind: the net acted (h_pre >= level, the faded ground under it; for the round-1 guard: the guard acted); lift: in a bowl cell, h_pre under the level and the drawn ground above it. Coast: h_pre 0 to 20 m above the sea; flat coast: 0.05 to 2 m. cross: the drawn ground and h_pre on different sides of the sea. faded land: land points (h_pre > sea) with fade < 0.5. steep rim: rim points with the pre-relief slope over 20 deg. A/Anom: the most negative relief over the nominal amplitude.\n\n| variant | region | lake zone | rim | rim binds (steep) | worst rim cut m | bowl pts | lifts | coast | flat coast | coast binds (flat) | worst coast cut m | cross | faded land % | max -rel/A_nom | max -rel/A_bnd | max -rel/A_neg / rel/A_pos (over) | reach edge pts / step > 5 cm / worst step m | h_pre vs B+L sea flips | relief share coast / flat coast |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    let mut wet = String::from("\n\nWet test: the halo weight (GEN-205) at coast points (h_pre within -5..30 m of the sea, and lake-zone points) against the first variant's.\n\n| variant | region | points | weight differs | max |dw| |\n|---|---|---|---|---|\n");
    let mut ref_w: Vec<Vec<(Vec3, f64)>> = Vec::new();
    for (vi, vname) in names.iter().enumerate() {
        let lr = variant(vname, text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr)?;
        let (_, sea) = field.layer_cells_and_sea().ok_or("no layer")?;
        for (bi, b) in bx.iter().enumerate() {
            let pts = box_points(b, per, 0x6775);
            let probes = par_map(pts.len(), cfg.threads, |k| field.relief_probe(pts[k]));
            let (mut zone, mut rim, mut rim_bind, mut rim_bind_steep, mut worst_rim, mut bowl, mut lifts) = (0, 0, 0, 0, 0.0f64, 0, 0);
            let (mut coast, mut flat, mut cbind, mut cbind_flat, mut worst_c, mut cross, mut land, mut faded) =
                (0, 0, 0, 0, 0.0f64, 0, 0, 0);
            let (mut rn, mut rb) = (0.0f64, 0.0f64);
            // E1 step 0b: the relief against the proven bounds; the reach edge's step; the land split
            let (mut rneg, mut rpos, mut over) = (0.0f64, 0.0f64, 0usize);
            let (mut edge, mut edge_step, mut worst_step) = (0usize, 0usize, 0.0f64);
            let (mut crease_cross, mut share_sum, mut share_n, mut share_flat, mut share_flat_n) = (0usize, 0.0f64, 0usize, 0.0f64, 0usize);
            let mut rim_bind_reach = 0;
            let mut wet_pts: Vec<Vec3> = Vec::new();
            for (k, p) in probes.iter().enumerate() {
                if !p.h.is_finite() {
                    continue;
                }
                if p.lake_wr > 0.0 && p.lake_level.is_finite() {
                    zone += 1;
                    if p.h_pre >= p.lake_level {
                        rim += 1;
                        if p.h_nonet < p.lake_level {
                            rim_bind += 1;
                            if p.lake_wr < 1.0 {
                                rim_bind_reach += 1;
                            }
                            worst_rim = worst_rim.max(p.lake_level - p.h_nonet);
                            let steep = field.relief_r2_debug(pts[k]).is_some_and(|x| x.0 > 20.0);
                            if steep {
                                rim_bind_steep += 1;
                            }
                        }
                    }
                    if p.in_bowl {
                        bowl += 1;
                        if p.h_pre < p.lake_level && p.h > p.lake_level + 1e-9 {
                            lifts += 1;
                        }
                    }
                    wet_pts.push(pts[k]);
                }
                let x = p.h_pre - sea;
                if (0.0..20.0).contains(&x) {
                    coast += 1;
                    let fl = (0.05..2.0).contains(&x);
                    if fl {
                        flat += 1;
                    }
                    if p.h_nonet < sea {
                        cbind += 1;
                        worst_c = worst_c.max(sea - p.h_nonet);
                        if fl {
                            cbind_flat += 1;
                        }
                    }
                }
                if (-5.0..30.0).contains(&x) && wet_pts.last() != Some(&pts[k]) {
                    wet_pts.push(pts[k]);
                }
                if (p.h < sea) != (p.h_pre < sea) {
                    cross += 1;
                }
                if x > 0.0 && p.relief != 0.0 {
                    land += 1;
                    if p.fade < 0.5 {
                        faded += 1;
                    }
                }
                if p.a_neg.is_finite() && p.relief != 0.0 {
                    if p.relief < 0.0 && p.a_neg > 0.0 {
                        rneg = rneg.max(-p.relief / p.a_neg);
                    }
                    if p.relief > 0.0 && p.a_pos > 0.0 {
                        rpos = rpos.max(p.relief / p.a_pos);
                    }
                    if p.relief < -p.a_neg * (1.0 + 1e-9) || p.relief > p.a_pos * (1.0 + 1e-9) {
                        over += 1;
                    }
                }
                if p.lake_d.is_finite() && (1.9..2.0).contains(&p.lake_d) && p.h_pre >= p.lake_level {
                    edge += 1;
                    let xl = p.h_pre - p.lake_level;
                    let t = (xl / p.band_m).clamp(0.0, 1.0);
                    let phi = t * t * (3.0 - 2.0 * t);
                    let ts = ((p.h_pre - sea) / p.band_m).clamp(0.0, 1.0);
                    let s_sea = ts * ts * (3.0 - 2.0 * ts);
                    let step = (1.0 - phi) * s_sea * p.relief.abs();
                    worst_step = worst_step.max(step);
                    if step > 0.05 {
                        edge_step += 1;
                    }
                }
                if p.h0.is_finite() {
                    if (p.h_pre < sea) != (p.h0 < sea) {
                        crease_cross += 1;
                    }
                    if (0.0..20.0).contains(&x) {
                        share_sum += p.split;
                        share_n += 1;
                        if (0.05..2.0).contains(&x) {
                            share_flat += p.split;
                            share_flat_n += 1;
                        }
                    }
                }
                if p.relief < 0.0 && x > 0.0 {
                    if p.a_nom > 0.0 {
                        rn = rn.max(-p.relief / p.a_nom);
                    }
                    if p.a_bnd > 0.0 {
                        rb = rb.max(-p.relief / p.a_bnd);
                    }
                }
            }
            report.push_str(&format!(
                "| {vname} | {} | {zone} | {rim} | {rim_bind} ({rim_bind_steep}; {rim_bind_reach} reach<1) | {worst_rim:.2} | {bowl} | {lifts} | {coast} | {flat} | {cbind} ({cbind_flat}) | {worst_c:.2} | {cross} | {:.1} | {rn:.2} | {rb:.2} | {rneg:.3} / {rpos:.3} ({over}) | {edge} / {edge_step} / {worst_step:.2} | {crease_cross} | {:.3} / {:.3} |\n",
                b.0,
                100.0 * faded as f64 / land.max(1) as f64,
                share_sum / share_n.max(1) as f64,
                share_flat / share_flat_n.max(1) as f64
            ));
            eprintln!("shore {vname} {}: rim {rim} binds {rim_bind}, lifts {lifts}, coast {coast} binds {cbind}", b.0);
            // the wet test: halo weights at the coast and lake points
            wet_pts.truncate(20_000);
            let ws = par_map(wet_pts.len(), cfg.threads, |k| field.halo_weight_at(wet_pts[k]));
            if vi == 0 {
                ref_w.push(wet_pts.iter().cloned().zip(ws).collect());
            } else {
                let r = &ref_w[bi];
                // compare at the reference's points
                let rw = par_map(r.len(), cfg.threads, |k| field.halo_weight_at(r[k].0));
                let mut diff = 0;
                let mut mx = 0.0f64;
                for (a, (_, b2)) in rw.iter().zip(r) {
                    let d = (a - b2).abs();
                    if d > 0.0 {
                        diff += 1;
                        mx = mx.max(d);
                    }
                }
                wet.push_str(&format!("| {vname} | {} | {} | {diff} | {mx:.3} |\n", b.0, r.len()));
            }
        }
    }
    report.push_str(&wet);
    std::fs::write(cfg.out.join("shore.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// E1 Stop A (tasks 2.2, 2.3, departure (i)): GEN-234's counts with steep rims and flat coasts apart, post-net cuts, binds per 10^6 land points;
/// the split `f` against the first variant's bits (pin on/off) and against the other read of `B + L`; the wet test against the first variant.
fn shore_a(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let bx = boxes(&cfg.regions)?;
    let per: usize = std::env::var("PLANET_PROBE_PER").ok().and_then(|v| v.parse().ok()).unwrap_or(400_000);
    let mut report = format!("{per} random points a region (salt 0x6775, step 0b's). land: h_pre >= sea. rim: lake zone (w_r > 0) with h_pre >= level; steep: pre-relief slope driver over 20 deg. bind: before the net, h_pre >= level and the faded ground under it. cut: after the net, h_pre >= level and the drawn ground under it (lake: w_r = 1 and w_r < 1 apart). lift: a bowl-cell point with h_pre under the level drawn above it. coast: h_pre 0-20 m over the sea; flat coast 0.05-2 m; steep coast: coast with slope over 20 deg. f differs: points whose split share differs in bits from the first variant's. abs(f - f_alt): against the other read of B + L (plain vs halo-blended), coast points.\n\n| variant | region | land | rims steep / flat | rim binds steep / flat (worst m) | lake cuts w_r=1 / w_r<1 (worst m) | bowl pts / lifts | coast flat / steep | coast binds flat / steep / all (worst m) | sea cuts | binds per 10^6 land | f differs | max abs f - f_alt (coast) | relief share f / f_alt mean (coast) / f flat coast | max abs crease where f = 1 |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    let mut wet = String::from("\n\nWet test: the halo weight (GEN-205) at coast points (h_pre within -5..30 m of the sea) and lake-zone points, against the first variant's (bits).\n\n| variant | region | points | weight differs | max abs dw |\n|---|---|---|---|---|\n");
    let mut ref_w: Vec<Vec<(Vec3, f64)>> = Vec::new();
    let mut ref_f: Vec<Vec<u64>> = Vec::new();
    for (vi, vname) in names.iter().enumerate() {
        let lr = variant(vname, text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr)?;
        let (_, sea) = field.layer_cells_and_sea().ok_or("no layer")?;
        for (bi, b) in bx.iter().enumerate() {
            let pts = box_points(b, per, 0x6775);
            let probes = par_map(pts.len(), cfg.threads, |k| field.relief_probe(pts[k]));
            // the slope driver where it classifies (rims, coast)
            let need: Vec<usize> = (0..probes.len())
                .filter(|&k| {
                    let p = &probes[k];
                    let x = p.h_pre - sea;
                    (p.lake_wr > 0.0 && p.lake_level.is_finite() && p.h_pre >= p.lake_level) || (0.0..20.0).contains(&x)
                })
                .collect();
            let sl = par_map(need.len(), cfg.threads, |k| field.relief_r2_debug(pts[need[k]]).map_or(f64::NAN, |x| x.0));
            let mut slope = vec![f64::NAN; probes.len()];
            for (k, &i) in need.iter().enumerate() {
                slope[i] = sl[k];
            }
            let (mut land, mut rim_s, mut rim_f, mut rb_s, mut rb_f, mut worst_rb) = (0usize, 0usize, 0usize, 0usize, 0usize, 0.0f64);
            let (mut lc_full, mut lc_part, mut worst_lc, mut bowl, mut lifts) = (0usize, 0usize, 0.0f64, 0usize, 0usize);
            let (mut c_flat, mut c_steep, mut cb_flat, mut cb_steep, mut cb_all, mut worst_cb, mut sea_cut) =
                (0usize, 0usize, 0usize, 0usize, 0usize, 0.0f64, 0usize);
            let mut binds = 0usize;
            let (mut dfmax, mut fs, mut fas, mut fcount, mut ff, mut ffn) = (0.0f64, 0.0f64, 0.0f64, 0usize, 0.0f64, 0usize);
            let mut cmax = 0.0f64;
            let mut fbits = Vec::with_capacity(probes.len());
            let mut wet_pts: Vec<Vec3> = Vec::new();
            for (k, p) in probes.iter().enumerate() {
                fbits.push(p.split.to_bits());
                if !p.h.is_finite() {
                    continue;
                }
                let x = p.h_pre - sea;
                let steep = slope[k] > 20.0;
                let is_land = x >= 0.0;
                if is_land {
                    land += 1;
                    if p.split >= 1.0 {
                        cmax = cmax.max(p.crease.abs());
                    }
                }
                let mut bound = false;
                let in_zone = p.lake_wr > 0.0 && p.lake_level.is_finite();
                if in_zone {
                    if p.h_pre >= p.lake_level {
                        if steep {
                            rim_s += 1
                        } else {
                            rim_f += 1
                        }
                        if p.h_nonet < p.lake_level {
                            bound = true;
                            if steep {
                                rb_s += 1
                            } else {
                                rb_f += 1
                            }
                            worst_rb = worst_rb.max(p.lake_level - p.h_nonet);
                        }
                        if p.h < p.lake_level {
                            if p.lake_wr >= 1.0 {
                                lc_full += 1
                            } else {
                                lc_part += 1
                            }
                            worst_lc = worst_lc.max(p.lake_level - p.h);
                        }
                    }
                    if p.in_bowl {
                        bowl += 1;
                        if p.h_pre < p.lake_level && p.h > p.lake_level + 1e-9 {
                            lifts += 1;
                        }
                    }
                    wet_pts.push(pts[k]);
                }
                if (0.0..20.0).contains(&x) {
                    let fl = (0.05..2.0).contains(&x);
                    if fl {
                        c_flat += 1
                    }
                    if steep {
                        c_steep += 1
                    }
                    if p.h_nonet < sea {
                        bound = true;
                        cb_all += 1;
                        if fl {
                            cb_flat += 1
                        }
                        if steep {
                            cb_steep += 1
                        }
                        worst_cb = worst_cb.max(sea - p.h_nonet);
                    }
                    if p.split.is_finite() && p.split_alt.is_finite() {
                        dfmax = dfmax.max((p.split - p.split_alt).abs());
                        fs += p.split;
                        fas += p.split_alt;
                        fcount += 1;
                        if fl {
                            ff += p.split;
                            ffn += 1;
                        }
                    }
                }
                if is_land && p.h < sea {
                    sea_cut += 1;
                }
                if bound && is_land {
                    binds += 1;
                }
                if (-5.0..30.0).contains(&x) && wet_pts.last() != Some(&pts[k]) {
                    wet_pts.push(pts[k]);
                }
            }
            let fdiff = if vi == 0 {
                ref_f.push(fbits);
                "ref".to_string()
            } else {
                ref_f[bi].iter().zip(&fbits).filter(|(a, b2)| a != b2).count().to_string()
            };
            report.push_str(&format!(
                "| {vname} | {} | {land} | {rim_s} / {rim_f} | {rb_s} / {rb_f} ({worst_rb:.3}) | {lc_full} / {lc_part} ({worst_lc:.3}) | {bowl} / {lifts} | {c_flat} / {c_steep} | {cb_flat} / {cb_steep} / {cb_all} ({worst_cb:.3}) | {sea_cut} | {:.2} | {fdiff} | {dfmax:.3e} | {:.4} / {:.4} / {:.4} | {cmax:.3e} |\n",
                b.0,
                1e6 * binds as f64 / land.max(1) as f64,
                fs / fcount.max(1) as f64,
                fas / fcount.max(1) as f64,
                ff / ffn.max(1) as f64
            ));
            eprintln!("shore-a {vname} {}: land {land} binds {binds} lifts {lifts}", b.0);
            wet_pts.truncate(20_000);
            let ws = par_map(wet_pts.len(), cfg.threads, |k| field.halo_weight_at(wet_pts[k]));
            if vi == 0 {
                ref_w.push(wet_pts.iter().cloned().zip(ws).collect());
            } else {
                let r = &ref_w[bi];
                let rw = par_map(r.len(), cfg.threads, |k| field.halo_weight_at(r[k].0));
                let (mut diff, mut mx) = (0usize, 0.0f64);
                for (a, (_, b2)) in rw.iter().zip(r) {
                    if a.to_bits() != b2.to_bits() {
                        diff += 1;
                        mx = mx.max((a - b2).abs());
                    }
                }
                wet.push_str(&format!("| {vname} | {} | {} | {diff} | {mx:.3} |\n", b.0, r.len()));
            }
        }
    }
    report.push_str(&wet);
    let name = std::env::var("PLANET_PROBE_NAME").unwrap_or_else(|_| "shore-a".into());
    std::fs::write(cfg.out.join(format!("{name}.md")), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// E1 step 0 (c): the dimples: crops at the frames 38661 and 48076 with the round-2 local pin and with pin = 0; the pin's difference field, its
/// local minima's distance to the nearest layer cell centre and their spacing; and the frame's own dimple pixels projected to the ground.
fn dimples(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let n = 512usize;
    let step = 1.0;
    let pl = frame_places(world, text, cfg, &["38661", "48076"])?;
    let mut report = String::new();
    // the frame's dimples (pixel positions read off frame-38661-clean.png by eye)
    let px38661: [(f64, f64); 7] =
        [(557.0, 218.0), (930.0, 245.0), (570.0, 385.0), (395.0, 445.0), (218.0, 508.0), (800.0, 545.0), (1255.0, 372.0)];
    {
        let lr = variant(names[0], text, world, cfg.seed, true)?;
        let field = world.spike166_field(lr)?;
        let (cells, _) = field.layer_cells_and_sea().ok_or("no layer")?;
        let (p, f, u, _) = frame_camera("38661")?;
        report.push_str("Frame 38661: dimple pixels projected to the ground (vertical fov 60 deg, 1280 x 720), their phase in the layer cell (0 = a cell centre) and the distance to the nearest centre in metres\n\n| pixel | lat | lon | phase x | phase y | to centre m |\n|---|---|---|---|---|---|\n");
        let cell_m = R * core::f64::consts::FRAC_PI_2 / cells as f64;
        let mut hits = Vec::new();
        for (px, py) in px38661 {
            if let Some(h) = ray_hit(&field, p, pixel_ray(f, u, px, py)) {
                let (_, x, y) = cell_xy(h, cells);
                let (fx, fy) = (x - 0.5 - libm::round(x - 0.5), y - 0.5 - libm::round(y - 0.5));
                let (lat, lon) = h.lat_lon();
                report.push_str(&format!(
                    "| {px:.0},{py:.0} | {:.6} | {:.6} | {fx:+.2} | {fy:+.2} | {:.1} |\n",
                    lat.to_degrees(),
                    lon.to_degrees(),
                    libm::sqrt(fx * fx + fy * fy) * cell_m
                ));
                hits.push(h);
            }
        }
        let mut nn = Vec::new();
        for (i, a) in hits.iter().enumerate() {
            let m = hits.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, b)| (*a - *b).length() * R).fold(f64::INFINITY, f64::min);
            nn.push(m);
        }
        report.push_str(&format!(
            "\nNearest-neighbour spacing of the projected dimples (m): {:?}; layer cell {cell_m:.1} m\n\n",
            nn.iter().map(|x| (x * 10.0).round() / 10.0).collect::<Vec<_>>()
        ));
    }
    report.push_str("| place | variant | pin field RMS m | minima under -0.1 m | mean distance to a centre (cells) | share within 0.1 cell | median NN spacing m |\n|---|---|---|---|---|---|---|\n");
    for (pname, d) in &pl {
        let (pts, _, _, _, _) = face_grid(*d, n, step);
        let mut hs: Vec<Vec<f64>> = Vec::new();
        let mut imgs = Vec::new();
        let mut cells = 0;
        for vname in names {
            let lr = variant(vname, text, world, cfg.seed, true)?;
            let field = world.spike166_field(lr)?;
            cells = field.layer_cells_and_sea().ok_or("no layer")?.0;
            let h = par_map(pts.len(), cfg.threads, |k| field.relief_probe(pts[k]).h);
            let mut img = hillshade(&h, n, step);
            write_png(&cfg.out.join(format!("dimple-{pname}-{}.png", vname.replace(['+', '='], "_"))), n, n, &img)?;
            mark_centres(&mut img, &pts, n, cells);
            imgs.push(img);
            hs.push(h);
        }
        // the pin's field: the first variant minus the second (pinned minus unpinned)
        let diff: Vec<f64> = hs[0].iter().zip(&hs[1]).map(|(a, b)| a - b).collect();
        let rms = libm::sqrt(diff.iter().map(|v| v * v).sum::<f64>() / diff.len() as f64);
        let mut minima = Vec::new();
        for y in 2..n - 2 {
            for x in 2..n - 2 {
                let v = diff[y * n + x];
                if v > -0.1 {
                    continue;
                }
                let mut is_min = true;
                for dy in -2i64..=2 {
                    for dx in -2i64..=2 {
                        if (dx, dy) != (0, 0) && diff[((y as i64 + dy) as usize) * n + (x as i64 + dx) as usize] < v {
                            is_min = false;
                        }
                    }
                }
                if is_min {
                    minima.push(y * n + x);
                }
            }
        }
        let dist: Vec<f64> = minima
            .iter()
            .map(|k| {
                let (_, x, y) = cell_xy(pts[*k], cells);
                let (fx, fy) = (x - 0.5 - libm::round(x - 0.5), y - 0.5 - libm::round(y - 0.5));
                libm::sqrt(fx * fx + fy * fy)
            })
            .collect();
        let mut nn: Vec<f64> = minima
            .iter()
            .map(|a| minima.iter().filter(|b| *b != a).map(|b| (pts[*a] - pts[*b]).length() * R).fold(f64::INFINITY, f64::min))
            .collect();
        nn.sort_by(f64::total_cmp);
        report.push_str(&format!(
            "| {pname} | {} minus {} | {rms:.3} | {} | {:.3} | {:.2} | {:.1} |\n",
            names[0],
            names[1],
            minima.len(),
            dist.iter().sum::<f64>() / dist.len().max(1) as f64,
            dist.iter().filter(|d| **d < 0.1).count() as f64 / dist.len().max(1) as f64,
            nn.get(nn.len() / 2).copied().unwrap_or(f64::NAN)
        ));
        let mut dimg = grey(&diff, n, -1.0, 1.0);
        mark_centres(&mut dimg, &pts, n, cells);
        imgs.push(dimg);
        write_png(&cfg.out.join(format!("dimples-{pname}.png")), n * imgs.len(), n, &row_of(&imgs, n))?;
    }
    std::fs::write(cfg.out.join("dimples.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// E1 step 0 (b): the cost of the slope source: one thread, a 180 x 180 grid at 2 m around f47911, warm, per variant (us a height).
fn slope_cost(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    cost(cfg, world, text, names)
}

/// A grey image stretched so its 1st and 99th percentiles span the range (steep crops otherwise shade nearly flat).
fn stretch(mut img: Vec<u8>) -> Vec<u8> {
    let mut v: Vec<u8> = img.iter().step_by(3).cloned().collect();
    v.sort_unstable();
    let (lo, hi) = (f64::from(v[v.len() / 100]), f64::from(v[v.len() * 99 / 100]).max(f64::from(v[v.len() / 100]) + 1.0));
    for x in img.iter_mut() {
        *x = (((f64::from(*x) - lo) / (hi - lo)).clamp(0.0, 1.0) * 255.0) as u8;
    }
    img
}

/// A hillshade with the sun 55 degrees up (azimuth 225): steep crops keep their texture instead of falling into shadow.
fn hillshade_high(h: &[f64], n: usize, step: f64) -> Vec<u8> {
    let (az, el) = (225f64.to_radians(), 55f64.to_radians());
    let sun = [libm::cos(el) * libm::sin(az), libm::cos(el) * libm::cos(az), libm::sin(el)];
    let mut out = vec![0u8; n * n * 3];
    for y in 0..n {
        for x in 0..n {
            let at = |a: usize, b: usize| h[b.min(n - 1) * n + a.min(n - 1)];
            let (xm, xp, ym, yp) = (x.saturating_sub(1), x + 1, y.saturating_sub(1), y + 1);
            let dx = (at(xp, y) - at(xm, y)) / ((xp.min(n - 1) - xm) as f64 * step);
            let dy = (at(x, yp) - at(x, ym)) / ((yp.min(n - 1) - ym) as f64 * step);
            let l = libm::sqrt(dx * dx + dy * dy + 1.0);
            let c = ((-dx * sun[0] - dy * sun[1] + sun[2]) / l).max(0.0);
            let v = (255.0 * c).min(255.0) as u8;
            let k = ((n - 1 - y) * n + x) * 3;
            out[k] = v;
            out[k + 1] = v;
            out[k + 2] = v;
        }
    }
    out
}

/// E1 step 0 (b): the slope's parts along a face-x line through the f13341 fin (0.25 m steps, 40 m), at the row 47.5 m south of the look point.
fn line(cfg: &Cfg, world: &WorldTerrain, text: &str, names: &[&str]) -> Result<(), String> {
    let pl = frame_places(world, text, cfg, &["13341"])?;
    let lr = variant(names[0], text, world, cfg.seed, true)?;
    let field = world.spike166_field(lr)?;
    let (cells, _) = field.layer_cells_and_sea().ok_or("no layer")?;
    let y_off: f64 = std::env::var("LINE_Y").ok().and_then(|v| v.parse().ok()).unwrap_or(-47.5);
    let (pts, _, _, _, _) = face_grid(pl[0].1, 2, 1.0);
    let _ = pts;
    let (f, s, t) = direction_to_face(&TangentWarp, pl[0].1);
    let k = R * core::f64::consts::FRAC_PI_4;
    println!("x_m | layer cell x | bake cell x | bake slope | layer plain |g| | layer smooth |g| | total plain deg | total smooth deg");
    for i in 0..160 {
        let x = -20.0 + 0.25 * i as f64;
        let d = face_to_direction(&TangentWarp, f, s + x / k, t + y_off / k);
        let Some((g, p, q, res)) = field.slope_parts(d) else { continue };
        let (_, cx, _) = cell_xy(d, cells);
        let (_, bx, _) = cell_xy(d, res as usize);
        let tp = (g + p).length();
        let ts = (g + q).length();
        println!(
            "{x:.2} | {cx:.3} | {bx:.3} | {:.4} | {:.4} | {:.4} | {:.2} | {:.2}",
            g.length(),
            p.length(),
            q.length(),
            libm::atan(tp).to_degrees(),
            libm::atan(ts).to_degrees()
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------
// S-Erosion-10 E1 step 0b (1): the residual four-fold alignment of the slope driver: which part carries it.

/// Four-fold alignment accumulator: `sum |g|^2 cos 4 theta`, `sum |g|^2 sin 4 theta`, `sum |g|^2`.
#[derive(Default, Clone, Copy)]
struct Al {
    c: f64,
    s: f64,
    e: f64,
}

impl Al {
    fn add(&mut self, gx: f64, gy: f64) {
        let e = gx * gx + gy * gy;
        if !e.is_finite() || e == 0.0 {
            return;
        }
        let th = libm::atan2(gy, gx);
        self.c += e * libm::cos(4.0 * th);
        self.s += e * libm::sin(4.0 * th);
        self.e += e;
    }
    fn txt(&self) -> String {
        if self.e > 0.0 {
            format!("{:+.3} ({:+.3})", self.c / self.e, self.s / self.e)
        } else {
            "-".into()
        }
    }
}

type AlignRow = (f64, [(f64, f64, f64, f64); 6], [[f64; 6]; 4], [f64; 4], (f64, f64), (f64, f64), u32, f64, f64, (i64, i64));

fn align(cfg: &Cfg, world: &WorldTerrain, text: &str, _names: &[&str]) -> Result<(), String> {
    let per = 40_000usize;
    let lr = variant("r2noise+pin=0+slope_read=1", text, world, cfg.seed, true)?;
    let field = world.spike166_field(lr)?;
    let main = world.spike166_field(None)?;
    let (cells, sea) = field.layer_cells_and_sea().ok_or("no layer")?;
    let nl = cells as f64;
    let mut report = format!(
        "{per} random land points a region (bake base over sea + 10 m). Four-fold alignment `sum |g|^2 cos 4 theta / sum |g|^2` (in brackets the sin 4 theta term) of each field's gradient; theta against the face's x axis (face frame) or east (geographic frame). Slope-of rows: the gradient (5-point stencil 1.5 m along the face axes) of the slope magnitude (the slope driver's form); grad rows: the vector itself. Node rows: central differences of stored values one cell apart (no read kernel; isotropic data gives 0 +- 0.02 there, synthetic check).\n\n| region | face | x axis from east deg | field | face frame | geographic frame |\n|---|---|---|---|---|---|\n"
    );
    for b in &boxes(&cfg.regions)? {
        let pts = box_points(b, per, 0x7374);
        let e = 1.5 / (R * core::f64::consts::FRAC_PI_4);
        let rows: Vec<Option<AlignRow>> = par_map(pts.len(), cfg.threads, |k| {
            let d = pts[k];
            if !(field.base_elevation(d) > sea + 10.0) {
                return None;
            }
            let (f, s, t) = direction_to_face(&TangentWarp, d);
            let dir = |ds: f64, dt: f64| face_to_direction(&TangentWarp, f, s + ds, t + dt);
            let xa = (dir(e, 0.0) - dir(-e, 0.0)).normalized();
            let ya = d.cross(xa).normalized();
            let (east, north) = east_north(d);
            let ang = libm::atan2(xa.dot(north), xa.dot(east)).to_degrees();
            let (g, p, q, bres) = field.slope_parts(d)?;
            let bsg = field.bspline_slope(d)?;
            let vf = |v: Vec3| (v.dot(xa), v.dot(ya), v.dot(east), v.dot(north));
            let sp = |ds: f64, dt: f64| -> Option<[f64; 6]> {
                let dd = dir(ds, dt);
                let (g, p, q, _) = field.slope_parts(dd)?;
                let bs = field.bspline_slope(dd)?;
                Some([(g + q).length(), g.length(), q.length(), (g + p).length(), (bs + q).length(), bs.length()])
            };
            let c5 = [sp(e, 0.0)?, sp(-e, 0.0)?, sp(0.0, e)?, sp(0.0, -e)?];
            let h = |ds: f64, dt: f64| planet_generators::height::HeightField::height(&main, dir(ds, dt));
            let ms = |ds: f64, dt: f64| {
                let gx = (h(ds + e, dt) - h(ds - e, dt)) / 3.0;
                let gy = (h(ds, dt + e) - h(ds, dt - e)) / 3.0;
                libm::sqrt(gx * gx + gy * gy)
            };
            let mslope = [ms(e, 0.0), ms(-e, 0.0), ms(0.0, e), ms(0.0, -e)];
            let (_, cx, cy) = cell_xy(d, cells);
            let (ci, cj) = (libm::floor(cx), libm::floor(cy));
            let node = |di: f64, dj: f64| {
                field.layer_change_plain(face_to_direction(
                    &TangentWarp,
                    f,
                    2.0 * (ci + di + 0.5) / nl - 1.0,
                    2.0 * (cj + dj + 0.5) / nl - 1.0,
                ))
            };
            let ln = (node(1.0, 0.0) - node(-1.0, 0.0), node(0.0, 1.0) - node(0.0, -1.0));
            let bc = 2.0 / f64::from(bres);
            let be = |ds: f64, dt: f64| field.base_elevation(dir(ds, dt));
            let bn = (be(bc, 0.0) - be(-bc, 0.0), be(0.0, bc) - be(0.0, -bc));
            Some((
                ang,
                [vf(g), vf(q), vf(p), vf(g + q), vf(bsg), vf(bsg + q)],
                c5,
                mslope,
                ln,
                bn,
                bres,
                node(0.0, 0.0),
                libm::atan((g + q).length()).to_degrees(),
                (ci as i64, cj as i64),
            ))
        });
        let mut names: Vec<&'static str> = Vec::new();
        let mut acc: Vec<(Al, Al)> = Vec::new();
        let mut put = |name: &'static str, fx: f64, fy: f64, gx: f64, gy: f64| {
            let k = match names.iter().position(|n| *n == name) {
                Some(k) => k,
                None => {
                    names.push(name);
                    acc.push((Al::default(), Al::default()));
                    names.len() - 1
                }
            };
            acc[k].0.add(fx, fy);
            acc[k].1.add(gx, gy);
        };
        let (mut angs, mut nang, mut bres) = (0.0, 0usize, 0u32);
        let (mut ph4, mut ph6, mut ph24) = (vec![0.0f64; 4], vec![0.0f64; 6], vec![0.0f64; 24]);
        for r in rows.iter().flatten() {
            let (ang, vs, c5, ms, ln, bn, br, l0, sdeg, cij) = r;
            for (m, bins) in [(4usize, &mut ph4), (6usize, &mut ph6), (24usize, &mut ph24)] {
                if ln.0.is_finite() && ln.1.is_finite() {
                    bins[(cij.0.rem_euclid(m as i64)) as usize] += ln.0 * ln.0;
                    bins[(cij.1.rem_euclid(m as i64)) as usize] += ln.1 * ln.1;
                }
            }
            angs += ang;
            nang += 1;
            bres = *br;
            let (ca, sa) = (libm::cos(ang.to_radians()), libm::sin(ang.to_radians()));
            let geo = |fx: f64, fy: f64| (fx * ca - fy * sa, fx * sa + fy * ca);
            let vnames = [
                "grad: bake base",
                "grad: layer change, smoothed read",
                "grad: layer change, plain read",
                "grad: bake + smoothed layer",
                "grad: B_s (bake B-spline)",
                "grad: B_s + L_s",
            ];
            for (name, v) in vnames.iter().zip(vs) {
                put(name, v.0, v.1, v.2, v.3);
            }
            let fields: [(&'static str, usize); 6] = [
                ("slope of: bake + smoothed layer (the driver)", 0),
                ("slope of: bake base alone", 1),
                ("slope of: smoothed layer alone", 2),
                ("slope of: bake + plain layer (GEN-188)", 3),
                ("slope of: B_s + L_s (GEN-231 driver)", 4),
                ("slope of: B_s alone", 5),
            ];
            for (name, i) in fields {
                let (fx, fy) = (c5[0][i] - c5[1][i], c5[2][i] - c5[3][i]);
                let (gx, gy) = geo(fx, fy);
                put(name, fx, fy, gx, gy);
            }
            let (fx, fy) = (ms[0] - ms[1], ms[2] - ms[3]);
            let (gx, gy) = geo(fx, fy);
            put("slope of: main's drawn ground", fx, fy, gx, gy);
            let (gx, gy) = geo(ln.0, ln.1);
            put("nodes: layer change (stored)", ln.0, ln.1, gx, gy);
            let by_change: &'static str = if *l0 < -2.0 {
                "nodes: layer change, cut over 2 m"
            } else if *l0 > 2.0 {
                "nodes: layer change, fill over 2 m"
            } else {
                "nodes: layer change, within 2 m"
            };
            put(by_change, ln.0, ln.1, gx, gy);
            let by_slope: &'static str = if *sdeg < 3.0 {
                "nodes: layer change, slope under 3 deg"
            } else if *sdeg < 15.0 {
                "nodes: layer change, slope 3-15 deg"
            } else {
                "nodes: layer change, slope over 15 deg"
            };
            put(by_slope, ln.0, ln.1, gx, gy);
            let (gx, gy) = geo(bn.0, bn.1);
            put("nodes: bake base (read at bake cells)", bn.0, bn.1, gx, gy);
        }
        let ang = angs / nang.max(1) as f64;
        for (k, n) in names.iter().enumerate() {
            report.push_str(&format!("| {} | {} | {ang:.1} | {n} | {} | {} |\n", b.0, b.1, acc[k].0.txt(), acc[k].1.txt()));
        }
        let modr = |b: &Vec<f64>| {
            let mean = b.iter().sum::<f64>() / b.len() as f64;
            b.iter().map(|v| format!("{:.2}", v / mean)).collect::<Vec<_>>().join(" ")
        };
        report.push_str(&format!("| {} | | | node gradient energy by cell index mod 4: {} | mod 6: {} | |\n", b.0, modr(&ph4), modr(&ph6)));
        report.push_str(&format!("| {} | | | mod 24: {} | | |\n", b.0, modr(&ph24)));
        report.push_str(&format!("| {} | | | (land points {nang}, bake res {bres}, layer cells {cells}) | | |\n", b.0));
        eprintln!("align {} done", b.0);
    }
    std::fs::write(cfg.out.join("align.md"), &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}

/// E1 step 0b (1): crops of the stored surface at two regions: hillshade of `B + L`, the slope driver (bake + smoothed layer, 0-45 deg) and the layer
/// change's own slope (0-30 deg), with the regional grid's cell edges (every 8 layer cells, red) and the bake's (every 6, blue) marked.
fn lattice(cfg: &Cfg, world: &WorldTerrain, text: &str, _names: &[&str]) -> Result<(), String> {
    let n = 400usize;
    let step = 7.5;
    let lr = variant("r2noise+pin=0+slope_read=1+shore=1+relief_scale=0", text, world, cfg.seed, true)?;
    let field = world.spike166_field(lr)?;
    let (cells, _) = field.layer_cells_and_sea().ok_or("no layer")?;
    for b in &boxes(&cfg.regions)? {
        if b.0 != "piedmont" && b.0 != "hills" {
            continue;
        }
        let d = face_to_direction(&TangentWarp, Face(b.1), 0.5 * (b.2 + b.3), 0.5 * (b.4 + b.5));
        let (pts, _, _, _, _) = face_grid(d, n, step);
        let vals = par_map(pts.len(), cfg.threads, |k| {
            let p = field.relief_probe(pts[k]);
            let (g, _, q, _) =
                field.slope_parts(pts[k]).unwrap_or((Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), 0));
            (p.h0, libm::atan((g + q).length()).to_degrees(), libm::atan(q.length()).to_degrees())
        });
        let h: Vec<f64> = vals.iter().map(|v| v.0).collect();
        let s: Vec<f64> = vals.iter().map(|v| v.1).collect();
        let l: Vec<f64> = vals.iter().map(|v| v.2).collect();
        let mut imgs = vec![hillshade(&h, n, step), grey(&s, n, 0.0, 45.0), grey(&l, n, 0.0, 30.0)];
        let xy: Vec<(f64, f64)> = pts
            .iter()
            .map(|d| {
                let (_, x, y) = cell_xy(*d, cells);
                (x, y)
            })
            .collect();
        for img in imgs.iter_mut().skip(1) {
            for y in 0..n {
                for x in 0..n {
                    let (cx, cy) = xy[y * n + x];
                    let crosses = |a: f64, b: f64, m: f64| libm::floor(a / m) != libm::floor(b / m);
                    for (m, col, every) in [(8.0, [255u8, 40, 40], 3usize), (6.0, [60u8, 120, 255], 7usize)] {
                        let on_x = x + 1 < n && crosses(cx, xy[y * n + x + 1].0, m);
                        let on_y = y + 1 < n && crosses(cy, xy[(y + 1) * n + x].1, m);
                        if (on_x && y % every == 0) || (on_y && x % every == 0) {
                            let k = ((n - 1 - y) * n + x) * 3;
                            img[k..k + 3].copy_from_slice(&col);
                        }
                    }
                }
            }
        }
        let row = row_of(&imgs, n);
        write_png(&cfg.out.join(format!("lattice-{}.png", b.0)), n * imgs.len(), n, &row)?;
        eprintln!("lattice {} done", b.0);
    }
    Ok(())
}
