//! Full 4-scale production-aligned cascade inside the carved `M3b` continental valley:
//!   Continental M3b (9.77 km Voronoi)
//!     -> Regional K5 (814 m Voronoi, real RegionLayout::PRODUCTION 12,288/face, 448x448 w/ 128 halo)
//!     -> Intermediate Voronoi (204 m Voronoi, 768x768)
//!     -> Local K7 (102 m, 1536x1536 = 2x2 production 768x768 TileGrid tiles, kind 13 0.25m i16 quantised)
//!     -> Runtime e3p (`kernel_read`) + ADR 0114 sub-cell vector river bed from validated GEN-189 `river_graph::Graph`
//!
//! Promotion target: `crates/cache/src/voronoi_region_bake.rs`

use std::collections::HashMap;
use std::fs;
use std::path::Path;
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
use planet_generators::bake::k7::{k7_tile, K7Params};
use planet_generators::bake::river_graph::Level;
use planet_generators::bake::tile::{dequantise, quantise, TileGrid};
use planet_generators::bake::Grid;
use planet_generators::dump::Rgba;
use planet_generators::erosion_layer::kernel_read;
use planet_generators::global::read_elevation_c1;
use planet_generators::preview::put_text;
use planet_generators::runoff::{discharge_weight, k5_erodibility, pet_mm, runoff_mm, K5_K_EXPONENT};
use planet_world_def::WorldDefinition;

use crate::graph_bridge::{
    apply_subcell_river_bed, build_and_validate_canonical_graph, extract_voronoi_hydro,
    measure_vector_terrain_alignment, VoronoiHydro, SECONDS_PER_YEAR,
};
use crate::primer::{prepare_soft_primer_inputs, route_primer_path, BasinRole, RiverPrimerSpec};
use crate::voronoi::{
    run_k7_mfd_sharp, solve_voronoi_k5, VoroSolveCfg, VoronoiGrid, EPS_M,
};

pub const SEED: u64 = 14;

pub fn data_dir() -> std::path::PathBuf {
    std::env::var("HYDRO_DATA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("./hydro_out"))
}

pub const CW: usize = 512;
pub const CH: usize = 512;
pub const S0: f64 = -0.62;
pub const S1: f64 = 0.38;
pub const T0: f64 = -0.92;
pub const T1: f64 = 0.08;

const REGIONAL: usize = 12_288;
const MARGIN: usize = 128;
const CORE_REG: usize = 192; // 2x2 production K7 tiles (96 regional cells per tile)
const RW: usize = CORE_REG + 2 * MARGIN; // 448
const RH: usize = CORE_REG + 2 * MARGIN; // 448
const LW: usize = CORE_REG * LOCAL_PER_REGIONAL; // 1536
const LH: usize = CORE_REG * LOCAL_PER_REGIONAL; // 1536

pub const GRAND_RIVER_WP: [(f64, f64); 3] = [(372.0, 118.0), (286.0, 184.0), (176.0, 208.0)];

pub fn write_f64_vec(path: &Path, v: &[f64]) {
    let mut b = Vec::with_capacity(v.len() * 8);
    for &x in v {
        b.extend_from_slice(&x.to_le_bytes());
    }
    fs::write(path, b).expect("write f64");
}

pub fn read_f64_vec(path: &Path) -> Vec<f64> {
    fs::read(path)
        .expect("read f64")
        .chunks_exact(8)
        .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

pub struct ContinentData {
    pub vg: VoronoiGrid,
    pub zb: Vec<f64>,
    pub k: Vec<f64>,
    pub u: Vec<f64>,
    pub rw: Vec<f64>,
    pub ro_ms: Vec<f64>,
    pub outlet: Vec<bool>,
    pub z_m0: Vec<f64>,
    pub h_m0: VoronoiHydro,
    pub top_basins: Vec<(u32, f64, String)>, // (outlet_idx, area_km2, label)
}

pub fn load_or_build_continent(threads: usize) -> ContinentData {
    let dx_c = SEED_WORLD_RADIUS_M * core::f64::consts::FRAC_PI_2 * ((S1 - S0) / 2.0) / CW as f64;
    let vg = VoronoiGrid::build(2, 0, 0, CW, CH, dx_c, SEED ^ 0xA11C_E001, 1, threads);
    let cache_dir = data_dir().join("scratch/hydro_cache/face2_continent_512");
    fs::create_dir_all(&cache_dir).unwrap();

    let n = CW * CH;
    let (zb, k, u, rw, ro_ms) = if cache_dir.join("ro_ms.f64").exists() && cache_dir.join("zb.f64").exists() {
        (
            read_f64_vec(&cache_dir.join("zb.f64")),
            read_f64_vec(&cache_dir.join("k.f64")),
            read_f64_vec(&cache_dir.join("u.f64")),
            read_f64_vec(&cache_dir.join("rw.f64")),
            read_f64_vec(&cache_dir.join("ro_ms.f64")),
        )
    } else {
        let ts = Instant::now();
        let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, SEED);
        let inputs = class_inputs(&def, SEED, threads);
        inputs.lithology();
        let orography = inputs.orography();
        let have_base = cache_dir.join("rw.f64").exists();
        let mut zb = if have_base { read_f64_vec(&cache_dir.join("zb.f64")) } else { vec![0.0; n] };
        let mut k = if have_base { read_f64_vec(&cache_dir.join("k.f64")) } else { vec![0.0; n] };
        let mut u = if have_base { read_f64_vec(&cache_dir.join("u.f64")) } else { vec![0.0; n] };
        let mut rw = if have_base { read_f64_vec(&cache_dir.join("rw.f64")) } else { vec![0.0; n] };
        let mut ro_ms = vec![0.0; n];

        let rows = CH.div_ceil(threads);
        std::thread::scope(|sc| {
            let (px_r, py_r, inp_r, oro_r) = (&vg.px, &vg.py, &inputs, &orography);
            let mut hs = Vec::new();
            for ti in 0..threads {
                let y0 = (ti * rows).min(CH);
                let y1 = ((ti + 1) * rows).min(CH);
                hs.push(sc.spawn(move || {
                    let cnt = (y1 - y0) * CW;
                    let (mut zc, mut kc, mut uc, mut rwc, mut roc) = (
                        Vec::with_capacity(cnt), Vec::with_capacity(cnt),
                        Vec::with_capacity(cnt), Vec::with_capacity(cnt),
                        Vec::with_capacity(cnt),
                    );
                    for j in y0..y1 {
                        for i in 0..CW {
                            let p = j * CW + i;
                            let s = S0 + (px_r[p] / CW as f64) * (S1 - S0);
                            let tf = T1 - (py_r[p] / CH as f64) * (T1 - T0);
                            let d = face_to_direction(&TangentWarp, Face(2), s, tf);
                            let ro = runoff_mm(oro_r.precipitation_mm(d), oro_r.temperature_c(d));
                            roc.push(ro * 1e-3 / SECONDS_PER_YEAR);
                            if !have_base {
                                let zv = inp_r.base(d);
                                let rk = inp_r.carve_factor(d) * inp_r.climate_k(d, zv).k;
                                zc.push(zv);
                                kc.push(k5_erodibility(rk, K5_K_EXPONENT));
                                uc.push(inp_r.uplift_at(d));
                                rwc.push(discharge_weight(ro));
                            }
                        }
                    }
                    (zc, kc, uc, rwc, roc)
                }));
            }
            let mut off = 0;
            for hnd in hs {
                let (zc, kc, uc, rwc, roc) = hnd.join().unwrap();
                let len = roc.len();
                ro_ms[off..off + len].copy_from_slice(&roc);
                if !have_base {
                    zb[off..off + len].copy_from_slice(&zc);
                    k[off..off + len].copy_from_slice(&kc);
                    u[off..off + len].copy_from_slice(&uc);
                    rw[off..off + len].copy_from_slice(&rwc);
                }
                off += len;
            }
        });
        if !have_base {
            write_f64_vec(&cache_dir.join("zb.f64"), &zb);
            write_f64_vec(&cache_dir.join("k.f64"), &k);
            write_f64_vec(&cache_dir.join("u.f64"), &u);
            write_f64_vec(&cache_dir.join("rw.f64"), &rw);
        }
        write_f64_vec(&cache_dir.join("ro_ms.f64"), &ro_ms);
        println!("[continent] cached ro_ms (have_base={have_base}) in {:.1}s", ts.elapsed().as_secs_f64());
        (zb, k, u, rw, ro_ms)
    };

    let mut outlet = vec![false; n];
    for j in 0..CH {
        for i in 0..CW {
            let p = j * CW + i;
            if zb[p] <= 0.0 || i == 0 || j == 0 || i + 1 == CW || j + 1 == CH {
                outlet[p] = true;
            }
        }
    }

    let cfg0 = VoroSolveCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
        a_hill_cells: 10.0, ridge_preserve: false, breach_max_m: 500.0, max_area: 0.0,
        incise_only: false, k_boost: None, primer_rounds: 0, forced_next: None, inflow_area: None,
    };
    let (z_m0, _) = solve_voronoi_k5(&vg, &zb, Some(&k), Some(&u), Some(&rw), &outlet, &cfg0);
    let h_m0 = extract_voronoi_hydro(&vg, &z_m0, &rw, &ro_ms, &outlet, None, None, 10.0 * vg.dx * vg.dx);

    // Identify the 6 iconic continental basins on Face(2) by coastal outlet zone (stable across Voronoi seeds!)
    let mut b_area: HashMap<u32, f64> = HashMap::new();
    for p in 0..n {
        if !outlet[p] && h_m0.basin_outlet[p] != u32::MAX {
            *b_area.entry(h_m0.basin_outlet[p]).or_insert(0.0) += vg.area_m2[p] * 1e-6;
        }
    }
    let mut ranked: Vec<(u32, f64)> = b_area.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

    let pick_zone = |used: &mut Vec<u32>, label: &str, pred: &dyn Fn(usize, usize) -> bool| -> (u32, f64, String) {
        let found = ranked
            .iter()
            .find(|&&(bo, _)| {
                !used.contains(&bo) && pred(bo as usize % CW, bo as usize / CW)
            })
            .or_else(|| ranked.iter().find(|&&(bo, _)| !used.contains(&bo)))
            .copied()
            .unwrap();
        used.push(found.0);
        println!(
            "  [basin] {:<25} outlet=({:3},{:3}) area={:7.0} km2",
            label,
            found.0 as usize % CW,
            found.0 as usize / CW,
            found.1
        );
        (found.0, found.1, label.to_string())
    };
    let mut used = Vec::new();
    let top_basins = vec![
        pick_zone(&mut used, "B1 · SE Piedmont Gulf", &|x, y| (290..=360).contains(&x) && (275..=365).contains(&y)),
        pick_zone(&mut used, "B2 · Far South Shelf", &|x, y| (180..=310).contains(&x) && y >= 415),
        pick_zone(&mut used, "B3 · North Plateau Sea", &|x, y| (260..=400).contains(&x) && y <= 85),
        pick_zone(&mut used, "B4 · South-Central Bay", &|x, y| (240..=335).contains(&x) && (365..=430).contains(&y)),
        pick_zone(&mut used, "B5 · East Highland Coast", &|x, y| x >= 420 && (160..=310).contains(&y)),
        pick_zone(&mut used, "B6 · Central-East Gulf", &|x, y| (340..=420).contains(&x) && (240..=330).contains(&y)),
    ];

    ContinentData { vg, zb, k, u, rw, ro_ms, outlet, z_m0, h_m0, top_basins }
}

