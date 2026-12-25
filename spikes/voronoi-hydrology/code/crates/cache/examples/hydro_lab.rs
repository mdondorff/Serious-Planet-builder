//! Prototype workbench for investigating and solving grid-like artifacts in Serious-Planet-builder.
//! Runs on real seed-14 regions (`R1h_alpine` and `R3b_lowland`), caches exact K2/K3 inputs,
//! evaluates quantitative artifact + plausibility metrics, and renders per-stage PNG heightmaps/hillshades.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use planet_cache::global_store::class_inputs;
use planet_cache::metric_calibration::{
    lattice_excess_at, lattice_excess_concave_at, lattice_excess_convex_at,
};
use planet_cache::region_bake::{region_front_with, K5Rock, LOCAL_PER_REGIONAL};
use planet_cache::regions_file::{
    base_lattice, region_inputs_id, RegionEntry, RegionLayout, SEED_WORLD_RADIUS_M,
};
use planet_cache::window_reads::{
    band_rms, lattice_share, relief_percentiles, square_cells, ReadBox,
};
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::bake::flood::priority_flood_with;
use planet_generators::bake::k7::{k7_tile, K7Params, RegionField};
use planet_generators::bake::tile::{dequantise, quantise, TileGrid, TileId};
use planet_generators::bake::Grid;
use planet_generators::dump::Rgba;
use planet_generators::erosion_layer::kernel_read;
use planet_generators::global::read_elevation_c1;
use planet_generators::preview::{put_text, TEXT_CELL_W, TEXT_ROW_H};
use planet_generators::runoff::{discharge_weight, k5_erodibility, pet_mm, runoff_mm, K5_K_EXPONENT};
use planet_world_def::WorldDefinition;

const SEED: u64 = 14;
const SECONDS_PER_YEAR: f64 = 31_557_600.0;
const REGIONAL: usize = 12_288;
const MARGIN: usize = 128;

#[derive(Clone, Copy)]
struct TestRegion {
    name: &'static str,
    face: u8,
    // Tile-aligned regional box (2x2 production K7 tiles of 768 = 192x192 regional = 1536x1536 local)
    i0: usize,
    i1: usize,
    j0: usize,
    j1: usize,
}

const REGIONS: [TestRegion; 2] = [
    // Inside R1h (face 1, i=8056..8675, j=760..1379), tiles 87..88 x 8..9 (alpine mountains + deep valleys)
    TestRegion {
        name: "r1h_alpine",
        face: 1,
        i0: 8352,
        i1: 8543,
        j0: 768,
        j1: 959,
    },
    // Inside R3b (face 2, i=9968..10587, j=8304..8923), tiles 105..106 x 88..89 (rolling lowlands, worst X8)
    TestRegion {
        name: "r3b_lowland",
        face: 2,
        i0: 10080,
        i1: 10271,
        j0: 8448,
        j1: 8639,
    },
];

struct RegionCache {
    name: String,
    face: u8,
    ri0: usize,
    rj0: usize,
    rw: usize,
    rh: usize,
    reg_i0: usize,
    reg_j0: usize,
    reg_w: usize,
    reg_h: usize,
    lx0: usize,
    ly0: usize,
    lw: usize,
    lh: usize,
    dx_reg: f64,
    dx_loc: f64,
    // Regional window arrays (rw x rh)
    zb_reg: Vec<f64>,
    k_reg: Vec<f64>,
    uplift_reg: Vec<f32>,
    runoff_w_reg: Vec<f32>,
    // Local core arrays (lw x lh)
    b_loc: Vec<f64>,
}

