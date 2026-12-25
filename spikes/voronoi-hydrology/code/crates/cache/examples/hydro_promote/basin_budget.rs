//! Real Rust solver data exporter for the Interactive Basin Budget / Donor-Lock UI Preview.
//!
//! Promotion target: `crates/editor/src/basin_budget.rs`
//!
//! Solves real Seed-14 `Face(2)` continental Voronoi K5 scenarios across 3 authoring presets and
//! multiple BasinRole (`Free` / `Donor` / `Protected`) lock combinations, computing exact:
//! - Per-basin area (km2), discharge Q_w (m3/s), and % change vs M0
//! - Exact `RegionLayout::PRODUCTION` (128x128 tiles/face, 768x768 local cells) K7 tile re-bake counts!
//! - Downstream river-starvation uplift stats (+m where donor valleys lose stream power)
//! - Compact 160x160 raster maps (base terrain, baseline basin ids, per-scenario piracy & delta-z)
//!   and simplified continuous vector river polylines exported to JSON for zero-fake-data UI interactivity.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::time::Instant;

use crate::cascade::{data_dir, ContinentData, CH, CW, GRAND_RIVER_WP, S0, S1, T0, T1};
use crate::graph_bridge::{extract_voronoi_hydro, VoronoiHydro};
use crate::primer::{
    graded_bed_profile, path_distance_field, prepare_soft_primer_inputs, route_primer_path, BasinRole,
};
use crate::voronoi::{smoothstep, solve_voronoi_k5, VoroSolveCfg, EPS_M};

const GRID_OUT: usize = 160; // Compact crisp canvas resolution for instant zero-lag phone UI

struct PresetDef {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    waypoints: [(f64, f64); 3],
    target_box: (f64, f64, f64, f64), // (min_x, max_x, min_y, max_y) for emergent outlet search
}

const PRESETS: [PresetDef; 3] = [
    PresetDef {
        id: "grand_river",
        title: "Trans-Cordillera Grand River",
        subtitle: "NE Plateau (B3) -> Piedmont Trunk (B1) -> NW Ocean Bay across Andean divide",
        waypoints: GRAND_RIVER_WP,
        target_box: (120.0, 240.0, 95.0, 260.0),
    },
    PresetDef {
        id: "north_diversion",
        title: "Northern Plateau Cross-Divide",
        subtitle: "East Highlands (B5) -> North Basin (B3) -> NW Coast Fjord",
        waypoints: [(418.0, 148.0), (326.0, 108.0), (204.0, 128.0)],
        target_box: (155.0, 265.0, 40.0, 175.0),
    },
    PresetDef {
        id: "south_rift",
        title: "Southern Andean Rift River",
        subtitle: "SE Piedmont (B1) -> South-Central (B4) -> SW Pacific Coast across snow peaks",
        waypoints: [(280.0, 280.0), (218.0, 340.0), (88.0, 382.0)],
        target_box: (35.0, 150.0, 310.0, 440.0),
    },
];

struct LockConfig {
    key: &'static str,
    label: &'static str,
    mode: &'static str, // "m1_post" | "m2_naive" | "m3_soft"
    protected: &'static [usize], // indices into top_basins 0..6
    donors: &'static [usize],
}

const CONFIGS: [LockConfig; 8] = [
    LockConfig { key: "m1_post", label: "M1 · Post-K5 Output Only (C2)", mode: "m1_post", protected: &[], donors: &[] },
    LockConfig { key: "m2_naive", label: "M2 · Naive Hard Primer (C3)", mode: "m2_naive", protected: &[], donors: &[] },
    LockConfig { key: "free", label: "M3 · All Basins Free (Max C1b)", mode: "m3_soft", protected: &[], donors: &[] },
    LockConfig { key: "prot_b3", label: "M3 · Protect B3 (North)", mode: "m3_soft", protected: &[2], donors: &[0] },
    LockConfig { key: "prot_b1", label: "M3 · Protect B1 (SE Gulf)", mode: "m3_soft", protected: &[0], donors: &[2] },
    LockConfig { key: "prot_b5", label: "M3 · Protect B5 (East)", mode: "m3_soft", protected: &[4], donors: &[0, 2] },
    LockConfig { key: "prot_b3_b5", label: "M3 · Protect B3 + B5 (B1 Donor)", mode: "m3_soft", protected: &[2, 4], donors: &[0] },
    LockConfig { key: "prot_b1_b3", label: "M3 · Protect B1 + B3 (Strict)", mode: "m3_soft", protected: &[0, 2], donors: &[3, 4] },
];