fn bspline_smooth_l(b: &[f64], bl: &[f64], w: usize, h: usize) -> Vec<f64> {
    let l: Vec<f64> = bl.iter().zip(b.iter()).map(|(z, bv)| z - bv).collect();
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

fn eval_metrics_line(label: &str, z_loc: &[f64], z_reg: &[f64], dx_loc: f64, dx_reg: f64) {
    let pad = 32usize;
    let mask: Vec<bool> = (0..LW * LH)
        .map(|k| {
            let (x, y) = (k % LW, k / LW);
            x >= pad && y >= pad && x < LW - pad && y < LH - pad && z_loc[k] > 0.0
        })
        .collect();
    let x8 = lattice_excess_at(z_loc, LW, LH, &mask, 8);
    let x8_cvx = lattice_excess_convex_at(z_loc, LW, LH, &mask, 8);
    let x8_ccv = lattice_excess_concave_at(z_loc, LW, LH, &mask, 8);
    let crop_n = 1024usize;
    let (cx0, cy0) = ((LW - crop_n) / 2, (LH - crop_n) / 2);
    let mut crop = Vec::with_capacity(crop_n * crop_n);
    for y in 0..crop_n {
        for x in 0..crop_n {
            crop.push(z_loc[(cy0 + y) * LW + (cx0 + x)]);
        }
    }
    let fft814 = lattice_share(&crop, crop_n, 6.0, 12.0);
    let fft102 = lattice_share(&crop, crop_n, 2.5, 6.5);
    let rms814 = band_rms(&crop, crop_n, 6.0, 12.0);
    let rms102 = band_rms(&crop, crop_n, 2.5, 6.5);
    let rbox = ReadBox { x0: pad, x1: LW - pad, y0: pad, y1: LH - pad };
    let r10 = relief_percentiles(z_loc, LW, LH, rbox, square_cells(10.0), 7);
    let r2 = relief_percentiles(z_loc, LW, LH, rbox, square_cells(2.0), 7);

    let g = Grid::new(RW, RH, dx_reg);
    let out_r = g.outlets(z_reg, 0.0);
    let fl = priority_flood_with(&g, z_reg, &out_r, EPS_M, true);
    let (mut land, mut bas, mut sum_f) = (0usize, 0usize, 0.0);
    for j in MARGIN..RH - MARGIN {
        for i in MARGIN..RW - MARGIN {
            let c = j * RW + i;
            if z_reg[c] > 0.0 {
                land += 1;
                let d = (fl[c] - z_reg[c]).max(0.0);
                sum_f += d;
                if d > 0.5 { bas += 1; }
            }
        }
    }
    let _ = dx_loc;
    println!(
        "  {:<22} | X8={:+.3} ({:+.2}/{:+.2}) | FFT814/102={:.3}/{:.3} | RMS={:4.2}/{:4.2}m | R10/R2={:4.0}/{:3.0}m | Basin={:4.1}%/{:.2}m",
        label,
        x8, x8_cvx, x8_ccv,
        fft814, fft102, rms814, rms102, r10.p95, r2.p95,
        100.0 * bas as f64 / land.max(1) as f64,
        sum_f / land.max(1) as f64,
    );
}

fn hypso(z: f64, shade: f64) -> [u8; 3] {
    if z <= 0.0 {
        return [22, 56, 98];
    }
    let stops: [(f64, [f64; 3]); 7] = [
        (0.0, [58.0, 118.0, 62.0]),
        (300.0, [118.0, 162.0, 82.0]),
        (800.0, [186.0, 188.0, 108.0]),
        (1500.0, [196.0, 152.0, 96.0]),
        (2400.0, [156.0, 108.0, 78.0]),
        (3400.0, [175.0, 166.0, 162.0]),
        (4800.0, [246.0, 248.0, 252.0]),
    ];
    let mut rgb = stops.last().unwrap().1;
    for w in stops.windows(2) {
        if z <= w[1].0 {
            let t = ((z - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0);
            rgb = [
                w[0].1[0] + t * (w[1].1[0] - w[0].1[0]),
                w[0].1[1] + t * (w[1].1[1] - w[0].1[1]),
                w[0].1[2] + t * (w[1].1[2] - w[0].1[2]),
            ];
            break;
        }
    }
    let lit = 0.42 + 0.78 * shade;
    [
        (rgb[0] * lit).clamp(0.0, 255.0) as u8,
        (rgb[1] * lit).clamp(0.0, 255.0) as u8,
        (rgb[2] * lit).clamp(0.0, 255.0) as u8,
    ]
}

fn draw_line(img: &mut Rgba, x0: f64, y0: f64, x1: f64, y1: f64, col: [u8; 3], rad: f64, alpha: f64) {
    let dist = libm::hypot(x1 - x0, y1 - y0);
    let steps = (dist * 2.0).ceil().max(1.0) as usize;
    let ri = rad.ceil() as i32;
    let r2 = rad * rad;
    let (w, h) = (img.width as usize, img.height as usize);
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        let x = x0 + t * (x1 - x0);
        let y = y0 + t * (y1 - y0);
        let (cx, cy) = (x.round() as i32, y.round() as i32);
        for dy in -ri..=ri {
            let py = cy + dy;
            if py < 0 || py >= h as i32 { continue; }
            for dx in -ri..=ri {
                let px = cx + dx;
                if px < 0 || px >= w as i32 { continue; }
                if (px as f64 - x).powi(2) + (py as f64 - y).powi(2) <= r2 {
                    let idx = (py as usize * w + px as usize) * 4;
                    img.data[idx] = ((1.0 - alpha) * img.data[idx] as f64 + alpha * col[0] as f64) as u8;
                    img.data[idx + 1] = ((1.0 - alpha) * img.data[idx + 1] as f64 + alpha * col[1] as f64) as u8;
                    img.data[idx + 2] = ((1.0 - alpha) * img.data[idx + 2] as f64 + alpha * col[2] as f64) as u8;
                    img.data[idx + 3] = 255;
                }
            }
        }
    }
}

fn render_hillshade_512(
    z: &[f64],
    sw: usize,
    sh: usize,
    dx: f64,
    crop: (usize, usize, usize), // (x0, y0, span) in z coords (y=0 is south in production tiles -> flip vertically so north is up!)
    flip_y: bool,
    greyscale: bool,
    overlay_voro: Option<(&VoronoiGrid, &VoronoiHydro, &[bool], f64, u8)>,
    tile_seam: Option<usize>, // draw subtle dashed tile seam at local coord x=768, y=768
    title: &str,
) -> Rgba {
    let out_w = 512usize;
    let out_h = 512usize;
    let mut img = Rgba { width: out_w as u32, height: out_h as u32, data: vec![0u8; out_w * out_h * 4] };
    let (cx0, cy0, span) = crop;
    let step = span as f64 / out_w as f64;
    let z_exag = 1.65;

    for oy in 0..out_h {
        let sy_f = cy0 as f64 + (if flip_y { (out_h - 1 - oy) as f64 } else { oy as f64 } + 0.5) * step;
        let sy = (sy_f.floor() as usize).min(sh - 1);
        for ox in 0..out_w {
            let sx_f = cx0 as f64 + (ox as f64 + 0.5) * step;
            let sx = (sx_f.floor() as usize).min(sw - 1);
            let xm = sx.saturating_sub(1);
            let xp = (sx + 1).min(sw - 1);
            let ym = sy.saturating_sub(1);
            let yp = (sy + 1).min(sh - 1);
            let gx = (z[sy * sw + xp] - z[sy * sw + xm]) / (2.0 * dx) * z_exag;
            let gy = (z[yp * sw + sx] - z[ym * sw + sx]) / (2.0 * dx) * z_exag * if flip_y { -1.0 } else { 1.0 };
            let shade = ((-gx * -0.62 - gy * -0.62 + 0.55) / libm::sqrt(gx * gx + gy * gy + 1.0)).clamp(0.08, 1.0);
            let col = if greyscale {
                let v = (shade * 245.0).clamp(0.0, 255.0) as u8;
                [v, v, v]
            } else {
                hypso(z[sy * sw + sx], shade)
            };
            let idx = (oy * out_w + ox) * 4;
            img.data[idx] = col[0];
            img.data[idx + 1] = col[1];
            img.data[idx + 2] = col[2];
            img.data[idx + 3] = 255;
        }
    }

    // Subtle tile seam crosshair (production 768x768 tile boundary!)
    if let Some(seam) = tile_seam {
        if seam > cx0 && seam < cx0 + span {
            let sx = ((seam - cx0) as f64 / step).round() as usize;
            for y in (24..out_h).step_by(6) {
                let idx = (y * out_w + sx.min(out_w - 1)) * 4;
                img.data[idx] = 255; img.data[idx + 1] = 240; img.data[idx + 2] = 120;
            }
        }
        if seam > cy0 && seam < cy0 + span {
            let sy_raw = ((seam - cy0) as f64 / step).round() as usize;
            let sy = if flip_y { out_h.saturating_sub(1 + sy_raw) } else { sy_raw };
            for x in (0..out_w).step_by(6) {
                let idx = (sy.min(out_h - 1) * out_w + x) * 4;
                img.data[idx] = 255; img.data[idx + 1] = 240; img.data[idx + 2] = 120;
            }
        }
    }

    // Overlay continuous Voronoi vector river graph polylines!
    if let Some((vg, hydro, out_v, v_to_src, min_ord)) = overlay_voro {
        for p in 0..vg.w * vg.h {
            let ord = hydro.strahler[p];
            if ord < min_ord || out_v[p] { continue; }
            let r = hydro.steepest[p];
            if r == u32::MAX { continue; }
            let r = r as usize;
            let (sx0, sy0) = (vg.px[p] * v_to_src, vg.py[p] * v_to_src);
            let (sx1, sy1) = (vg.px[r] * v_to_src, vg.py[r] * v_to_src);
            let x0 = (sx0 - cx0 as f64) / step;
            let x1 = (sx1 - cx0 as f64) / step;
            let y0 = if flip_y { out_h as f64 - (sy0 - cy0 as f64) / step } else { (sy0 - cy0 as f64) / step };
            let y1 = if flip_y { out_h as f64 - (sy1 - cy0 as f64) / step } else { (sy1 - cy0 as f64) / step };
            if (x0 < -4.0 && x1 < -4.0) || (x0 > out_w as f64 + 4.0 && x1 > out_w as f64 + 4.0) { continue; }
            if (y0 < -4.0 && y1 < -4.0) || (y0 > out_h as f64 + 4.0 && y1 > out_h as f64 + 4.0) { continue; }
            let rad = match ord {
                1 => 0.45,
                2 => 0.7,
                3 => 1.2,
                4 => 1.8,
                _ => 2.6,
            };
            let col = if ord >= 4 { [28, 220, 255] } else if ord == 3 { [60, 165, 255] } else { [90, 140, 235] };
            draw_line(&mut img, x0, y0, x1, y1, col, rad, 0.90);
        }
    }

    for y in 0..22 {
        for x in 0..out_w {
            let idx = (y * out_w + x) * 4;
            img.data[idx] = (img.data[idx] as u16 * 3 / 10) as u8;
            img.data[idx + 1] = (img.data[idx + 1] as u16 * 3 / 10) as u8;
            img.data[idx + 2] = (img.data[idx + 2] as u16 * 3 / 10) as u8;
        }
    }
    put_text(&mut img, 8, 5, title, [245, 248, 255]);
    img
}

/// Runs the full 4-scale `M3b` valley cascade (`9.77 km -> 814 m -> 204 m -> 102 m K7 + e3p + vector RG`).
pub fn run_multiscale_m3b_cascade(cont: &ContinentData, threads: usize) {
    let t_all = Instant::now();
    println!("\n=== PART A: 4-SCALE M3b PRODUCTION CASCADE (9.77 km -> 814 m -> 204 m -> 102 m) ===");

    // 1. Run continental M3b (Basin #3 North locked, Basin #1 SE designated donor)
    let b1_out = cont.top_basins[0].0;
    let b3_out = cont.top_basins[2].0;
    let same_cluster = |a: u32, b: u32| -> bool {
        if a == u32::MAX || b == u32::MAX { return false; }
        libm::hypot(cont.vg.px[a as usize] - cont.vg.px[b as usize], cont.vg.py[a as usize] - cont.vg.py[b as usize]) <= 4.0
    };
    let mut role_per_site = vec![BasinRole::Free; CW * CH];
    for p in 0..CW * CH {
        if cont.outlet[p] { continue; }
        let bo = cont.h_m0.basin_outlet[p];
        if same_cluster(bo, b3_out) {
            role_per_site[p] = BasinRole::Protected;
        } else if same_cluster(bo, b1_out) {
            role_per_site[p] = BasinRole::Donor;
        }
    }
    let wp_dirs: Vec<Vec3> = GRAND_RIVER_WP
        .iter()
        .map(|&(cx, cy)| {
            let s = S0 + (cx / CW as f64) * (S1 - S0);
            let t = T1 - (cy / CH as f64) * (T1 - T0);
            face_to_direction(&TangentWarp, Face(2), s, t)
        })
        .collect();
    let primer_spec = RiverPrimerSpec {
        id: 1,
        name: "Grand Continental River (M3b B3-Locked)".into(),
        waypoints_dir: wp_dirs,
        waypoints_xy: GRAND_RIVER_WP.to_vec(),
        basin_roles: vec![(b1_out, BasinRole::Donor), (b3_out, BasinRole::Protected)],
        softness: 0.88,
        physics_weight: 2.2,
    };
    println!("[primer] RiverPrimerSpec WDEF-003 content_hash = 0x{:016x}", primer_spec.content_hash());

    let path_m3b = route_primer_path(
        &cont.vg,
        &cont.outlet,
        &primer_spec.waypoints_xy,
        Some(&cont.z_m0),
        Some(&cont.h_m0.area_mfd),
        Some(&cont.k),
        Some(&role_per_site),
        primer_spec.physics_weight,
    );
    let (zb_m3b, k_boost_m3b, lock_blend) =
        prepare_soft_primer_inputs(&cont.vg, &cont.zb, &cont.outlet, &path_m3b, &role_per_site, true);
    let cfg_m3b = VoroSolveCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
        a_hill_cells: 10.0, ridge_preserve: false, breach_max_m: 500.0, max_area: 0.0,
        incise_only: false, k_boost: Some(&k_boost_m3b), primer_rounds: 2, forced_next: None, inflow_area: None,
    };
    let (mut z_m3b, _) = solve_voronoi_k5(&cont.vg, &zb_m3b, Some(&cont.k), Some(&cont.u), Some(&cont.rw), &cont.outlet, &cfg_m3b);
    for p in 0..CW * CH {
        if !cont.outlet[p] && lock_blend[p] > 0.0 {
            z_m3b[p] = z_m3b[p] * (1.0 - lock_blend[p]) + cont.z_m0[p] * lock_blend[p];
        }
    }
    let h_m3b = extract_voronoi_hydro(&cont.vg, &z_m3b, &cont.rw, &cont.ro_ms, &cont.outlet, None, None, 10.0 * cont.vg.dx * cont.vg.dx);
    let delta_cont_m3b: Vec<f64> = z_m3b.iter().zip(cont.zb.iter()).map(|(z, b)| z - b).collect();

    // 2. Auto-locate the exact 2x2 production K7 tile box (96 reg/tile) right across the UPLAND carved M3b cordillera gorge!
    // Require z_m3b[p] >= 180m so we inspect true mountain gorge + tributaries (no sea-level coastal estuary flats!).
    let mut best_site = path_m3b[path_m3b.len() * 2 / 3];
    let mut best_score = -1.0f64;
    for &p in &path_m3b {
        let cx = cont.vg.px[p];
        let cy = cont.vg.py[p];
        if (226.0..=278.0).contains(&cx) && (145.0..=195.0).contains(&cy) && !cont.outlet[p] && z_m3b[p] >= 180.0 {
            let cut = (-delta_cont_m3b[p]).max(0.0);
            let score = cut * (cont.zb[p].max(200.0)) * libm::sqrt(h_m3b.q_w[p].max(1.0));
            if score > best_score {
                best_score = score;
                best_site = p;
            }
        }
    }
    let (gorge_cx, gorge_cy) = (cont.vg.px[best_site], cont.vg.py[best_site]);
    let gorge_s = S0 + (gorge_cx / CW as f64) * (S1 - S0);
    let gorge_t = T1 - (gorge_cy / CH as f64) * (T1 - T0);
    let gi_c = ((gorge_s + 1.0) * 0.5 * REGIONAL as f64).round() as usize;
    let gj_c = ((gorge_t + 1.0) * 0.5 * REGIONAL as f64).round() as usize;
    // Align to 2x2 production K7 tiles (tile = 96 regional cells)
    let ti0 = (gi_c / 96).saturating_sub(1);
    let tj0 = (gj_c / 96).saturating_sub(1);
    let i0 = ti0 * 96;
    let i1 = i0 + CORE_REG - 1;
    let j0 = tj0 * 96;
    let j1 = j0 + CORE_REG - 1;
    let ri0 = i0 - MARGIN;
    let rj0 = j0 - MARGIN;
    let lx0 = i0 * LOCAL_PER_REGIONAL;
    let ly0 = j0 * LOCAL_PER_REGIONAL;
    let dx_reg = SEED_WORLD_RADIUS_M * core::f64::consts::FRAC_PI_2 / REGIONAL as f64; // ~814.3 m
    let dx_loc = dx_reg / LOCAL_PER_REGIONAL as f64; // ~101.8 m

    println!(
        "[target] M3b Gorge center cont=({:.1},{:.1}) -> Face(2) tiles ({}..={}, {}..={}) reg=({}..={}, {}..={}) Q_w={:.0} m3/s cut={:.0}m",
        gorge_cx, gorge_cy, ti0, ti0 + 1, tj0, tj0 + 1, i0, i1, j0, j1, h_m3b.q_w[best_site], -delta_cont_m3b[best_site]
    );

    // 3. Build / load real production K2/K3 inputs (`base_lattice` 16,384/face C1 + `class_inputs`) for this 2x2 tile box!
    let reg_cache = data_dir().join(format!("scratch/hydro_cache/f2_m3b_t{ti0}_{tj0}"));
    fs::create_dir_all(&reg_cache).unwrap();

    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, SEED);
    let layout = RegionLayout::PRODUCTION;
    let entry = RegionEntry {
        name: format!("f2_m3b_t{ti0}_{tj0}"),
        face: 2,
        tiles_per_edge: layout.tiles_per_edge(),
        i0: 0, j0: 0, i1: 0, j1: 0,
    };
    let mut spec = entry.region_spec(&layout, SEED, SEED_WORLD_RADIUS_M, threads, region_inputs_id(&def, SEED), false);
    spec.region = (i0, i1, j0, j1);
    spec.margin = MARGIN;
    spec.check().expect("spec check");

    let inputs = class_inputs(&def, SEED, threads);
    let lattice = base_lattice(&def, &spec, threads);
    inputs.lithology();
    let orography = inputs.orography();

    let dir_reg = |gi: f64, gj: f64| {
        let n = REGIONAL as f64;
        face_to_direction(&TangentWarp, Face(2), 2.0 * gi / n - 1.0, 2.0 * gj / n - 1.0)
    };
    let dir_loc = |lx: usize, ly: usize| {
        let n = (REGIONAL * LOCAL_PER_REGIONAL) as f64;
        face_to_direction(&TangentWarp, Face(2), 2.0 * (lx as f64 + 0.5) / n - 1.0, 2.0 * (ly as f64 + 0.5) / n - 1.0)
    };

    // Helper: map any (gi, gj) on Face(2) 12,288 grid to continental (cx, cy) in [0..512]
    let reg_to_cont = |gi: f64, gj: f64| -> (f64, f64) {
        let s = 2.0 * gi / REGIONAL as f64 - 1.0;
        let t = 2.0 * gj / REGIONAL as f64 - 1.0;
        ((s - S0) / (S1 - S0) * CW as f64, (T1 - t) / (T1 - T0) * CH as f64)
    };

    // Sample & cache real K3 B_loc (1536x1536) and K2/K3 regional arrays
    let b_loc = if reg_cache.join("b_loc.f64").exists() {
        read_f64_vec(&reg_cache.join("b_loc.f64"))
    } else {
        let ts = Instant::now();
        let mut bl = vec![0.0; LW * LH];
        let rows = LH.div_ceil(threads);
        std::thread::scope(|sc| {
            let lat_r = &lattice;
            for (t_idx, chunk) in bl.chunks_mut(rows * LW).enumerate() {
                sc.spawn(move || {
                    let y_start = t_idx * rows;
                    for (k, slot) in chunk.iter_mut().enumerate() {
                        let ly = y_start + k / LW;
                        let lx = k % LW;
                        *slot = f64::from(read_elevation_c1(lat_r, &TangentWarp, dir_loc(lx0 + lx, ly0 + ly)).expect("b_loc"));
                    }
                });
            }
        });
        write_f64_vec(&reg_cache.join("b_loc.f64"), &bl);
        println!("[cache] sampled real K3 B_loc ({LW}x{LH}) in {:.1}s", ts.elapsed().as_secs_f64());
        bl
    };

    // Build real M3b-primed continental delta field over the local 1536x1536 core & regional 448x448 halo
    let m3b_delta_at_dir = |d: Vec3| -> f64 {
        let f = Face(2);
        let w = d.dot(f.normal());
        let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
        let s = plane(d.dot(f.u_axis()) / w);
        let t = plane(d.dot(f.v_axis()) / w);
        let cx = (s - S0) / (S1 - S0) * CW as f64;
        let cy = (T1 - t) / (T1 - T0) * CH as f64;
        cont.vg.eval_mls(&delta_cont_m3b, cx, cy, 1.95)
    };

    // ---------------------------------------------------------------------
    // A1: PRODUCTION SQUARE K5 + K7 ON M3b-PRIMED BASE (shows old grid artifacts inside M3b valley!)
    // ---------------------------------------------------------------------
    let t_prod = Instant::now();
    let base_m3b = |d: Vec3| -> f64 {
        let b = f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("base"));
        if b <= 0.0 { b } else { (b + m3b_delta_at_dir(d)).max(if b > 20.0 { 8.0 } else { EPS_M }) }
    };
    let climate_prod = |d: Vec3| {
        let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
        let ro = runoff_mm(pm, tc);
        (
            ro / 1000.0 / SECONDS_PER_YEAR,
            (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR,
            discharge_weight(ro),
        )
    };
    let rock_k = |d: Vec3, z: f64| inputs.carve_factor(d) * inputs.climate_k(d, z).k;
    let rock_u = |d: Vec3| inputs.uplift_at(d) as f32;
    let rock = K5Rock { k: &rock_k, uplift: &rock_u };
    let front_prod = region_front_with(&spec, &base_m3b, &climate_prod, Some(&rock)).expect("region_front_with");

    let tg = TileGrid { cells: spec.local(), tile: spec.tile, halo: spec.halo, radius_m: spec.radius_m };
    let k7p = K7Params::standard(spec.seed, spec.sea_level_m);
    let regional_prod = |d: Vec3| front_prod.regional_field.at(d);
    let mut prod_k7_loc = b_loc.clone();
    let tiles = spec.tiles();
    let min_ti = tiles.iter().map(|t| t.ti).min().unwrap();
    let min_tj = tiles.iter().map(|t| t.tj).min().unwrap();
    for id in tiles {
        let res = k7_tile(&tg, id, &base_m3b, &regional_prod, &[], &k7p, threads);
        let q_all = dequantise(&quantise(&res.change));
        let ox = (id.ti - min_ti) as usize * spec.tile;
        let oy = (id.tj - min_tj) as usize * spec.tile;
        for cj in 0..spec.tile {
            for ci in 0..spec.tile {
                let dst = (oy + cj) * LW + (ox + ci);
                // Store total terrain height = base_m3b(dst) + K7_L_quantised(dst)
                let b_p = base_m3b(dir_loc(lx0 + ox + ci, ly0 + oy + cj));
                prod_k7_loc[dst] = b_p + f64::from(q_all[cj * spec.tile + ci]);
            }
        }
    }
    let prod_e3p_loc = bspline_smooth_l(&b_loc, &prod_k7_loc, LW, LH);
    let prod_z_reg: Vec<f64> = front_prod.solve.zs.iter().map(|&v| f64::from(v)).collect();
    println!("[A1] Production Square K5+K7(4 tiles)+e3p on M3b valley finished in {:.2}s", t_prod.elapsed().as_secs_f64());

    // ---------------------------------------------------------------------
    // A2: PROMOTABLE 814m VORONOI K5 -> 204m VORONOI -> 102m K7 + e3p + VALIDATED RIVER GRAPH!
    // ---------------------------------------------------------------------
    let t_voro = Instant::now();
    // Level 0: 814 m Voronoi (448 x 448, global origin (ri0, rj0) on Face 2 -> CON-30 compliant!)
    let vg_814 = VoronoiGrid::build(2, ri0 as i64, rj0 as i64, RW, RH, dx_reg, SEED ^ 0x8140_0001, 1, threads);
    let n814 = RW * RH;
    let mut zb_814 = vec![0.0; n814];
    let mut z0_814 = vec![0.0; n814];
    let mut k_814 = vec![0.0; n814];
    let mut u_814 = vec![0.0; n814];
    let mut rw_814 = vec![0.0; n814];
    let mut ro_814 = vec![0.0; n814];
    let mut inflow_a_814 = vec![0.0; n814];
    let mut inflow_q_814 = vec![0.0; n814];
    let mut out_814 = vec![false; n814];

    for j in 0..RH {
        for i in 0..RW {
            let p = j * RW + i;
            let gi = ri0 as f64 + vg_814.px[p];
            let gj = rj0 as f64 + vg_814.py[p];
            let d = dir_reg(gi, gj);
            let b = f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("b814"));
            let (cx, cy) = reg_to_cont(gi, gj);
            let d_m3b = cont.vg.eval_mls(&delta_cont_m3b, cx, cy, 1.95);
            zb_814[p] = b;
            z0_814[p] = if b <= 0.0 { b } else { (b + d_m3b).max(if b > 20.0 { 8.0 } else { EPS_M }) };
            let rk = inputs.carve_factor(d) * inputs.climate_k(d, z0_814[p]).k;
            k_814[p] = k5_erodibility(rk, K5_K_EXPONENT);
            u_814[p] = inputs.uplift_at(d);
            let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
            rw_814[p] = discharge_weight(ro);
            ro_814[p] = ro * 1e-3 / SECONDS_PER_YEAR;
            if b <= 0.0 || i == 0 || j == 0 || i + 1 == RW || j + 1 == RH {
                out_814[p] = true;
            }
            // Inject continental M3b upstream discharge on the outer 12-cell inflow ring (so the 745k km2 Grand River carries full trunk power!)
            let on_rim = i < 12 || i + 12 >= RW || j < 12 || j + 12 >= RH;
            if on_rim && !out_814[p] {
                let a_c = cont.vg.eval_mls(&h_m3b.a_geo, cx, cy, 1.8).max(0.0);
                let q_c = cont.vg.eval_mls(&h_m3b.q_w, cx, cy, 1.8).max(0.0);
                // Split continental cell inflow across ~12 fine sites entering that rim cell
                inflow_a_814[p] = a_c / 12.0;
                inflow_q_814[p] = q_c / 12.0;
            }
        }
    }

    let cfg_814 = VoroSolveCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.045,
        a_hill_cells: 10.0, ridge_preserve: true, breach_max_m: 500.0, max_area: 0.0,
        incise_only: false, k_boost: None, primer_rounds: 0, forced_next: None,
        inflow_area: Some(&inflow_a_814),
    };
    let (z_814, area_814_mfd) = solve_voronoi_k5(&vg_814, &z0_814, Some(&k_814), Some(&u_814), Some(&rw_814), &out_814, &cfg_814);
    let delta_814_total: Vec<f64> = z_814.iter().zip(zb_814.iter()).map(|(z, b)| z - b).collect();
    let h_814 = extract_voronoi_hydro(
        &vg_814, &z_814, &rw_814, &ro_814, &out_814,
        Some(&inflow_a_814), Some(&inflow_q_814), 16.0 * dx_reg * dx_reg,
    );

    // VALIDATE Level::H1 canonical river_graph::Graph (GEN-189)!!
    let (rg_h1, rg_h1_bytes) = build_and_validate_canonical_graph(
        0, Level::H1, REGIONAL as u64, &vg_814, &h_814, &out_814, 1,
    ).expect("H1 canonical river_graph::validate must pass with 0 violations");
    println!(
        "[A2-H1] 814m Voronoi K5 + GEN-189 RiverGraph PASS: {} nodes, {} reaches, {} KB canonical text (0 violations!)",
        rg_h1.nodes.len(), rg_h1.reaches.len(), rg_h1_bytes / 1024
    );

    // Level 1: 204 m Intermediate Voronoi (768 x 768 covering the 2x2 production K7 tile core!)
    let w204 = CORE_REG * 4; // 768
    let h204 = CORE_REG * 4; // 768
    let dx_204 = dx_reg / 4.0; // ~203.6 m
    let vg_204 = VoronoiGrid::build(2, (i0 * 4) as i64, (j0 * 4) as i64, w204, h204, dx_204, SEED ^ 0x2040_0002, 1, threads);
    let n204 = w204 * h204;

    // Transfer 814m delta + inflow directly onto 204m Voronoi sites via Wendland C2 MLS
    let d814_on_204 = vg_814.eval_mls_to_voro(&delta_814_total, &vg_204, MARGIN as f64, MARGIN as f64, 0.25, 1.80, threads);
    let a814_on_204 = vg_814.eval_mls_to_voro(&area_814_mfd, &vg_204, MARGIN as f64, MARGIN as f64, 0.25, 1.75, threads);
    let q814_on_204 = vg_814.eval_mls_to_voro(&h_814.q_w, &vg_204, MARGIN as f64, MARGIN as f64, 0.25, 1.75, threads);

    let mut zb_204 = vec![0.0; n204];
    let mut z0_204 = vec![0.0; n204];
    let mut k_204 = vec![0.0; n204];
    let mut rw_204 = vec![0.0; n204];
    let mut ro_204 = vec![0.0; n204];
    let mut inf_a_204 = vec![0.0; n204];
    let mut inf_q_204 = vec![0.0; n204];
    let mut out_204 = vec![false; n204];

    for j in 0..h204 {
        for i in 0..w204 {
            let p = j * w204 + i;
            let gi = i0 as f64 + vg_204.px[p] * 0.25;
            let gj = j0 as f64 + vg_204.py[p] * 0.25;
            let d = dir_reg(gi, gj);
            let b = f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("b204"));
            zb_204[p] = b;
            z0_204[p] = if b <= 0.0 { b } else { (b + d814_on_204[p]).max(EPS_M) };
            let rk = inputs.carve_factor(d) * inputs.climate_k(d, z0_204[p]).k;
            k_204[p] = k5_erodibility(rk, K5_K_EXPONENT);
            let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
            rw_204[p] = discharge_weight(ro);
            ro_204[p] = ro * 1e-3 / SECONDS_PER_YEAR;
            if b <= 0.0 || i == 0 || j == 0 || i + 1 == w204 || j + 1 == h204 {
                out_204[p] = true;
            }
            let on_rim = i < 8 || i + 8 >= w204 || j < 8 || j + 8 >= h204;
            if on_rim && !out_204[p] {
                inf_a_204[p] = a814_on_204[p].max(0.0) * 0.25;
                inf_q_204[p] = q814_on_204[p].max(0.0) * 0.25;
            }
        }
    }

    let cfg_204 = VoroSolveCfg {
        rounds: 2, steps_per_round: 3, k_dt: 0.032, mfd_p: 1.30, diff_kappa: 0.032,
        a_hill_cells: 16.0, ridge_preserve: true, breach_max_m: 140.0,
        max_area: 120.0 * dx_204 * dx_204, incise_only: true,
        k_boost: None, primer_rounds: 0, forced_next: None, inflow_area: Some(&inf_a_204),
    };
    let (z_204, _) = solve_voronoi_k5(&vg_204, &z0_204, Some(&k_204), None, Some(&rw_204), &out_204, &cfg_204);
    let delta_204_total: Vec<f64> = z_204.iter().zip(zb_204.iter()).map(|(z, b)| z - b).collect();
    let h_204 = extract_voronoi_hydro(
        &vg_204, &z_204, &rw_204, &ro_204, &out_204,
        Some(&inf_a_204), Some(&inf_q_204), 24.0 * dx_204 * dx_204,
    );

    // VALIDATE 204 m high-res canonical river_graph::Graph (Level::L domain)!
    let (rg_204, rg_204_bytes) = build_and_validate_canonical_graph(
        0, Level::L, (REGIONAL * 4) as u64, &vg_204, &h_204, &out_204, 2,
    ).expect("204m canonical river_graph::validate must pass with 0 violations");
    let max_qw_204 = h_204.q_w.iter().copied().fold(0.0f64, f64::max);
    println!(
        "[A2-204m] 204m Voronoi + GEN-189 RiverGraph PASS: {} nodes, {} reaches, {} KB canonical text (0 violations!) | peak Q_w={:.0} m3/s",
        rg_204.nodes.len(), rg_204.reaches.len(), rg_204_bytes / 1024, max_qw_204
    );

    // Level 2: 102 m Local Production K7 Grid (1536 x 1536 = 2x2 production 768x768 tiles!)
    let d204_on_loc = vg_204.eval_mls_to_grid(&delta_204_total, LW, LH, 0.0, 0.0, 0.5, 1.75, threads);
    let s0_204_loc: Vec<f64> = b_loc
        .iter()
        .zip(d204_on_loc.iter())
        .map(|(&b, &d)| if b <= 0.0 { b } else { (b + d).max(EPS_M) })
        .collect();
    let z_102_raw = run_k7_mfd_sharp(&s0_204_loc, LW, LH, dx_loc, 0.028, 3, 72.0, SEED, threads);

    // Real production kind 13 `L = z - B` 0.25m i16 quantise -> dequantise + runtime `e3p` B-spline!
    let l_f32: Vec<f32> = z_102_raw.iter().zip(b_loc.iter()).map(|(z, b)| (z - b) as f32).collect();
    let l_q = dequantise(&quantise(&l_f32));
    let z_102_quant: Vec<f64> = b_loc.iter().zip(l_q.iter()).map(|(&b, &q)| b + f64::from(q)).collect();
    let z_102_e3p = bspline_smooth_l(&b_loc, &z_102_quant, LW, LH);

    // Runtime ADR 0114 sub-cell smooth-min bed overlay from the validated 204m vector River Graph!
    let z_102_subcell = apply_subcell_river_bed(&vg_204, &h_204, &out_204, &z_102_e3p, LW, LH, dx_loc, 2.0, 3);
    println!("[A2-102m] Full 814m -> 204m -> 102m K7(kind 13) + e3p + sub-cell RG finished in {:.2}s", t_voro.elapsed().as_secs_f64());

    // ---------------------------------------------------------------------
    // METRICS & VECTOR-TO-TERRAIN ALIGNMENT REPORT
    // ---------------------------------------------------------------------
    let z_814_reg_grid = vg_814.eval_mls_to_grid(&z_814, RW, RH, 0.0, 0.0, 1.0, 1.85, threads);
    println!("\n--- 102 m Surface Quality Metrics (Face 2 M3b Gorge, 2x2 Production K7 Tiles, 156 km) ---");
    eval_metrics_line("Base B (K3 C1)", &b_loc, &prod_z_reg, dx_loc, dx_reg);
    eval_metrics_line("PROD_M3b_K7 (sq)", &prod_k7_loc, &prod_z_reg, dx_loc, dx_reg);
    eval_metrics_line("PROD_M3b_e3p (sq)", &prod_e3p_loc, &prod_z_reg, dx_loc, dx_reg);
    eval_metrics_line("VORO_2L_S0 (204m)", &s0_204_loc, &z_814_reg_grid, dx_loc, dx_reg);
    eval_metrics_line("VORO_2L_K7 (i16)", &z_102_quant, &z_814_reg_grid, dx_loc, dx_reg);
    eval_metrics_line("VORO_2L_e3p", &z_102_e3p, &z_814_reg_grid, dx_loc, dx_reg);
    eval_metrics_line("VORO_2L_SUBCELL", &z_102_subcell, &z_814_reg_grid, dx_loc, dx_reg);

    let al_quant = measure_vector_terrain_alignment(&vg_204, &h_204, &out_204, &z_102_quant, LW, LH, dx_loc, 2.0, 3);
    let al_e3p = measure_vector_terrain_alignment(&vg_204, &h_204, &out_204, &z_102_e3p, LW, LH, dx_loc, 2.0, 3);
    let al_sub = measure_vector_terrain_alignment(&vg_204, &h_204, &out_204, &z_102_subcell, LW, LH, dx_loc, 2.0, 3);
    println!("\n--- Vector River-Graph (204m, Strahler >= 3) Alignment vs 102 m Surface ---");
    println!("  vs K7 i16 (B+L)   : samples={} | mean|dz|={:.2}m p95={:.2}m | lateral offset mean={:.1}m p95={:.1}m",
        al_quant.samples, al_quant.mean_abs_dz_m, al_quant.p95_abs_dz_m, al_quant.mean_lateral_offset_m, al_quant.p95_lateral_offset_m);
    println!("  vs Runtime e3p    : samples={} | mean|dz|={:.2}m p95={:.2}m | lateral offset mean={:.1}m p95={:.1}m",
        al_e3p.samples, al_e3p.mean_abs_dz_m, al_e3p.p95_abs_dz_m, al_e3p.mean_lateral_offset_m, al_e3p.p95_lateral_offset_m);
    println!("  vs e3p + SubCell  : samples={} | mean|dz|={:.2}m p95={:.2}m | lateral offset mean={:.1}m p95={:.1}m",
        al_sub.samples, al_sub.mean_abs_dz_m, al_sub.p95_abs_dz_m, al_sub.mean_lateral_offset_m, al_sub.p95_lateral_offset_m);

    // ---------------------------------------------------------------------
    // RENDER PIXEL-ALIGNED 512x512 PANELS FOR LOOK-VIEWER
    // ---------------------------------------------------------------------
    let panel_dir = data_dir().join("scratch/m3b_multiscale_panels");
    fs::create_dir_all(&panel_dir).unwrap();

    // Auto-find two dramatic 512x512 native 102m (52 km) zoom boxes:
    //   Zoom A: centered right on the highest-discharge main Grand River gorge trunk!
    //   Zoom B: centered on a major Strahler 3/4 alpine tributary confluence!
    let mut best_trunk_p = 0usize;
    let mut best_trunk_q = -1.0f64;
    for j in 140..h204 - 140 {
        for i in 140..w204 - 140 {
            let p = j * w204 + i;
            if !out_204[p] && h_204.q_w[p] > best_trunk_q {
                best_trunk_q = h_204.q_w[p];
                best_trunk_p = p;
            }
        }
    }
    let za_x0 = ((vg_204.px[best_trunk_p] * 2.0) as usize).saturating_sub(256).min(LW - 512);
    let za_y0 = ((vg_204.py[best_trunk_p] * 2.0) as usize).saturating_sub(256).min(LH - 512);

    // Zoom B: pick an alpine flank quadrant away from Zoom A center with high relief + Strahler >= 3 confluence
    let mut zb_x0 = (LW / 2).saturating_sub(256);
    let mut zb_y0 = (LH / 2).saturating_sub(256);
    let mut best_b_score = -1.0f64;
    for j in 140..h204 - 140 {
        for i in 140..w204 - 140 {
            let p = j * w204 + i;
            if out_204[p] || h_204.strahler[p] < 3 { continue; }
            let lx = vg_204.px[p] * 2.0;
            let ly = vg_204.py[p] * 2.0;
            let dist_a = libm::hypot(lx - (za_x0 as f64 + 256.0), ly - (za_y0 as f64 + 256.0));
            if dist_a < 380.0 { continue; }
            let sc = z_204[p].max(0.0) * libm::sqrt(h_204.q_w[p].max(1.0));
            if sc > best_b_score {
                best_b_score = sc;
                zb_x0 = (lx as usize).saturating_sub(256).min(LW - 512);
                zb_y0 = (ly as usize).saturating_sub(256).min(LH - 512);
            }
        }
    }
    println!("[zoom] Gorge Zoom A loc=({za_x0},{za_y0}) Q_w={best_trunk_q:.0} m3/s | Alpine Trib Zoom B loc=({zb_x0},{zb_y0})");

    let ov_all = (0, 0, LW);
    let za = (za_x0, za_y0, 512);
    let zb = (zb_x0, zb_y0, 512);
    let rg_ov = Some((&vg_204, &h_204, out_204.as_slice(), 2.0, 3u8));
    let rg_ov_zoom = Some((&vg_204, &h_204, out_204.as_slice(), 2.0, 2u8));

    // View 1: Full 156 km (2x2 Production K7 Tiles, yellow dashed tile seam!)
    render_hillshade_512(&b_loc, LW, LH, dx_loc, ov_all, true, false, None, Some(768), "0. K3 BASE B (156KM, 2X2 TILES)")
        .write_png(&panel_dir.join("v1_0_base.png")).unwrap();
    render_hillshade_512(&prod_e3p_loc, LW, LH, dx_loc, ov_all, true, false, None, Some(768), "1. PROD SQ K5+K7+E3P (ON M3b)")
        .write_png(&panel_dir.join("v1_1_prod_sq.png")).unwrap();
    render_hillshade_512(&s0_204_loc, LW, LH, dx_loc, ov_all, true, false, None, Some(768), "2. VORO 814M->204M STAGE (M3b)")
        .write_png(&panel_dir.join("v1_2_voro_204.png")).unwrap();
    render_hillshade_512(&z_102_e3p, LW, LH, dx_loc, ov_all, true, false, None, Some(768), "3. VORO 2L+K7(I16)+E3P (102M)")
        .write_png(&panel_dir.join("v1_3_voro_e3p.png")).unwrap();
    render_hillshade_512(&z_102_subcell, LW, LH, dx_loc, ov_all, true, false, rg_ov, Some(768), "4. VORO+SUBCELL + GEN-189 RG")
        .write_png(&panel_dir.join("v1_4_voro_rg.png")).unwrap();

    // View 2: Native 1:1 102 m Gorge Trunk Zoom (52 km, greyscale hillshade exposes ANY grid artifacts!)
    render_hillshade_512(&prod_k7_loc, LW, LH, dx_loc, za, true, true, None, Some(768), "GORGE 102M: PROD SQ K7 (RAW)")
        .write_png(&panel_dir.join("v2_0_prod_k7.png")).unwrap();
    render_hillshade_512(&prod_e3p_loc, LW, LH, dx_loc, za, true, true, None, Some(768), "GORGE 102M: PROD SQ + E3P")
        .write_png(&panel_dir.join("v2_1_prod_e3p.png")).unwrap();
    render_hillshade_512(&z_102_e3p, LW, LH, dx_loc, za, true, true, None, Some(768), "GORGE 102M: VORO 2L + E3P")
        .write_png(&panel_dir.join("v2_2_voro_e3p.png")).unwrap();
    render_hillshade_512(&z_102_subcell, LW, LH, dx_loc, za, true, true, None, Some(768), "GORGE 102M: + SUB-CELL BED")
        .write_png(&panel_dir.join("v2_3_voro_subcell.png")).unwrap();
    render_hillshade_512(&z_102_subcell, LW, LH, dx_loc, za, true, false, rg_ov_zoom, Some(768), "GORGE 102M: + VECTOR RG OVERLAY")
        .write_png(&panel_dir.join("v2_4_voro_rg.png")).unwrap();

    // View 3: Native 1:1 102 m Alpine Tributary Confluence Zoom (52 km)
    render_hillshade_512(&prod_k7_loc, LW, LH, dx_loc, zb, true, true, None, Some(768), "TRIB 102M: PROD SQ K7 (RAW)")
        .write_png(&panel_dir.join("v3_0_prod_k7.png")).unwrap();
    render_hillshade_512(&prod_e3p_loc, LW, LH, dx_loc, zb, true, true, None, Some(768), "TRIB 102M: PROD SQ + E3P")
        .write_png(&panel_dir.join("v3_1_prod_e3p.png")).unwrap();
    render_hillshade_512(&z_102_e3p, LW, LH, dx_loc, zb, true, true, None, Some(768), "TRIB 102M: VORO 2L + E3P")
        .write_png(&panel_dir.join("v3_2_voro_e3p.png")).unwrap();
    render_hillshade_512(&z_102_subcell, LW, LH, dx_loc, zb, true, false, rg_ov_zoom, Some(768), "TRIB 102M: + VECTOR RG OVERLAY")
        .write_png(&panel_dir.join("v3_3_voro_rg.png")).unwrap();

    println!("[Part A] 4-scale M3b cascade complete in {:.1}s -> {}", t_all.elapsed().as_secs_f64(), panel_dir.display());
}