fn write_f64_vec(path: &Path, v: &[f64]) {
    let mut bytes = Vec::with_capacity(v.len() * 8);
    for &x in v {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    fs::write(path, bytes).expect("write f64 vec");
}

fn read_f64_vec(path: &Path) -> Vec<f64> {
    let bytes = fs::read(path).expect("read f64 vec");
    bytes
        .chunks_exact(8)
        .map(|b| f64::from_le_bytes(b.try_into().unwrap()))
        .collect()
}

fn write_f32_vec(path: &Path, v: &[f32]) {
    let mut bytes = Vec::with_capacity(v.len() * 4);
    for &x in v {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    fs::write(path, bytes).expect("write f32 vec");
}

fn read_f32_vec(path: &Path) -> Vec<f32> {
    let bytes = fs::read(path).expect("read f32 vec");
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect()
}

fn build_or_load_cache(r: TestRegion, cache_root: &Path, threads: usize) -> RegionCache {
    let dir = cache_root.join(r.name);
    let ri0 = r.i0 - MARGIN;
    let rj0 = r.j0 - MARGIN;
    let rw = (r.i1 + MARGIN) - ri0 + 1;
    let rh = (r.j1 + MARGIN) - rj0 + 1;
    let reg_w = r.i1 - r.i0 + 1;
    let reg_h = r.j1 - r.j0 + 1;
    let lx0 = r.i0 * LOCAL_PER_REGIONAL;
    let ly0 = r.j0 * LOCAL_PER_REGIONAL;
    let lw = reg_w * LOCAL_PER_REGIONAL;
    let lh = reg_h * LOCAL_PER_REGIONAL;
    let dx_reg = SEED_WORLD_RADIUS_M * std::f64::consts::FRAC_PI_2 / REGIONAL as f64;
    let dx_loc = dx_reg / LOCAL_PER_REGIONAL as f64;

    if dir.join("b_loc.f64").exists() {
        return RegionCache {
            name: r.name.to_string(),
            face: r.face,
            ri0,
            rj0,
            rw,
            rh,
            reg_i0: r.i0,
            reg_j0: r.j0,
            reg_w,
            reg_h,
            lx0,
            ly0,
            lw,
            lh,
            dx_reg,
            dx_loc,
            zb_reg: read_f64_vec(&dir.join("zb_reg.f64")),
            k_reg: read_f64_vec(&dir.join("k_reg.f64")),
            uplift_reg: read_f32_vec(&dir.join("uplift_reg.f32")),
            runoff_w_reg: read_f32_vec(&dir.join("runoff_w_reg.f32")),
            b_loc: read_f64_vec(&dir.join("b_loc.f64")),
        };
    }

    fs::create_dir_all(&dir).expect("mkdir cache");
    let t0 = Instant::now();
    let layout = RegionLayout::PRODUCTION;
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, SEED);
    let entry = RegionEntry {
        name: r.name.to_string(),
        face: r.face,
        tiles_per_edge: layout.tiles_per_edge(),
        i0: 0,
        j0: 0,
        i1: 0,
        j1: 0,
    };
    let mut spec = entry.region_spec(
        &layout,
        SEED,
        SEED_WORLD_RADIUS_M,
        threads,
        region_inputs_id(&def, SEED),
        false,
    );
    spec.region = (r.i0, r.i1, r.j0, r.j1);
    spec.margin = MARGIN;
    spec.check().expect("spec check");

    let inputs = class_inputs(&def, SEED, threads);
    let lattice = base_lattice(&def, &spec, threads);
    inputs.lithology();
    let orography = inputs.orography();

    let face_id = Face(r.face);
    let dir_reg = |gi: usize, gj: usize| {
        let n = REGIONAL as f64;
        face_to_direction(
            &TangentWarp,
            face_id,
            2.0 * (gi as f64 + 0.5) / n - 1.0,
            2.0 * (gj as f64 + 0.5) / n - 1.0,
        )
    };
    let dir_loc = |gi: usize, gj: usize| {
        let n = (REGIONAL * LOCAL_PER_REGIONAL) as f64;
        face_to_direction(
            &TangentWarp,
            face_id,
            2.0 * (gi as f64 + 0.5) / n - 1.0,
            2.0 * (gj as f64 + 0.5) / n - 1.0,
        )
    };

    let nreg = rw * rh;
    let mut zb_reg = vec![0.0f64; nreg];
    let mut k_reg = vec![0.0f64; nreg];
    let mut uplift_reg = vec![0.0f32; nreg];
    let mut runoff_w_reg = vec![0.0f32; nreg];

    for j in 0..rh {
        for i in 0..rw {
            let c = j * rw + i;
            let d = dir_reg(ri0 + i, rj0 + j);
            let z = f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("base"));
            zb_reg[c] = z;
            let rk = inputs.carve_factor(d) * inputs.climate_k(d, z).k;
            k_reg[c] = k5_erodibility(rk, K5_K_EXPONENT);
            uplift_reg[c] = inputs.uplift_at(d) as f32;
            let pm = orography.precipitation_mm(d);
            let tc = orography.temperature_c(d);
            let ro = runoff_mm(pm, tc);
            runoff_w_reg[c] = discharge_weight(ro) as f32;
        }
    }

    let nloc = lw * lh;
    let mut b_loc = vec![0.0f64; nloc];
    let rows = lh.div_ceil(threads.max(1));
    std::thread::scope(|s| {
        for (t_idx, chunk) in b_loc.chunks_mut(rows * lw).enumerate() {
            let lat_ref = &lattice;
            s.spawn(move || {
                let y_start = t_idx * rows;
                for (k, val) in chunk.iter_mut().enumerate() {
                    let ly = y_start + k / lw;
                    let lx = k % lw;
                    let d = dir_loc(lx0 + lx, ly0 + ly);
                    *val = f64::from(read_elevation_c1(lat_ref, &TangentWarp, d).expect("b_loc"));
                }
            });
        }
    });

    write_f64_vec(&dir.join("zb_reg.f64"), &zb_reg);
    write_f64_vec(&dir.join("k_reg.f64"), &k_reg);
    write_f32_vec(&dir.join("uplift_reg.f32"), &uplift_reg);
    write_f32_vec(&dir.join("runoff_w_reg.f32"), &runoff_w_reg);
    write_f64_vec(&dir.join("b_loc.f64"), &b_loc);
    println!(
        "[cache] built {} ({}x{} reg, {}x{} loc) in {:.1}s",
        r.name,
        rw,
        rh,
        lw,
        lh,
        t0.elapsed().as_secs_f64()
    );

    RegionCache {
        name: r.name.to_string(),
        face: r.face,
        ri0,
        rj0,
        rw,
        rh,
        reg_i0: r.i0,
        reg_j0: r.j0,
        reg_w,
        reg_h,
        lx0,
        ly0,
        lw,
        lh,
        dx_reg,
        dx_loc,
        zb_reg,
        k_reg,
        uplift_reg,
        runoff_w_reg,
        b_loc,
    }
}