fn same_cluster(cont: &ContinentData, a: u32, b: u32) -> bool {
    if a == u32::MAX || b == u32::MAX {
        return false;
    }
    libm::hypot(
        cont.vg.px[a as usize] - cont.vg.px[b as usize],
        cont.vg.py[a as usize] - cont.vg.py[b as usize],
    ) <= 4.5
}

fn count_rebake_k7_tiles(cont: &ContinentData, z_cur: &[f64]) -> usize {
    // Production Face(2) has 128 x 128 K7 tiles (each tile = 768 local = 96 regional = 1/128 of face).
    let mut dirty: HashSet<(u32, u32)> = HashSet::new();
    for p in 0..CW * CH {
        if cont.outlet[p] {
            continue;
        }
        if (z_cur[p] - cont.z_m0[p]).abs() > 2.0 {
            let s = S0 + (cont.vg.px[p] / CW as f64) * (S1 - S0);
            let t = T1 - (cont.vg.py[p] / CH as f64) * (T1 - T0);
            let ti = (((s + 1.0) * 0.5 * 128.0).floor() as i64).clamp(0, 127) as u32;
            let tj = (((t + 1.0) * 0.5 * 128.0).floor() as i64).clamp(0, 127) as u32;
            dirty.insert((ti, tj));
        }
    }
    dirty.len()
}

fn extract_compact_rivers(cont: &ContinentData, h: &VoronoiHydro, min_ord: u8) -> Vec<[i32; 5]> {
    // Returns compact segments [x0, y0, x1, y1, ord] in 0..1600 (10x of 160 grid for crisp sub-pixel canvas vectors!)
    let scale = (GRID_OUT as f64 * 10.0) / CW as f64;
    let mut segs = Vec::new();
    for p in 0..CW * CH {
        let ord = h.strahler[p];
        if ord < min_ord || cont.outlet[p] {
            continue;
        }
        let r = h.steepest[p];
        if r == u32::MAX {
            continue;
        }
        let r = r as usize;
        segs.push([
            (cont.vg.px[p] * scale).round() as i32,
            (cont.vg.py[p] * scale).round() as i32,
            (cont.vg.px[r] * scale).round() as i32,
            (cont.vg.py[r] * scale).round() as i32,
            i32::from(ord),
        ]);
    }
    segs
}