#[derive(Clone, Debug)]
struct SurfaceMetrics {
    label: String,
    x8: f64,
    x8_convex: f64,
    x8_concave: f64,
    fft_reg_lattice_share: f64, // 6..12 L-cells (~610..1220 m), isotropic = 0.222
    fft_loc_lattice_share: f64, // 2.5..6.5 L-cells (~255..660 m), isotropic = 0.222
    band_rms_reg: f64,
    band_rms_loc: f64,
    grad_grid_excess: f64,      // excess gradient alignment to 0/45/90 deg (0 = isotropic)
    relief_10km_p50: f64,
    relief_10km_p95: f64,
    relief_2km_p50: f64,
    relief_2km_p95: f64,
    basin_share_pct: f64,
    mean_fill_m: f64,
    p95_fill_m: f64,
}

fn gradient_grid_excess(z: &[f64], w: usize, h: usize, dx: f64) -> f64 {
    let mut aligned = 0usize;
    let mut total = 0usize;
    let min_slope = 0.015; // ignore dead-flat cells
    let tol_deg = 7.5; // 8 dirs * 15 deg = 120 deg -> 1/3 isotropic share
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            let c = y * w + x;
            if z[c] <= 0.0 {
                continue;
            }
            let gx = (z[c + 1] - z[c - 1]) / (2.0 * dx);
            let gy = (z[c + w] - z[c - w]) / (2.0 * dx);
            let mag = (gx * gx + gy * gy).sqrt();
            if mag < min_slope {
                continue;
            }
            total += 1;
            let ang = gy.atan2(gx).to_degrees().rem_euclid(45.0);
            if ang <= tol_deg || ang >= (45.0 - tol_deg) {
                aligned += 1;
            }
        }
    }
    if total == 0 {
        return 0.0;
    }
    let share = aligned as f64 / total as f64;
    let iso = (2.0 * tol_deg) / 45.0; // 1/3
    share / iso - 1.0
}

fn basin_metrics_reg(z_reg: &[f64], rw: usize, rh: usize, margin: usize, dx: f64) -> (f64, f64, f64) {
    let g = Grid::new(rw, rh, dx);
    let outlet = g.outlets(z_reg, 0.0);
    let filled = priority_flood_with(&g, z_reg, &outlet, 1e-3, true);
    let mut land = 0usize;
    let mut basins = 0usize;
    let mut sum_fill = 0.0;
    let mut fills = Vec::new();
    for j in margin..rh - margin {
        for i in margin..rw - margin {
            let c = j * rw + i;
            if z_reg[c] > 0.0 {
                land += 1;
                let d = (filled[c] - z_reg[c]).max(0.0);
                sum_fill += d;
                if d > 0.5 {
                    basins += 1;
                    fills.push(d);
                }
            }
        }
    }
    fills.sort_by(f64::total_cmp);
    let p95 = if fills.is_empty() {
        0.0
    } else {
        fills[((fills.len() - 1) as f64 * 0.95).round() as usize]
    };
    let share = if land == 0 {
        0.0
    } else {
        100.0 * basins as f64 / land as f64
    };
    let mean = if land == 0 {
        0.0
    } else {
        sum_fill / land as f64
    };
    (share, mean, p95)
}

fn evaluate_surface(
    label: &str,
    z_loc: &[f64],
    lw: usize,
    lh: usize,
    dx_loc: f64,
    z_reg: &[f64],
    rw: usize,
    rh: usize,
    dx_reg: f64,
) -> SurfaceMetrics {
    let pad = 32usize;
    let mask: Vec<bool> = (0..lw * lh)
        .map(|k| {
            let (x, y) = (k % lw, k / lw);
            x >= pad && y >= pad && x < lw - pad && y < lh - pad && z_loc[k] > 0.0
        })
        .collect();
    let x8 = lattice_excess_at(z_loc, lw, lh, &mask, 8);
    let x8_convex = lattice_excess_convex_at(z_loc, lw, lh, &mask, 8);
    let x8_concave = lattice_excess_concave_at(z_loc, lw, lh, &mask, 8);

    // 1024x1024 centered crop for 2D FFT spectral anisotropy
    let crop_n = 1024usize;
    let cx0 = (lw - crop_n) / 2;
    let cy0 = (lh - crop_n) / 2;
    let mut crop = Vec::with_capacity(crop_n * crop_n);
    for y in 0..crop_n {
        for x in 0..crop_n {
            crop.push(z_loc[(cy0 + y) * lw + (cx0 + x)]);
        }
    }
    let fft_reg_lattice_share = lattice_share(&crop, crop_n, 6.0, 12.0);
    let fft_loc_lattice_share = lattice_share(&crop, crop_n, 2.5, 6.5);
    let band_rms_reg = band_rms(&crop, crop_n, 6.0, 12.0);
    let band_rms_loc = band_rms(&crop, crop_n, 2.5, 6.5);
    let grad_grid_excess = gradient_grid_excess(z_loc, lw, lh, dx_loc);

    let rbox = ReadBox {
        x0: pad,
        x1: lw - pad,
        y0: pad,
        y1: lh - pad,
    };
    let r10 = relief_percentiles(z_loc, lw, lh, rbox, square_cells(10.0), 7);
    let r2 = relief_percentiles(z_loc, lw, lh, rbox, square_cells(2.0), 7);
    let (basin_share_pct, mean_fill_m, p95_fill_m) =
        basin_metrics_reg(z_reg, rw, rh, MARGIN, dx_reg);

    SurfaceMetrics {
        label: label.to_string(),
        x8,
        x8_convex,
        x8_concave,
        fft_reg_lattice_share,
        fft_loc_lattice_share,
        band_rms_reg,
        band_rms_loc,
        grad_grid_excess,
        relief_10km_p50: r10.p50,
        relief_10km_p95: r10.p95,
        relief_2km_p50: r2.p50,
        relief_2km_p95: r2.p95,
        basin_share_pct,
        mean_fill_m,
        p95_fill_m,
    }
}

fn print_metrics(m: &SurfaceMetrics) {
    println!(
        "{:<22} | X8={:+.3} (cx={:+.3} cv={:+.3}) | FFT814={:.3} FFT102={:.3} | RMS814={:5.2}m RMS102={:5.2}m | GradEx={:+.3} | R10={:5.0}/{:5.0}m R2={:4.0}/{:4.0}m | Basin={:4.1}% fill={:4.1}m(p95 {:5.1}m)",
        m.label,
        m.x8,
        m.x8_convex,
        m.x8_concave,
        m.fft_reg_lattice_share,
        m.fft_loc_lattice_share,
        m.band_rms_reg,
        m.band_rms_loc,
        m.grad_grid_excess,
        m.relief_10km_p50,
        m.relief_10km_p95,
        m.relief_2km_p50,
        m.relief_2km_p95,
        m.basin_share_pct,
        m.mean_fill_m,
        m.p95_fill_m,
    );
}

// --- Rendering helpers (hypsometric heightmap + low-sun hillshade + diverging delta) ---