/// Runs real Voronoi K5 across all 3 presets x 8 lock configs and writes `<ART>/scratch/basin_budget_data.json`.
pub fn generate_basin_budget_dataset(cont: &ContinentData) {
    let t0 = Instant::now();
    println!("\n=== PART B: GENERATING REAL BASIN BUDGET / DONOR-LOCK DATASET ===");

    let n = CW * CH;
    // Baseline per-basin area & Q_w
    let mut base_b_area = [0.0f64; 6];
    let mut base_b_qw = [0.0f64; 6];
    for p in 0..n {
        if cont.outlet[p] { continue; }
        let bo = cont.h_m0.basin_outlet[p];
        for b in 0..6 {
            if same_cluster(cont, bo, cont.top_basins[b].0) {
                base_b_area[b] += cont.vg.area_m2[p] * 1e-6;
                base_b_qw[b] += cont.vg.area_m2[p] * cont.ro_ms[p];
            }
        }
    }

    // Build compact 160x160 base terrain height + hillshade + baseline basin id grid (0..5 = top 6, 6 = other land, 7 = ocean)
    let mut base_z_q = Vec::with_capacity(GRID_OUT * GRID_OUT);
    let mut base_shade = Vec::with_capacity(GRID_OUT * GRID_OUT);
    let mut base_bid = Vec::with_capacity(GRID_OUT * GRID_OUT);
    for gy in 0..GRID_OUT {
        let cy = (gy * CH / GRID_OUT).min(CH - 1);
        for gx in 0..GRID_OUT {
            let cx = (gx * CW / GRID_OUT).min(CW - 1);
            let p = cy * CW + cx;
            base_z_q.push(cont.z_m0[p].round() as i32);
            let xm = cx.saturating_sub(1);
            let xp = (cx + 1).min(CW - 1);
            let ym = cy.saturating_sub(1);
            let yp = (cy + 1).min(CH - 1);
            let gx_s = (cont.z_m0[cy * CW + xp] - cont.z_m0[cy * CW + xm]) / (2.0 * cont.vg.dx) * 2.6;
            let gy_s = (cont.z_m0[yp * CW + cx] - cont.z_m0[ym * CW + cx]) / (2.0 * cont.vg.dx) * 2.6;
            let sh = ((-gx_s * -0.6 - gy_s * -0.6 + 0.55) / libm::sqrt(gx_s * gx_s + gy_s * gy_s + 1.0)).clamp(0.15, 1.0);
            base_shade.push((sh * 255.0).round() as u8);
            let bid = if cont.outlet[p] {
                7u8
            } else {
                let bo = cont.h_m0.basin_outlet[p];
                (0..6).find(|&b| same_cluster(cont, bo, cont.top_basins[b].0)).map_or(6u8, |b| b as u8)
            };
            base_bid.push(bid);
        }
    }
    let m0_rivers = extract_compact_rivers(cont, &cont.h_m0, 3);

    // Compute per-basin centroid on 160x160 for clickable labels
    let mut b_cx = [0.0; 6];
    let mut b_cy = [0.0; 6];
    let mut b_cnt = [0usize; 6];
    for gy in 0..GRID_OUT {
        for gx in 0..GRID_OUT {
            let b = base_bid[gy * GRID_OUT + gx] as usize;
            if b < 6 {
                b_cx[b] += gx as f64;
                b_cy[b] += gy as f64;
                b_cnt[b] += 1;
            }
        }
    }

    let mut json = String::with_capacity(2_000_000);
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"grid\": {GRID_OUT},");
    let _ = writeln!(json, "  \"continent_km\": 5004,");
    let _ = writeln!(json, "  \"total_face_k7_tiles\": 16384,");

    // Top 6 basins metadata
    let _ = writeln!(json, "  \"basins\": [");
    let colors = ["#4294c4", "#5ca860", "#9876c6", "#c09854", "#52b0a8", "#a86c80"];
    for b in 0..6 {
        let cx = if b_cnt[b] > 0 { b_cx[b] / b_cnt[b] as f64 } else { 80.0 };
        let cy = if b_cnt[b] > 0 { b_cy[b] / b_cnt[b] as f64 } else { 80.0 };
        let comma = if b + 1 == 6 { "" } else { "," };
        let _ = writeln!(
            json,
            "    {{\"id\":{b},\"code\":\"B{}\",\"name\":\"{}\",\"color\":\"{}\",\"base_km2\":{:.0},\"base_qw\":{:.0},\"cx\":{:.1},\"cy\":{:.1}}}{comma}",
            b + 1, cont.top_basins[b].2, colors[b], base_b_area[b], base_b_qw[b], cx, cy
        );
    }
    let _ = writeln!(json, "  ],");

    // Base rasters & M0 rivers
    let _ = write!(json, "  \"base_z\": [");
    for (i, v) in base_z_q.iter().enumerate() {
        if i > 0 { json.push(','); }
        let _ = write!(json, "{v}");
    }
    let _ = writeln!(json, "],");
    let _ = write!(json, "  \"base_shade\": [");
    for (i, v) in base_shade.iter().enumerate() {
        if i > 0 { json.push(','); }
        let _ = write!(json, "{v}");
    }
    let _ = writeln!(json, "],");
    let _ = write!(json, "  \"base_bid\": [");
    for (i, v) in base_bid.iter().enumerate() {
        if i > 0 { json.push(','); }
        let _ = write!(json, "{v}");
    }
    let _ = writeln!(json, "],");
    let _ = write!(json, "  \"m0_rivers\": [");
    for (i, s) in m0_rivers.iter().enumerate() {
        if i > 0 { json.push(','); }
        let _ = write!(json, "[{},{},{},{},{}]", s[0], s[1], s[2], s[3], s[4]);
    }
    let _ = writeln!(json, "],");

    // Run presets x lock configs!
    let _ = writeln!(json, "  \"presets\": [");
    for (pi, preset) in PRESETS.iter().enumerate() {
        let _ = writeln!(json, "    {{");
        let _ = writeln!(json, "      \"id\": \"{}\",", preset.id);
        let _ = writeln!(json, "      \"title\": \"{}\",", preset.title);
        let _ = writeln!(json, "      \"subtitle\": \"{}\",", preset.subtitle);
        let wp_scale = GRID_OUT as f64 / CW as f64;
        let _ = writeln!(
            json,
            "      \"waypoints\": [[{:.1},{:.1}],[{:.1},{:.1}],[{:.1},{:.1}]],",
            preset.waypoints[0].0 * wp_scale, preset.waypoints[0].1 * wp_scale,
            preset.waypoints[1].0 * wp_scale, preset.waypoints[1].1 * wp_scale,
            preset.waypoints[2].0 * wp_scale, preset.waypoints[2].1 * wp_scale,
        );
        let _ = writeln!(json, "      \"scenarios\": {{");

        for (ci, cfg) in CONFIGS.iter().enumerate() {
            let ts = Instant::now();
            let mut roles = vec![BasinRole::Free; n];
            for p in 0..n {
                if cont.outlet[p] { continue; }
                let bo = cont.h_m0.basin_outlet[p];
                for &bi in cfg.protected {
                    if same_cluster(cont, bo, cont.top_basins[bi].0) {
                        roles[p] = BasinRole::Protected;
                    }
                }
                if roles[p] == BasinRole::Free {
                    for &bi in cfg.donors {
                        if same_cluster(cont, bo, cont.top_basins[bi].0) {
                            roles[p] = BasinRole::Donor;
                        }
                    }
                }
            }

            let is_phys = cfg.mode == "m3_soft";
            let path = route_primer_path(
                &cont.vg,
                &cont.outlet,
                &preset.waypoints,
                if is_phys { Some(&cont.z_m0) } else { None },
                if is_phys { Some(&cont.h_m0.area_mfd) } else { None },
                if is_phys { Some(&cont.k) } else { None },
                if is_phys { Some(&roles) } else { None },
                if is_phys { 2.2 } else { 0.0 },
            );

            let z_cur: Vec<f64> = match cfg.mode {
                "m1_post" => {
                    let mut z = cont.z_m0.clone();
                    let bed = graded_bed_profile(&cont.vg, &path, &cont.z_m0);
                    let (dp, np) = path_distance_field(&cont.vg, &path, 5.0);
                    for p in 0..n {
                        if cont.outlet[p] || dp[p] > 3.2 { continue; }
                        let wall = bed[np[p]] + 240.0 * libm::pow(dp[p], 1.35);
                        let w = 1.0 - smoothstep(0.6, 3.2, dp[p]);
                        z[p] = z[p].min(z[p] * (1.0 - w) + wall.min(z[p]) * w).max(EPS_M);
                    }
                    z
                }
                "m2_naive" => {
                    let mut zb2 = cont.zb.clone();
                    let bed = graded_bed_profile(&cont.vg, &path, &cont.zb);
                    let (dp, np) = path_distance_field(&cont.vg, &path, 10.0);
                    let mut kb = vec![1.0; n];
                    let mut fnx = vec![u32::MAX; n];
                    for i in 0..path.len().saturating_sub(1) {
                        fnx[path[i]] = path[i + 1] as u32;
                    }
                    for p in 0..n {
                        if cont.outlet[p] || dp[p] > 8.0 { continue; }
                        let env = bed[np[p]] + 180.0 * dp[p];
                        let w = 1.0 - smoothstep(0.0, 6.5, dp[p]);
                        zb2[p] = (zb2[p] * (1.0 - w) + env.min(zb2[p]) * w).max(EPS_M);
                        kb[p] = 1.0 + 2.4 * (1.0 - smoothstep(0.0, 5.0, dp[p]));
                    }
                    let sc = VoroSolveCfg {
                        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
                        a_hill_cells: 10.0, ridge_preserve: false, breach_max_m: 500.0, max_area: 0.0,
                        incise_only: false, k_boost: Some(&kb), primer_rounds: 3, forced_next: Some(&fnx), inflow_area: None,
                    };
                    solve_voronoi_k5(&cont.vg, &zb2, Some(&cont.k), Some(&cont.u), Some(&cont.rw), &cont.outlet, &sc).0
                }
                _ => {
                    let any_prot = !cfg.protected.is_empty();
                    let (zb_p, kb, lock_b) =
                        prepare_soft_primer_inputs(&cont.vg, &cont.zb, &cont.outlet, &path, &roles, any_prot);
                    let sc = VoroSolveCfg {
                        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
                        a_hill_cells: 10.0, ridge_preserve: false, breach_max_m: 500.0, max_area: 0.0,
                        incise_only: false, k_boost: Some(&kb), primer_rounds: 2, forced_next: None, inflow_area: None,
                    };
                    let mut z = solve_voronoi_k5(&cont.vg, &zb_p, Some(&cont.k), Some(&cont.u), Some(&cont.rw), &cont.outlet, &sc).0;
                    if any_prot {
                        for p in 0..n {
                            if !cont.outlet[p] && lock_b[p] > 0.0 {
                                z[p] = z[p] * (1.0 - lock_b[p]) + cont.z_m0[p] * lock_b[p];
                            }
                        }
                    }
                    z
                }
            };

            let h_cur = extract_voronoi_hydro(&cont.vg, &z_cur, &cont.rw, &cont.ro_ms, &cont.outlet, None, None, 10.0 * cont.vg.dx * cont.vg.dx);

            // Detect emergent outlet inside preset.target_box
            let mut base_a: HashMap<u32, f64> = HashMap::new();
            let mut cur_a: HashMap<u32, f64> = HashMap::new();
            for p in 0..n {
                if cont.outlet[p] { continue; }
                let akm = cont.vg.area_m2[p] * 1e-6;
                if cont.h_m0.basin_outlet[p] != u32::MAX { *base_a.entry(cont.h_m0.basin_outlet[p]).or_insert(0.0) += akm; }
                if h_cur.basin_outlet[p] != u32::MAX { *cur_a.entry(h_cur.basin_outlet[p]).or_insert(0.0) += akm; }
            }
            let (bx0, bx1, by0, by1) = preset.target_box;
            let mut em_out = *path.last().unwrap() as u32;
            let mut best_gain = 0.0;
            for (&bo, &ac) in &cur_a {
                let (x, y) = (cont.vg.px[bo as usize], cont.vg.py[bo as usize]);
                if x >= bx0 && x <= bx1 && y >= by0 && y <= by1 {
                    let g = ac - base_a.get(&bo).copied().unwrap_or(0.0);
                    if g > best_gain { best_gain = g; em_out = bo; }
                }
            }

            // Compute exact per-basin budgets, new river stats, starvation uplift, peak cut, sinuosity, and K7 tile re-bake count
            let mut cur_b_area = [0.0f64; 6];
            let mut cur_b_qw = [0.0f64; 6];
            let mut new_km2 = 0.0;
            let mut new_qw = 0.0;
            let mut valley_km2 = 0.0;
            let mut starved_km2 = 0.0;
            let mut max_starve_m = 0.0f64;
            for p in 0..n {
                if cont.outlet[p] { continue; }
                let akm = cont.vg.area_m2[p] * 1e-6;
                let qw_p = cont.vg.area_m2[p] * cont.ro_ms[p];
                let bo = h_cur.basin_outlet[p];
                if same_cluster(cont, bo, em_out) {
                    new_km2 += akm;
                    new_qw += qw_p;
                }
                for b in 0..6 {
                    if same_cluster(cont, bo, cont.top_basins[b].0) {
                        cur_b_area[b] += akm;
                        cur_b_qw[b] += qw_p;
                    }
                }
                let dz = z_cur[p] - cont.z_m0[p];
                if dz < -20.0 { valley_km2 += akm; }
                if dz > 20.0 {
                    starved_km2 += akm;
                    max_starve_m = max_starve_m.max(dz);
                }
            }
            let bed = graded_bed_profile(&cont.vg, &path, &cont.zb);
            let mut max_cut = 0.0f64;
            let mut plen = 0.0f64;
            for (i, &p) in path.iter().enumerate() {
                max_cut = max_cut.max((cont.zb[p] - bed[i]).max(0.0));
                if i > 0 {
                    let a = path[i - 1];
                    plen += libm::hypot(cont.vg.px[p] - cont.vg.px[a], cont.vg.py[p] - cont.vg.py[a]);
                }
            }
            let slen = libm::hypot(
                cont.vg.px[*path.last().unwrap()] - cont.vg.px[path[0]],
                cont.vg.py[*path.last().unwrap()] - cont.vg.py[path[0]],
            ).max(1.0);
            let sinu = plen / slen;
            let rebake_tiles = count_rebake_k7_tiles(cont, &z_cur);

            // Compact 160x160 scenario delta & piracy grid:
            //   piracy: 0=unchanged, 1=captured into Grand River, 2=collateral switch
            //   dz_q: signed int8 in [-127..127] representing dz / 12.0 m (clamped)
            let mut pir_rle = Vec::new();
            let mut dz_rle = Vec::new();
            let mut last_p = 255u8;
            let mut cnt_p = 0u32;
            let mut last_d = 0i32;
            let mut cnt_d = 0u32;
            for gy in 0..GRID_OUT {
                let cy = (gy * CH / GRID_OUT).min(CH - 1);
                for gx in 0..GRID_OUT {
                    let cx = (gx * CW / GRID_OUT).min(CW - 1);
                    let p = cy * CW + cx;
                    let pir = if cont.outlet[p] {
                        0u8
                    } else if same_cluster(cont, h_cur.basin_outlet[p], em_out) && !same_cluster(cont, cont.h_m0.basin_outlet[p], em_out) {
                        1u8
                    } else if !same_cluster(cont, h_cur.basin_outlet[p], cont.h_m0.basin_outlet[p]) {
                        2u8
                    } else {
                        0u8
                    };
                    if pir == last_p { cnt_p += 1; } else {
                        if cnt_p > 0 { pir_rle.push((last_p, cnt_p)); }
                        last_p = pir; cnt_p = 1;
                    }
                    let dz = if cont.outlet[p] { 0 } else {
                        ((z_cur[p] - cont.z_m0[p]) / 12.0).round().clamp(-120.0, 120.0) as i32
                    };
                    // Quantize tiny <12m noise to 0 for super-clean RLE compression!
                    let dz_c = if dz.abs() < 1 { 0 } else { dz };
                    if dz_c == last_d { cnt_d += 1; } else {
                        if cnt_d > 0 { dz_rle.push((last_d, cnt_d)); }
                        last_d = dz_c; cnt_d = 1;
                    }
                }
            }
            if cnt_p > 0 { pir_rle.push((last_p, cnt_p)); }
            if cnt_d > 0 { dz_rle.push((last_d, cnt_d)); }

            // Simplified primer polyline + emergent trunk rivers (Strahler >= 4)
            let p_scale = (GRID_OUT as f64 * 10.0) / CW as f64;
            let primer_pts: Vec<[i32; 2]> = path
                .iter()
                .step_by(2)
                .map(|&p| [(cont.vg.px[p] * p_scale).round() as i32, (cont.vg.py[p] * p_scale).round() as i32])
                .collect();
            let new_rivers = extract_compact_rivers(cont, &h_cur, 4);

            let comma_c = if ci + 1 == CONFIGS.len() { "" } else { "," };
            let _ = writeln!(json, "        \"{}\": {{", cfg.key);
            let _ = writeln!(json, "          \"label\": \"{}\",", cfg.label);
            let _ = writeln!(json, "          \"mode\": \"{}\",", cfg.mode);
            let _ = writeln!(json, "          \"protected\": {:?},", cfg.protected);
            let _ = writeln!(json, "          \"donors\": {:?},", cfg.donors);
            let _ = writeln!(json, "          \"new_km2\": {:.0}, \"new_qw\": {:.0},", new_km2, new_qw);
            let _ = writeln!(json, "          \"valley_km2\": {:.0}, \"starved_km2\": {:.0}, \"max_starve_m\": {:.0},", valley_km2, starved_km2, max_starve_m);
            let _ = writeln!(json, "          \"max_cut_m\": {:.0}, \"sinuosity\": {:.2}, \"rebake_tiles\": {}, \"solve_s\": {:.2},", max_cut, sinu, rebake_tiles, ts.elapsed().as_secs_f64());
            let _ = write!(json, "          \"basin_km2\": [");
            for b in 0..6 { if b > 0 { json.push(','); } let _ = write!(json, "{:.0}", cur_b_area[b]); }
            let _ = writeln!(json, "],");
            let _ = write!(json, "          \"basin_qw\": [");
            for b in 0..6 { if b > 0 { json.push(','); } let _ = write!(json, "{:.0}", cur_b_qw[b]); }
            let _ = writeln!(json, "],");
            let _ = write!(json, "          \"primer\": [");
            for (i, pt) in primer_pts.iter().enumerate() {
                if i > 0 { json.push(','); }
                let _ = write!(json, "[{},{}]", pt[0], pt[1]);
            }
            let _ = writeln!(json, "],");
            let _ = write!(json, "          \"trunks\": [");
            for (i, s) in new_rivers.iter().enumerate() {
                if i > 0 { json.push(','); }
                let _ = write!(json, "[{},{},{},{},{}]", s[0], s[1], s[2], s[3], s[4]);
            }
            let _ = writeln!(json, "],");
            let _ = write!(json, "          \"pir_rle\": [");
            for (i, &(v, c)) in pir_rle.iter().enumerate() {
                if i > 0 { json.push(','); }
                let _ = write!(json, "{v},{c}");
            }
            let _ = writeln!(json, "],");
            let _ = write!(json, "          \"dz_rle\": [");
            for (i, &(v, c)) in dz_rle.iter().enumerate() {
                if i > 0 { json.push(','); }
                let _ = write!(json, "{v},{c}");
            }
            let _ = writeln!(json, "]");
            let _ = writeln!(json, "        }}{comma_c}");

            println!(
                "  [{:<15} | {:<10}] new={:7.0}km2 ({:5.0}m3/s) | B1={:+5.1}% B3={:+5.1}% B5={:+5.1}% | cut={:4.0}m sinu={:.2} | rebake={:4} K7 tiles ({:.2}s)",
                preset.id, cfg.key, new_km2, new_qw,
                100.0 * (cur_b_area[0] - base_b_area[0]) / base_b_area[0].max(1.0),
                100.0 * (cur_b_area[2] - base_b_area[2]) / base_b_area[2].max(1.0),
                100.0 * (cur_b_area[4] - base_b_area[4]) / base_b_area[4].max(1.0),
                max_cut, sinu, rebake_tiles, ts.elapsed().as_secs_f64()
            );
        }
        let comma_p = if pi + 1 == PRESETS.len() { "" } else { "," };
        let _ = writeln!(json, "      }}");
        let _ = writeln!(json, "    }}{comma_p}");
    }
    let _ = writeln!(json, "  ]");
    let _ = writeln!(json, "}}");

    let out_path = data_dir().join("scratch/basin_budget_data.json");
    fs::write(&out_path, &json).expect("write basin_budget_data.json");
    println!(
        "[Part B] Exported real Basin Budget dataset ({} KB, 24 real K5 solves) in {:.1}s -> {}",
        json.len() / 1024,
        t0.elapsed().as_secs_f64(),
        out_path.display()
    );
}