fn hypso_color(h: f64, lo: f64, hi: f64) -> [f64; 3] {
    if h <= 0.0 {
        return [30.0, 65.0, 120.0];
    }
    let t = ((h - lo) / (hi - lo).max(1.0)).clamp(0.0, 1.0);
    // Clean terrain palette: deep green -> warm tan -> rocky brown -> alpine grey -> snow white
    let stops: [(f64, [f64; 3]); 6] = [
        (0.00, [48.0, 96.0, 56.0]),
        (0.20, [118.0, 148.0, 78.0]),
        (0.45, [186.0, 168.0, 118.0]),
        (0.68, [145.0, 114.0, 88.0]),
        (0.85, [156.0, 152.0, 150.0]),
        (1.00, [242.0, 245.0, 248.0]),
    ];
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let f = (t - w[0].0) / (w[1].0 - w[0].0);
            return [
                w[0].1[0] + (w[1].1[0] - w[0].1[0]) * f,
                w[0].1[1] + (w[1].1[1] - w[0].1[1]) * f,
                w[0].1[2] + (w[1].1[2] - w[0].1[2]) * f,
            ];
        }
    }
    stops[5].1
}

fn hillshade_at(z: &[f64], w: usize, h: usize, x: usize, y: usize, dx: f64, az_deg: f64, alt_deg: f64, gain: f64) -> f64 {
    let xm = x.saturating_sub(1);
    let xp = (x + 1).min(w - 1);
    let ym = y.saturating_sub(1);
    let yp = (y + 1).min(h - 1);
    let dzdx = (z[y * w + xp] - z[y * w + xm]) / ((xp - xm) as f64 * dx);
    let dzdy = (z[yp * w + x] - z[ym * w + x]) / ((yp - ym) as f64 * dx);
    let nx = -dzdx;
    let ny = -dzdy;
    let nz = 1.0;
    let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();
    let az = az_deg.to_radians();
    let alt = alt_deg.to_radians();
    let lx = az.sin() * alt.cos();
    let ly = -az.cos() * alt.cos();
    let lz = alt.sin();
    let dot = (nx * lx + ny * ly + nz * lz) * inv;
    (0.5 + gain * (dot - lz)).clamp(0.0, 1.0)
}

fn render_panel_hillshade(
    z: &[f64],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    pw: usize,
    ph: usize,
    step: usize,
    dx: f64,
    az_deg: f64,
    alt_deg: f64,
    gain: f64,
    hypso: Option<(f64, f64)>,
) -> Vec<[u8; 4]> {
    let mut out = vec![[0u8; 4]; pw * ph];
    for py in 0..ph {
        for px in 0..pw {
            let mut s_sum = 0.0;
            let mut h_sum = 0.0;
            let mut cnt = 0.0;
            for sy in 0..step {
                let yy = (y0 + py * step + sy).min(h - 1);
                for sx in 0..step {
                    let xx = (x0 + px * step + sx).min(w - 1);
                    s_sum += hillshade_at(z, w, h, xx, yy, dx, az_deg, alt_deg, gain);
                    h_sum += z[yy * w + xx];
                    cnt += 1.0;
                }
            }
            let sh = s_sum / cnt;
            let elev = h_sum / cnt;
            let rgb = match hypso {
                Some((lo, hi)) => {
                    let c = hypso_color(elev, lo, hi);
                    let f = 0.35 + 1.15 * sh;
                    [
                        (c[0] * f).clamp(0.0, 255.0) as u8,
                        (c[1] * f).clamp(0.0, 255.0) as u8,
                        (c[2] * f).clamp(0.0, 255.0) as u8,
                        255,
                    ]
                }
                None => {
                    let g = (sh * 255.0).clamp(0.0, 255.0) as u8;
                    [g, g, g, 255]
                }
            };
            out[py * pw + px] = rgb;
        }
    }
    out
}

fn render_panel_delta(
    delta: &[f64],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    pw: usize,
    ph: usize,
    step: usize,
    scale_m: f64,
) -> Vec<[u8; 4]> {
    let mut out = vec![[0u8; 4]; pw * ph];
    for py in 0..ph {
        for px in 0..pw {
            let mut sum = 0.0;
            let mut cnt = 0.0;
            for sy in 0..step {
                let yy = (y0 + py * step + sy).min(h - 1);
                for sx in 0..step {
                    let xx = (x0 + px * step + sx).min(w - 1);
                    sum += delta[yy * w + xx];
                    cnt += 1.0;
                }
            }
            let t = (sum / cnt / scale_m).clamp(-1.0, 1.0);
            let rgb = if t < 0.0 {
                // Eroded: deep blue
                let a = -t;
                [
                    (240.0 * (1.0 - a) + 24.0 * a) as u8,
                    (240.0 * (1.0 - a) + 70.0 * a) as u8,
                    (240.0 * (1.0 - a) + 185.0 * a) as u8,
                    255,
                ]
            } else {
                // Raised/uplifted: red-orange
                let a = t;
                [
                    (240.0 * (1.0 - a) + 200.0 * a) as u8,
                    (240.0 * (1.0 - a) + 52.0 * a) as u8,
                    (240.0 * (1.0 - a) + 34.0 * a) as u8,
                    255,
                ]
            };
            out[py * pw + px] = rgb;
        }
    }
    out
}

fn compose_grid_sheet(
    panels: &[(&str, Vec<[u8; 4]>)],
    pw: usize,
    ph: usize,
    cols: usize,
    out_path: &Path,
) {
    let rows = panels.len().div_ceil(cols);
    let pad = 8usize;
    let hdr = TEXT_ROW_H + 6;
    let total_w = cols * pw + (cols + 1) * pad;
    let total_h = rows * (ph + hdr) + (rows + 1) * pad;
    let mut data = vec![24u8; total_w * total_h * 4];
    for p in data.chunks_exact_mut(4) {
        p[3] = 255;
    }
    let mut img = Rgba {
        width: total_w as u32,
        height: total_h as u32,
        data,
    };
    for (idx, (title, pixels)) in panels.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let ox = pad + col * (pw + pad);
        let oy = pad + row * (ph + hdr + pad);
        put_text(&mut img, ox + 2, oy + 2, title, [235, 238, 245]);
        let img_y = oy + hdr;
        for y in 0..ph {
            for x in 0..pw {
                let c = pixels[y * pw + x];
                let dst = ((img_y + y) * total_w + (ox + x)) * 4;
                img.data[dst..dst + 4].copy_from_slice(&c);
            }
        }
    }
    let _ = TEXT_CELL_W;
    img.write_png(out_path).expect("write png");
}

fn bspline_smooth_l(b: &[f64], z: &[f64], w: usize, h: usize) -> Vec<f64> {
    let l: Vec<f64> = z.iter().zip(b).map(|(zv, bv)| zv - bv).collect();
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut p = [[0.0f64; 4]; 4];
            for r in 0..4 {
                let yy = (y as i64 + r as i64 - 1).clamp(0, h as i64 - 1) as usize;
                for c in 0..4 {
                    let xx = (x as i64 + c as i64 - 1).clamp(0, w as i64 - 1) as usize;
                    p[r][c] = l[yy * w + xx];
                }
            }
            out[y * w + x] = b[y * w + x] + kernel_read(p, 0.0, 0.0);
        }
    }
    out
}

fn run_baseline(r: TestRegion, cache: &RegionCache, out_dir: &Path, threads: usize) {
    println!("\n==================== BASELINE: {} ====================", r.name);
    let t0 = Instant::now();
    let layout = RegionLayout::PRODUCTION;
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, SEED);
    let entry = RegionEntry {
        name: r.name.to_string(),
        face: r.face,
        tiles_per_edge: layout.tiles_per_edge(),
        i0: 0,
        j0: 0,
        i1: 0,
        j1: 0,
    };
    let mut spec = entry.region_spec(
        &layout,
        SEED,
        SEED_WORLD_RADIUS_M,
        threads,
        region_inputs_id(&def, SEED),
        false,
    );
    spec.region = (r.i0, r.i1, r.j0, r.j1);
    spec.margin = MARGIN;

    let inputs = class_inputs(&def, SEED, threads);
    let lattice = base_lattice(&def, &spec, threads);
    let base = |d: Vec3| -> f64 {
        f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("base"))
    };
    let orography = inputs.orography();
    let climate = |d: Vec3| {
        let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
        let ro = runoff_mm(pm, tc);
        (
            ro / 1000.0 / SECONDS_PER_YEAR,
            (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR,
            discharge_weight(ro),
        )
    };
    inputs.lithology();
    let rock_k = |d: Vec3, z: f64| inputs.carve_factor(d) * inputs.climate_k(d, z).k;
    let rock_uplift = |d: Vec3| inputs.uplift_at(d) as f32;
    let rock = K5Rock {
        k: &rock_k,
        uplift: &rock_uplift,
    };

    let t_k5 = Instant::now();
    let front = region_front_with(&spec, &base, &climate, Some(&rock)).expect("region_front");
    let dt_k5 = t_k5.elapsed().as_secs_f64();

    // Upsample S0 = B + C1_clamped(dR) onto local core
    let face_id = Face(r.face);
    let nloc = (REGIONAL * LOCAL_PER_REGIONAL) as f64;
    let dir_loc = |lx: usize, ly: usize| {
        face_to_direction(
            &TangentWarp,
            face_id,
            2.0 * (lx as f64 + 0.5) / nloc - 1.0,
            2.0 * (ly as f64 + 0.5) / nloc - 1.0,
        )
    };
    let mut s0_loc = vec![0.0f64; cache.lw * cache.lh];
    let mut dr_loc = vec![0.0f64; cache.lw * cache.lh];
    for y in 0..cache.lh {
        for x in 0..cache.lw {
            let c = y * cache.lw + x;
            let d = dir_loc(cache.lx0 + x, cache.ly0 + y);
            let dr = front.regional_field.at(d);
            dr_loc[c] = dr;
            s0_loc[c] = cache.b_loc[c] + dr;
        }
    }

    // Run production K7 on the 2x2 tiles
    let t_k7 = Instant::now();
    let tg = TileGrid {
        cells: spec.local(),
        tile: spec.tile,
        halo: spec.halo,
        radius_m: spec.radius_m,
    };
    let k7p = K7Params::standard(spec.seed, spec.sea_level_m);
    let regional = |d: Vec3| front.regional_field.at(d);
    let mut bl_loc = cache.b_loc.clone();
    let tiles = spec.tiles();
    let ti0 = tiles.iter().map(|t| t.ti).min().unwrap();
    let tj0 = tiles.iter().map(|t| t.tj).min().unwrap();
    for id in tiles {
        let res = k7_tile(&tg, id, &base, &regional, &[], &k7p, threads);
        let q_all = dequantise(&quantise(&res.change));
        let ox = (id.ti - ti0) as usize * spec.tile;
        let oy = (id.tj - tj0) as usize * spec.tile;
        for cj in 0..spec.tile {
            for ci in 0..spec.tile {
                let q = q_all[cj * spec.tile + ci];
                let dst = (oy + cj) * cache.lw + (ox + ci);
                bl_loc[dst] = cache.b_loc[dst] + f64::from(q);
            }
        }
    }
    let dt_k7 = t_k7.elapsed().as_secs_f64();
    let bl_bspline = bspline_smooth_l(&cache.b_loc, &bl_loc, cache.lw, cache.lh);

    println!(
        "Timings: K5+K6={:.2}s, K7(4 tiles)={:.2}s, total={:.2}s | lakes={}",
        dt_k5,
        dt_k7,
        t0.elapsed().as_secs_f64(),
        front.lakes.lakes.len()
    );

    let m_base = evaluate_surface(
        "Stage 0: Base B",
        &cache.b_loc,
        cache.lw,
        cache.lh,
        cache.dx_loc,
        &cache.zb_reg,
        cache.rw,
        cache.rh,
        cache.dx_reg,
    );
    let m_s0 = evaluate_surface(
        "Stage 1: K5 S0",
        &s0_loc,
        cache.lw,
        cache.lh,
        cache.dx_loc,
        &front.solve.zs,
        cache.rw,
        cache.rh,
        cache.dx_reg,
    );
    let m_bl = evaluate_surface(
        "Stage 2: K7 B+L",
        &bl_loc,
        cache.lw,
        cache.lh,
        cache.dx_loc,
        &front.solve.zs,
        cache.rw,
        cache.rh,
        cache.dx_reg,
    );
    let m_e3p = evaluate_surface(
        "Stage 3: e3p B+Ls",
        &bl_bspline,
        cache.lw,
        cache.lh,
        cache.dx_loc,
        &front.solve.zs,
        cache.rw,
        cache.rh,
        cache.dx_reg,
    );
    print_metrics(&m_base);
    print_metrics(&m_s0);
    print_metrics(&m_bl);
    print_metrics(&m_e3p);

    // Elevation range for hypsometry
    let mut hi = 500.0f64;
    for &v in &s0_loc {
        if v > hi {
            hi = v;
        }
    }
    let lo = 0.0;
    let gain = if r.name.contains("lowland") { 4.5 } else { 2.0 };

    // Overview sheet (6 panels, 512x512 each, step=3 covers 1536x1536)
    let pw = 512;
    let ph = 512;
    let step = 3;
    let p_base = render_panel_hillshade(&cache.b_loc, cache.lw, cache.lh, 0, 0, pw, ph, step, cache.dx_loc, 315.0, 12.0, gain, Some((lo, hi)));
    let p_s0_hypso = render_panel_hillshade(&s0_loc, cache.lw, cache.lh, 0, 0, pw, ph, step, cache.dx_loc, 315.0, 12.0, gain, Some((lo, hi)));
    let p_dr = render_panel_delta(&dr_loc, cache.lw, cache.lh, 0, 0, pw, ph, step, if r.name.contains("lowland") { 80.0 } else { 250.0 });
    let p_s0_hs = render_panel_hillshade(&s0_loc, cache.lw, cache.lh, 0, 0, pw, ph, step, cache.dx_loc, 315.0, 10.0, gain * 1.1, None);
    let p_bl_hs = render_panel_hillshade(&bl_loc, cache.lw, cache.lh, 0, 0, pw, ph, step, cache.dx_loc, 315.0, 10.0, gain * 1.1, None);
    let p_e3p_hs = render_panel_hillshade(&bl_bspline, cache.lw, cache.lh, 0, 0, pw, ph, step, cache.dx_loc, 315.0, 10.0, gain * 1.1, None);

    let panels = [
        ("1. BASE B (HYPSO+SHADE)", p_base),
        ("2. K5 S0 (HYPSO+SHADE)", p_s0_hypso),
        ("3. K5 DELTA dR = S0 - B", p_dr),
        ("4. K5 S0 (LOW-SUN 10 DEG)", p_s0_hs),
        ("5. K7 B+L (LOW-SUN 10 DEG)", p_bl_hs),
        ("6. RUNTIME e3p B+Ls (10 DEG)", p_e3p_hs),
    ];
    let overview_path = out_dir.join(format!("baseline_{}_overview.png", r.name));
    compose_grid_sheet(&panels, pw, ph, 3, &overview_path);

    // 1:1 Zoom crop (512x512 L-cells = 52 km x 52 km centered) so 814 m facets & 102 m ribs are unmistakable
    let zx0 = (cache.lw - 512) / 2;
    let zy0 = (cache.lh - 512) / 2;
    let z_base = render_panel_hillshade(&cache.b_loc, cache.lw, cache.lh, zx0, zy0, 512, 512, 1, cache.dx_loc, 315.0, 10.0, gain * 1.2, None);
    let z_s0 = render_panel_hillshade(&s0_loc, cache.lw, cache.lh, zx0, zy0, 512, 512, 1, cache.dx_loc, 315.0, 10.0, gain * 1.2, None);
    let z_bl = render_panel_hillshade(&bl_loc, cache.lw, cache.lh, zx0, zy0, 512, 512, 1, cache.dx_loc, 315.0, 10.0, gain * 1.2, None);
    let z_e3p = render_panel_hillshade(&bl_bspline, cache.lw, cache.lh, zx0, zy0, 512, 512, 1, cache.dx_loc, 315.0, 10.0, gain * 1.2, None);
    let zpanels = [
        ("ZOOM 1:1 BASE B", z_base),
        ("ZOOM 1:1 K5 S0 (814m PYRAMIDS/RIBS)", z_s0),
        ("ZOOM 1:1 K7 B+L (102m COMB RIBS)", z_bl),
        ("ZOOM 1:1 RUNTIME e3p (BLURRED)", z_e3p),
    ];
    let zoom_path = out_dir.join(format!("baseline_{}_zoom1x.png", r.name));
    compose_grid_sheet(&zpanels, 512, 512, 2, &zoom_path);
    println!("Wrote {} and {}", overview_path.display(), zoom_path.display());

    // Suppress unused helper warnings until prototype phase
    let _ = RegionField::new;
    let _ = TileId { face: Face(0), ti: 0, tj: 0 };
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let out_dir = PathBuf::from(get("--out").unwrap_or_else(|| "target/hydro_lab".into()));
    let cache_dir = PathBuf::from(get("--cache").unwrap_or_else(|| "target/hydro_lab_cache".into()));
    let threads: usize = get("--threads").and_then(|s| s.parse().ok()).unwrap_or(4);
    fs::create_dir_all(&out_dir).expect("mkdir out");

    for r in REGIONS {
        let cache = build_or_load_cache(r, &cache_dir, threads);
        run_baseline(r, &cache, &out_dir, threads);
    }
}
