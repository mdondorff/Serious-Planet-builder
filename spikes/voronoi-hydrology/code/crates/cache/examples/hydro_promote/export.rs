//! Exports raw little-endian float32 rasters (`*.height.f32`, `*.k5.f32`), downstream-ordered
//! river CSVs (`*.rivers.csv`), and `meta.json` for the three regions already run in this study:
//!   - `r1h_alpine`      (Face 1, Seed 14, reg 8352..=8543 x 768..=959, margin 128)
//!   - `f2_m3b_t59_45`   (Face 2, Seed 14, reg 5664..=5855 x 4320..=4511, margin 128)
//!   - `face2_continent` (Face 2, Seed 14, 512x512 continental s=[-0.62,0.38] t=[-0.92,0.08])
//!
//! No new experiments or parameter changes: strictly re-runs the exact deterministic solvers from
//! the completed runs to serialize their final surfaces and river networks.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::time::Instant;

use planet_cache::global_store::class_inputs;
use planet_cache::region_bake::{region_front_with, K5Rock, LOCAL_PER_REGIONAL};
use planet_cache::regions_file::{
    base_lattice, region_inputs_id, RegionEntry, RegionLayout, SEED_WORLD_RADIUS_M,
};
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::bake::k7::{k7_tile, K7Params};
use planet_generators::bake::river_graph::{node_id, reach_id, Level, NodeKind};
use planet_generators::bake::tile::{dequantise, quantise, TileGrid};
use planet_generators::erosion_layer::kernel_read;
use planet_generators::global::read_elevation_c1;
use planet_generators::runoff::{discharge_weight, k5_erodibility, pet_mm, runoff_mm, K5_K_EXPONENT};
use planet_world_def::WorldDefinition;

use crate::cascade::{
    data_dir, load_or_build_continent, read_f64_vec, ContinentData, CH, CW, GRAND_RIVER_WP, S0, S1,
    SEED, T0, T1,
};
use crate::graph_bridge::{
    apply_subcell_river_bed, extract_voronoi_hydro, VoronoiHydro, SECONDS_PER_YEAR,
};
use crate::primer::{
    graded_bed_profile, path_distance_field, prepare_soft_primer_inputs, route_primer_path,
    BasinRole,
};
use crate::voronoi::{
    run_k7_mfd_sharp, smoothstep, solve_voronoi_k5, VoroSolveCfg, VoronoiGrid, EPS_M,
};

const REGIONAL: usize = 12_288;
const LOCAL_FACE: usize = REGIONAL * LOCAL_PER_REGIONAL; // 98,304
const MARGIN: usize = 128;
const CORE_REG: usize = 192;
const RW: usize = CORE_REG + 2 * MARGIN; // 448
const RH: usize = CORE_REG + 2 * MARGIN; // 448
const LW: usize = CORE_REG * LOCAL_PER_REGIONAL; // 1536
const LH: usize = CORE_REG * LOCAL_PER_REGIONAL; // 1536

fn write_f32_le(path: &Path, vals: &[f64]) {
    let mut buf = Vec::with_capacity(vals.len() * 4);
    for &v in vals {
        buf.extend_from_slice(&(v as f32).to_le_bytes());
    }
    fs::write(path, buf).expect("write f32 raster");
}

fn bspline_l(b: &[f64], bl: &[f64], w: usize, h: usize) -> Vec<f64> {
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

/// Serializes Voronoi river reaches in downstream order:
/// `river_id,order,x,y,bed_m,area_km2,flow_m3s,downstream_id`
/// where `(x, y)` are in 102 m face cells (`0..98,304`).
fn write_rivers_csv(
    path: &Path,
    level: Level,
    cells_per_edge: u64,
    vg: &VoronoiGrid,
    hydro: &VoronoiHydro,
    outlet: &[bool],
    min_strahler: u8,
    to_face102: &dyn Fn(f64, f64) -> (f64, f64),
) {
    let n = vg.w * vg.h;
    let mut active = vec![false; n];
    for p in 0..n {
        if !outlet[p] && hydro.strahler[p] >= min_strahler && hydro.steepest[p] != u32::MAX {
            active[p] = true;
        }
    }
    for p in 0..n {
        if active[p] {
            let mut cur = p;
            while !outlet[cur] {
                let nxt = hydro.steepest[cur];
                if nxt == u32::MAX {
                    break;
                }
                let q = nxt as usize;
                if !outlet[q] {
                    active[q] = true;
                }
                cur = q;
            }
        }
    }
    let mut in_deg = vec![0usize; n];
    for p in 0..n {
        if active[p] {
            in_deg[hydro.steepest[p] as usize] += 1;
        }
    }

    // Monotone downstream bed elevation (metres)
    let mut bed_m: Vec<f64> = hydro.z.clone();
    let mut topo_in = in_deg.clone();
    let mut queue: Vec<usize> = (0..n).filter(|&p| active[p] && topo_in[p] == 0).collect();
    let mut qh = 0usize;
    while qh < queue.len() {
        let p = queue[qh];
        qh += 1;
        let r = hydro.steepest[p] as usize;
        if bed_m[r] > bed_m[p] {
            bed_m[r] = bed_m[p];
        }
        if active[r] {
            topo_in[r] -= 1;
            if topo_in[r] == 0 {
                queue.push(r);
            }
        }
    }

    let mut node_of: BTreeMap<usize, u64> = BTreeMap::new();
    for p in 0..n {
        let kind = if outlet[p] && in_deg[p] > 0 {
            Some(NodeKind::OutletSea)
        } else if active[p] && in_deg[p] == 0 {
            Some(NodeKind::Source)
        } else if active[p] && in_deg[p] >= 2 {
            Some(NodeKind::Confluence)
        } else {
            None
        };
        if let Some(k) = kind {
            node_of.insert(p, node_id(0, k, level, vg.global_cell_id(p, cells_per_edge)));
        }
    }

    // First pass: trace reaches & map start_site -> reach_id for downstream_id links
    struct ReachRec {
        id: u64,
        end_site: usize,
        sites: Vec<usize>,
    }
    let mut recs = Vec::new();
    let mut reach_starting_at: BTreeMap<usize, u64> = BTreeMap::new();
    for (&start_p, &up_id) in &node_of {
        if outlet[start_p] {
            continue;
        }
        let mut chain = vec![start_p];
        let mut cur = start_p;
        loop {
            let nxt = hydro.steepest[cur] as usize;
            chain.push(nxt);
            if node_of.contains_key(&nxt) {
                break;
            }
            cur = nxt;
        }
        let end_p = *chain.last().unwrap();
        let down_id = node_of[&end_p];
        let rid = reach_id(0, level, up_id, down_id);
        reach_starting_at.insert(start_p, rid);
        recs.push(ReachRec { id: rid, end_site: end_p, sites: chain });
    }
    recs.sort_by_key(|r| r.id);

    let mut csv = String::with_capacity(recs.len() * 256);
    csv.push_str("river_id,order,x,y,bed_m,area_km2,flow_m3s,downstream_id\n");
    for rec in &recs {
        let ds_id = reach_starting_at.get(&rec.end_site).copied().unwrap_or(0);
        for &s in &rec.sites {
            let (fx, fy) = to_face102(vg.px[s], vg.py[s]);
            let ord = hydro.strahler[s].max(1);
            let _ = writeln!(
                csv,
                "{},{},{:.2},{:.2},{:.2},{:.4},{:.3},{}",
                rec.id,
                ord,
                fx,
                fy,
                bed_m[s],
                hydro.a_geo[s] * 1e-6,
                hydro.q_w[s],
                ds_id
            );
        }
    }
    fs::write(path, csv).expect("write rivers.csv");
}

fn read_f32_vec_as_f64(path: &Path) -> Vec<f64> {
    fs::read(path)
        .expect("read f32")
        .chunks_exact(4)
        .map(|c| f64::from(f32::from_le_bytes(c.try_into().unwrap())))
        .collect()
}

fn export_r1h_alpine(out_root: &Path, threads: usize) {
    let t0 = Instant::now();
    let dir = out_root.join("r1h_alpine");
    fs::create_dir_all(&dir).unwrap();
    let cache = data_dir().join("scratch/hydro_cache/r1h_alpine");
    let (i0, i1, j0, j1) = (8352usize, 8543usize, 768usize, 959usize);
    let (ri0, rj0) = (i0 - MARGIN, j0 - MARGIN);
    let (lx0, ly0) = (i0 * LOCAL_PER_REGIONAL, j0 * LOCAL_PER_REGIONAL);
    let dx_reg = SEED_WORLD_RADIUS_M * core::f64::consts::FRAC_PI_2 / REGIONAL as f64;
    let dx_loc = dx_reg / LOCAL_PER_REGIONAL as f64;

    let zb_reg = read_f64_vec(&cache.join("zb_reg.f64"));
    let k_reg = read_f64_vec(&cache.join("k_reg.f64"));
    let u_reg = read_f32_vec_as_f64(&cache.join("uplift_reg.f32"));
    let rw_reg = read_f32_vec_as_f64(&cache.join("runoff_w_reg.f32"));
    let b_loc = read_f64_vec(&cache.join("b_loc.f64"));

    // 1. Export production baseline (margin 128, rivers off) on r1h_alpine
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, SEED);
    let layout = RegionLayout::PRODUCTION;
    let entry = RegionEntry { name: "r1h_alpine".into(), face: 1, tiles_per_edge: layout.tiles_per_edge(), i0: 0, j0: 0, i1: 0, j1: 0 };
    let mut spec = entry.region_spec(&layout, SEED, SEED_WORLD_RADIUS_M, threads, region_inputs_id(&def, SEED), false);
    spec.region = (i0, i1, j0, j1);
    spec.margin = MARGIN;

    let inputs = class_inputs(&def, SEED, threads);
    let lattice = base_lattice(&def, &spec, threads);
    inputs.lithology();
    let orography = inputs.orography();
    let base = |d: Vec3| f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("base"));
    let climate = |d: Vec3| {
        let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
        let ro = runoff_mm(pm, tc);
        (ro / 1000.0 / SECONDS_PER_YEAR, (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR, discharge_weight(ro))
    };
    let rk = |d: Vec3, z: f64| inputs.carve_factor(d) * inputs.climate_k(d, z).k;
    let ru = |d: Vec3| inputs.uplift_at(d) as f32;
    let rock = K5Rock { k: &rk, uplift: &ru };
    let front = region_front_with(&spec, &base, &climate, Some(&rock)).expect("region_front");
    let k5_base: Vec<f64> = front.solve.zs.iter().map(|&v| f64::from(v)).collect();
    write_f32_le(&dir.join("baseline_b0.k5.f32"), &k5_base);

    let tg = TileGrid { cells: spec.local(), tile: spec.tile, halo: spec.halo, radius_m: spec.radius_m };
    let k7p = K7Params::standard(spec.seed, spec.sea_level_m);
    let reg_f = |d: Vec3| front.regional_field.at(d);
    let mut b0_k7 = b_loc.clone();
    let tiles = spec.tiles();
    let (ti0, tj0) = (tiles.iter().map(|t| t.ti).min().unwrap(), tiles.iter().map(|t| t.tj).min().unwrap());
    for id in tiles {
        let res = k7_tile(&tg, id, &base, &reg_f, &[], &k7p, threads);
        let q = dequantise(&quantise(&res.change));
        let (ox, oy) = ((id.ti - ti0) as usize * spec.tile, (id.tj - tj0) as usize * spec.tile);
        for cj in 0..spec.tile {
            for ci in 0..spec.tile {
                let dst = (oy + cj) * LW + (ox + ci);
                b0_k7[dst] = b_loc[dst] + f64::from(q[cj * spec.tile + ci]);
            }
        }
    }
    let b0_e3p = bspline_l(&b_loc, &b0_k7, LW, LH);
    write_f32_le(&dir.join("baseline_b0_k7.height.f32"), &b0_k7);
    write_f32_le(&dir.join("baseline_b0_e3p.height.f32"), &b0_e3p);

    // 2. Export C2c_VORO_2L_K7 solution (exact Cycle 2 parameters)
    let vg0 = VoronoiGrid::build(1, ri0 as i64, rj0 as i64, RW, RH, dx_reg, SEED ^ 0x564f_524f, 1, threads);
    let n0 = RW * RH;
    let sample_bilin = |f: &[f64], w: usize, h: usize, x: f64, y: f64| -> f64 {
        let xc = x.clamp(0.0, (w - 1) as f64);
        let yc = y.clamp(0.0, (h - 1) as f64);
        let (i, j) = ((xc.floor() as usize).min(w - 2), (yc.floor() as usize).min(h - 2));
        let (fx, fy) = (xc - i as f64, yc - j as f64);
        let a = f[j * w + i] * (1.0 - fx) + f[j * w + i + 1] * fx;
        let b = f[(j + 1) * w + i] * (1.0 - fx) + f[(j + 1) * w + i + 1] * fx;
        a * (1.0 - fy) + b * fy
    };
    let (mut z0, mut k0, mut u0, mut rw0, mut out0) = (vec![0.0; n0], vec![0.0; n0], vec![0.0; n0], vec![0.0; n0], vec![false; n0]);
    for j in 0..RH {
        for i in 0..RW {
            let p = j * RW + i;
            let (sx, sy) = (vg0.px[p] - 0.5, vg0.py[p] - 0.5);
            z0[p] = sample_bilin(&zb_reg, RW, RH, sx, sy);
            k0[p] = sample_bilin(&k_reg, RW, RH, sx, sy);
            u0[p] = sample_bilin(&u_reg, RW, RH, sx, sy);
            rw0[p] = sample_bilin(&rw_reg, RW, RH, sx, sy);
            if z0[p] <= 0.0 || i == 0 || j == 0 || i + 1 == RW || j + 1 == RH { out0[p] = true; }
        }
    }
    let cfg0 = VoroSolveCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
        a_hill_cells: 10.0, ridge_preserve: true, breach_max_m: 500.0, max_area: 0.0,
        incise_only: false, k_boost: None, primer_rounds: 0, forced_next: None, inflow_area: None,
    };
    let (z0_fin, a0_fin) = solve_voronoi_k5(&vg0, &z0, Some(&k0), Some(&u0), Some(&rw0), &out0, &cfg0);
    let d0: Vec<f64> = z0_fin.iter().zip(z0.iter()).map(|(a, b)| a - b).collect();
    let k5_voro = vg0.eval_mls_to_grid(&z0_fin, RW, RH, 0.0, 0.0, 1.0, 1.85, threads);
    write_f32_le(&dir.join("solution_c2c_voro2l.k5.f32"), &k5_voro);

    let (w1, h1) = (CORE_REG * 4, CORE_REG * 4);
    let dx1 = dx_reg / 4.0;
    let vg1 = VoronoiGrid::build(1, (i0 * 4) as i64, (j0 * 4) as i64, w1, h1, dx1, SEED ^ 0x564f_524f ^ 0x204, 1, threads);
    let d0_on_1 = vg0.eval_mls_to_voro(&d0, &vg1, MARGIN as f64, MARGIN as f64, 0.25, 1.80, threads);
    let a0_on_1 = vg0.eval_mls_to_voro(&a0_fin, &vg1, MARGIN as f64, MARGIN as f64, 0.25, 1.75, threads);
    let n1 = w1 * h1;
    let (mut z1_b, mut z1, mut k1, mut rw1, mut ro1, mut inf1, mut out1) =
        (vec![0.0; n1], vec![0.0; n1], vec![0.0; n1], vec![0.0; n1], vec![0.0; n1], vec![0.0; n1], vec![false; n1]);
    let dir_f1 = |gi: f64, gj: f64| {
        let nf = REGIONAL as f64;
        face_to_direction(&TangentWarp, Face(1), 2.0 * gi / nf - 1.0, 2.0 * gj / nf - 1.0)
    };
    for j in 0..h1 {
        for i in 0..w1 {
            let p = j * w1 + i;
            let (gi, gj) = (i0 as f64 + vg1.px[p] * 0.25, j0 as f64 + vg1.py[p] * 0.25);
            let b = sample_bilin(&b_loc, LW, LH, vg1.px[p] * 2.0 - 0.5, vg1.py[p] * 2.0 - 0.5);
            z1_b[p] = b;
            z1[p] = if b <= 0.0 { b } else { (b + d0_on_1[p]).max(EPS_M) };
            let (rx, ry) = (MARGIN as f64 + vg1.px[p] * 0.25 - 0.5, MARGIN as f64 + vg1.py[p] * 0.25 - 0.5);
            k1[p] = sample_bilin(&k_reg, RW, RH, rx, ry);
            rw1[p] = sample_bilin(&rw_reg, RW, RH, rx, ry);
            let d = dir_f1(gi, gj);
            ro1[p] = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d)) * 1e-3 / SECONDS_PER_YEAR;
            if b <= 0.0 || i == 0 || j == 0 || i + 1 == w1 || j + 1 == h1 { out1[p] = true; }
            if (i < 8 || i + 8 >= w1 || j < 8 || j + 8 >= h1) && !out1[p] {
                inf1[p] = a0_on_1[p].max(0.0) * 0.25;
            }
        }
    }
    let cfg1 = VoroSolveCfg {
        rounds: 2, steps_per_round: 3, k_dt: 0.032, mfd_p: 1.30, diff_kappa: 0.032,
        a_hill_cells: 16.0, ridge_preserve: true, breach_max_m: 140.0,
        max_area: 120.0 * dx1 * dx1, incise_only: true,
        k_boost: None, primer_rounds: 0, forced_next: None, inflow_area: Some(&inf1),
    };
    let (z1_fin, _) = solve_voronoi_k5(&vg1, &z1, Some(&k1), None, Some(&rw1), &out1, &cfg1);
    let d1: Vec<f64> = z1_fin.iter().zip(z1_b.iter()).map(|(a, b)| a - b).collect();
    let d1_loc = vg1.eval_mls_to_grid(&d1, LW, LH, 0.0, 0.0, 0.5, 1.75, threads);
    let s0_loc: Vec<f64> = b_loc.iter().zip(d1_loc.iter()).map(|(&b, &d)| if b <= 0.0 { b } else { (b + d).max(EPS_M) }).collect();
    let c2c_raw = run_k7_mfd_sharp(&s0_loc, LW, LH, dx_loc, 0.028, 3, 72.0, SEED, threads);
    let l_f32: Vec<f32> = c2c_raw.iter().zip(b_loc.iter()).map(|(z, b)| (z - b) as f32).collect();
    let l_q = dequantise(&quantise(&l_f32));
    let c2c_q: Vec<f64> = b_loc.iter().zip(l_q.iter()).map(|(&b, &q)| b + f64::from(q)).collect();
    write_f32_le(&dir.join("solution_c2c_voro2l.height.f32"), &c2c_q);

    let h1_voro = extract_voronoi_hydro(&vg1, &z1_fin, &rw1, &ro1, &out1, Some(&inf1), None, 24.0 * dx1 * dx1);
    write_rivers_csv(
        &dir.join("solution_c2c_voro2l.rivers.csv"),
        Level::L,
        (REGIONAL * 4) as u64,
        &vg1,
        &h1_voro,
        &out1,
        2,
        &|px, py| (lx0 as f64 + px * 2.0, ly0 as f64 + py * 2.0),
    );

    let meta = format!(
        "{{\n  \"region\": \"r1h_alpine\",\n  \"face\": 1,\n  \"seed\": {SEED},\n  \"width\": {LW},\n  \"height\": {LH},\n  \"origin_face_102m\": [{lx0}, {ly0}],\n  \"cell_size_m\": {dx_loc:.4},\n  \"k5_width\": {RW},\n  \"k5_height\": {RH},\n  \"k5_origin_face_814m\": [{ri0}, {rj0}],\n  \"k5_cell_size_m\": {dx_reg:.4},\n  \"stage\": \"K7_quantised_and_e3p\",\n  \"baseline_is_production_default\": false,\n  \"baseline_deviation\": \"margin=128 (production default is 200); commit=47350b78, rivers=false matches production default\"\n}}\n"
    );
    fs::write(dir.join("meta.json"), meta).unwrap();
    println!("[export] r1h_alpine exported in {:.1}s", t0.elapsed().as_secs_f64());
}

fn export_f2_m3b_and_continent(cont: &ContinentData, out_root: &Path, threads: usize) {
    let t0 = Instant::now();
    // 1. Continental 5 modes (M0, M1, M2, M3a, M3b)
    let cdir = out_root.join("face2_continent");
    fs::create_dir_all(&cdir).unwrap();
    let n = CW * CH;
    let b1_out = cont.top_basins[0].0;
    let b3_out = cont.top_basins[2].0;
    let same_cl = |a: u32, b: u32| a != u32::MAX && b != u32::MAX
        && libm::hypot(cont.vg.px[a as usize] - cont.vg.px[b as usize], cont.vg.py[a as usize] - cont.vg.py[b as usize]) <= 4.5;

    let mut roles_b3 = vec![BasinRole::Free; n];
    for p in 0..n {
        if cont.outlet[p] { continue; }
        let bo = cont.h_m0.basin_outlet[p];
        if same_cl(bo, b3_out) { roles_b3[p] = BasinRole::Protected; }
        else if same_cl(bo, b1_out) { roles_b3[p] = BasinRole::Donor; }
    }
    let path_naive = route_primer_path(&cont.vg, &cont.outlet, &GRAND_RIVER_WP, None, None, None, None, 0.0);
    let path_m3a = route_primer_path(&cont.vg, &cont.outlet, &GRAND_RIVER_WP, Some(&cont.z_m0), Some(&cont.h_m0.area_mfd), Some(&cont.k), None, 2.2);
    let path_m3b = route_primer_path(&cont.vg, &cont.outlet, &GRAND_RIVER_WP, Some(&cont.z_m0), Some(&cont.h_m0.area_mfd), Some(&cont.k), Some(&roles_b3), 2.2);

    // M1 post-K5
    let mut z_m1 = cont.z_m0.clone();
    let bed_m1 = graded_bed_profile(&cont.vg, &path_naive, &cont.z_m0);
    let (d1, n1) = path_distance_field(&cont.vg, &path_naive, 5.0);
    for p in 0..n {
        if cont.outlet[p] || d1[p] > 3.2 { continue; }
        let wall = bed_m1[n1[p]] + 240.0 * libm::pow(d1[p], 1.35);
        let w = 1.0 - smoothstep(0.6, 3.2, d1[p]);
        z_m1[p] = z_m1[p].min(z_m1[p] * (1.0 - w) + wall.min(z_m1[p]) * w).max(EPS_M);
    }
    // M2 naive
    let mut zb2 = cont.zb.clone();
    let bed2 = graded_bed_profile(&cont.vg, &path_naive, &cont.zb);
    let (d2, n2) = path_distance_field(&cont.vg, &path_naive, 10.0);
    let (mut kb2, mut fnx2) = (vec![1.0; n], vec![u32::MAX; n]);
    for i in 0..path_naive.len().saturating_sub(1) { fnx2[path_naive[i]] = path_naive[i + 1] as u32; }
    for p in 0..n {
        if cont.outlet[p] || d2[p] > 8.0 { continue; }
        let env = bed2[n2[p]] + 180.0 * d2[p];
        let w = 1.0 - smoothstep(0.0, 6.5, d2[p]);
        zb2[p] = (zb2[p] * (1.0 - w) + env.min(zb2[p]) * w).max(EPS_M);
        kb2[p] = 1.0 + 2.4 * (1.0 - smoothstep(0.0, 5.0, d2[p]));
    }
    let cfg2 = VoroSolveCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
        a_hill_cells: 10.0, ridge_preserve: false, breach_max_m: 500.0, max_area: 0.0,
        incise_only: false, k_boost: Some(&kb2), primer_rounds: 3, forced_next: Some(&fnx2), inflow_area: None,
    };
    let (z_m2, _) = solve_voronoi_k5(&cont.vg, &zb2, Some(&cont.k), Some(&cont.u), Some(&cont.rw), &cont.outlet, &cfg2);

    // M3a free soft
    let roles_free = vec![BasinRole::Free; n];
    let (zb3a, kb3a, _) = prepare_soft_primer_inputs(&cont.vg, &cont.zb, &cont.outlet, &path_m3a, &roles_free, false);
    let cfg3a = VoroSolveCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
        a_hill_cells: 10.0, ridge_preserve: false, breach_max_m: 500.0, max_area: 0.0,
        incise_only: false, k_boost: Some(&kb3a), primer_rounds: 2, forced_next: None, inflow_area: None,
    };
    let (z_m3a, _) = solve_voronoi_k5(&cont.vg, &zb3a, Some(&cont.k), Some(&cont.u), Some(&cont.rw), &cont.outlet, &cfg3a);

    // M3b B3-locked
    let (zb3b, kb3b, lock_b) = prepare_soft_primer_inputs(&cont.vg, &cont.zb, &cont.outlet, &path_m3b, &roles_b3, true);
    let cfg3b = VoroSolveCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
        a_hill_cells: 10.0, ridge_preserve: false, breach_max_m: 500.0, max_area: 0.0,
        incise_only: false, k_boost: Some(&kb3b), primer_rounds: 2, forced_next: None, inflow_area: None,
    };
    let (mut z_m3b, _) = solve_voronoi_k5(&cont.vg, &zb3b, Some(&cont.k), Some(&cont.u), Some(&cont.rw), &cont.outlet, &cfg3b);
    for p in 0..n {
        if !cont.outlet[p] && lock_b[p] > 0.0 { z_m3b[p] = z_m3b[p] * (1.0 - lock_b[p]) + cont.z_m0[p] * lock_b[p]; }
    }
    let h_m3a = extract_voronoi_hydro(&cont.vg, &z_m3a, &cont.rw, &cont.ro_ms, &cont.outlet, None, None, 10.0 * cont.vg.dx * cont.vg.dx);
    let h_m3b = extract_voronoi_hydro(&cont.vg, &z_m3b, &cont.rw, &cont.ro_ms, &cont.outlet, None, None, 10.0 * cont.vg.dx * cont.vg.dx);

    write_f32_le(&cdir.join("m0_baseline.k5.f32"), &cont.z_m0);
    write_f32_le(&cdir.join("m1_post_k5.k5.f32"), &z_m1);
    write_f32_le(&cdir.join("m2_naive.k5.f32"), &z_m2);
    write_f32_le(&cdir.join("m3a_soft.k5.f32"), &z_m3a);
    write_f32_le(&cdir.join("m3b_scoped.k5.f32"), &z_m3b);
    let cont_to_102 = |px: f64, py: f64| -> (f64, f64) {
        let s = S0 + (px / CW as f64) * (S1 - S0);
        let t = T1 - (py / CH as f64) * (T1 - T0);
        ((s + 1.0) * 0.5 * LOCAL_FACE as f64, (t + 1.0) * 0.5 * LOCAL_FACE as f64)
    };
    write_rivers_csv(&cdir.join("m0_baseline.rivers.csv"), Level::H1, CW as u64, &cont.vg, &cont.h_m0, &cont.outlet, 3, &cont_to_102);
    write_rivers_csv(&cdir.join("m3a_soft.rivers.csv"), Level::H1, CW as u64, &cont.vg, &h_m3a, &cont.outlet, 3, &cont_to_102);
    write_rivers_csv(&cdir.join("m3b_scoped.rivers.csv"), Level::H1, CW as u64, &cont.vg, &h_m3b, &cont.outlet, 3, &cont_to_102);
    let cmeta = format!(
        "{{\n  \"region\": \"face2_continent\",\n  \"face\": 2,\n  \"seed\": {SEED},\n  \"width\": {CW},\n  \"height\": {CH},\n  \"origin_face_102m\": [18678, 3932],\n  \"cell_size_m\": {:.2},\n  \"stage\": \"continental_voronoi_k5_preview\",\n  \"baseline_is_production_default\": false,\n  \"baseline_deviation\": \"512x512 continental Voronoi solve at dx=9773m (not a 102m production tile bake); rows ordered north-to-south\"\n}}\n",
        cont.vg.dx
    );
    fs::write(cdir.join("meta.json"), cmeta).unwrap();
    println!("[export] face2_continent exported in {:.1}s", t0.elapsed().as_secs_f64());

    // 2. f2_m3b_t59_45 (Face 2, tiles 59..=60 x 45..=46, reg 5664..=5855 x 4320..=4511)
    let t1 = Instant::now();
    let fdir = out_root.join("f2_m3b_t59_45");
    fs::create_dir_all(&fdir).unwrap();
    let (i0, i1, j0, j1) = (5664usize, 5855usize, 4320usize, 4511usize);
    let (ri0, rj0) = (i0 - MARGIN, j0 - MARGIN);
    let (lx0, ly0) = (i0 * LOCAL_PER_REGIONAL, j0 * LOCAL_PER_REGIONAL);
    let dx_reg = SEED_WORLD_RADIUS_M * core::f64::consts::FRAC_PI_2 / REGIONAL as f64;
    let dx_loc = dx_reg / LOCAL_PER_REGIONAL as f64;

    let delta_cont_m3b: Vec<f64> = z_m3b.iter().zip(cont.zb.iter()).map(|(z, b)| z - b).collect();
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, SEED);
    let layout = RegionLayout::PRODUCTION;
    let entry = RegionEntry { name: "f2_m3b_t59_45".into(), face: 2, tiles_per_edge: layout.tiles_per_edge(), i0: 0, j0: 0, i1: 0, j1: 0 };
    let mut spec = entry.region_spec(&layout, SEED, SEED_WORLD_RADIUS_M, threads, region_inputs_id(&def, SEED), false);
    spec.region = (i0, i1, j0, j1);
    spec.margin = MARGIN;

    let inputs = class_inputs(&def, SEED, threads);
    let lattice = base_lattice(&def, &spec, threads);
    inputs.lithology();
    let orography = inputs.orography();
    let reg_cache = data_dir().join("scratch/hydro_cache/f2_m3b_t59_45");
    let b_loc = read_f64_vec(&reg_cache.join("b_loc.f64"));

    let dir_reg = |gi: f64, gj: f64| face_to_direction(&TangentWarp, Face(2), 2.0 * gi / REGIONAL as f64 - 1.0, 2.0 * gj / REGIONAL as f64 - 1.0);
    let dir_loc = |lx: usize, ly: usize| face_to_direction(&TangentWarp, Face(2), 2.0 * (lx as f64 + 0.5) / LOCAL_FACE as f64 - 1.0, 2.0 * (ly as f64 + 0.5) / LOCAL_FACE as f64 - 1.0);
    let reg_to_cont = |gi: f64, gj: f64| -> (f64, f64) {
        let s = 2.0 * gi / REGIONAL as f64 - 1.0;
        let t = 2.0 * gj / REGIONAL as f64 - 1.0;
        ((s - S0) / (S1 - S0) * CW as f64, (T1 - t) / (T1 - T0) * CH as f64)
    };
    let m3b_delta_at_dir = |d: Vec3| -> f64 {
        let f = Face(2);
        let w = d.dot(f.normal());
        let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
        let s = plane(d.dot(f.u_axis()) / w);
        let t = plane(d.dot(f.v_axis()) / w);
        cont.vg.eval_mls(&delta_cont_m3b, (s - S0) / (S1 - S0) * CW as f64, (T1 - t) / (T1 - T0) * CH as f64, 1.95)
    };
    let base_m3b = |d: Vec3| -> f64 {
        let b = f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("base"));
        if b <= 0.0 { b } else { (b + m3b_delta_at_dir(d)).max(if b > 20.0 { 8.0 } else { EPS_M }) }
    };
    let climate_prod = |d: Vec3| {
        let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
        let ro = runoff_mm(pm, tc);
        (ro / 1000.0 / SECONDS_PER_YEAR, (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR, discharge_weight(ro))
    };
    let rk = |d: Vec3, z: f64| inputs.carve_factor(d) * inputs.climate_k(d, z).k;
    let ru = |d: Vec3| inputs.uplift_at(d) as f32;
    let rock = K5Rock { k: &rk, uplift: &ru };
    let front_prod = region_front_with(&spec, &base_m3b, &climate_prod, Some(&rock)).expect("region_front");
    let prod_k5: Vec<f64> = front_prod.solve.zs.iter().map(|&v| f64::from(v)).collect();
    write_f32_le(&fdir.join("baseline_prod_m3b.k5.f32"), &prod_k5);

    let tg = TileGrid { cells: spec.local(), tile: spec.tile, halo: spec.halo, radius_m: spec.radius_m };
    let k7p = K7Params::standard(spec.seed, spec.sea_level_m);
    let reg_f = |d: Vec3| front_prod.regional_field.at(d);
    let mut prod_k7 = b_loc.clone();
    let tiles = spec.tiles();
    let (min_ti, min_tj) = (tiles.iter().map(|t| t.ti).min().unwrap(), tiles.iter().map(|t| t.tj).min().unwrap());
    for id in tiles {
        let res = k7_tile(&tg, id, &base_m3b, &reg_f, &[], &k7p, threads);
        let q = dequantise(&quantise(&res.change));
        let (ox, oy) = ((id.ti - min_ti) as usize * spec.tile, (id.tj - min_tj) as usize * spec.tile);
        for cj in 0..spec.tile {
            for ci in 0..spec.tile {
                let dst = (oy + cj) * LW + (ox + ci);
                prod_k7[dst] = base_m3b(dir_loc(lx0 + ox + ci, ly0 + oy + cj)) + f64::from(q[cj * spec.tile + ci]);
            }
        }
    }
    let prod_e3p = bspline_l(&b_loc, &prod_k7, LW, LH);
    write_f32_le(&fdir.join("baseline_prod_m3b_e3p.height.f32"), &prod_e3p);

    // Voronoi 814m -> 204m -> 102m
    let vg_814 = VoronoiGrid::build(2, ri0 as i64, rj0 as i64, RW, RH, dx_reg, SEED ^ 0x8140_0001, 1, threads);
    let n814 = RW * RH;
    let (mut zb_814, mut z0_814, mut k_814, mut u_814, mut rw_814, mut ro_814, mut inf_a, mut inf_q, mut out_814) =
        (vec![0.0; n814], vec![0.0; n814], vec![0.0; n814], vec![0.0; n814], vec![0.0; n814], vec![0.0; n814], vec![0.0; n814], vec![0.0; n814], vec![false; n814]);
    for j in 0..RH {
        for i in 0..RW {
            let p = j * RW + i;
            let (gi, gj) = (ri0 as f64 + vg_814.px[p], rj0 as f64 + vg_814.py[p]);
            let d = dir_reg(gi, gj);
            let b = f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("b814"));
            let (cx, cy) = reg_to_cont(gi, gj);
            let dm = cont.vg.eval_mls(&delta_cont_m3b, cx, cy, 1.95);
            zb_814[p] = b;
            z0_814[p] = if b <= 0.0 { b } else { (b + dm).max(if b > 20.0 { 8.0 } else { EPS_M }) };
            k_814[p] = k5_erodibility(inputs.carve_factor(d) * inputs.climate_k(d, z0_814[p]).k, K5_K_EXPONENT);
            u_814[p] = inputs.uplift_at(d);
            let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
            rw_814[p] = discharge_weight(ro);
            ro_814[p] = ro * 1e-3 / SECONDS_PER_YEAR;
            if b <= 0.0 || i == 0 || j == 0 || i + 1 == RW || j + 1 == RH { out_814[p] = true; }
            if (i < 12 || i + 12 >= RW || j < 12 || j + 12 >= RH) && !out_814[p] {
                inf_a[p] = cont.vg.eval_mls(&h_m3b.a_geo, cx, cy, 1.8).max(0.0) / 12.0;
                inf_q[p] = cont.vg.eval_mls(&h_m3b.q_w, cx, cy, 1.8).max(0.0) / 12.0;
            }
        }
    }
    let cfg_814 = VoroSolveCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.045,
        a_hill_cells: 10.0, ridge_preserve: true, breach_max_m: 500.0, max_area: 0.0,
        incise_only: false, k_boost: None, primer_rounds: 0, forced_next: None, inflow_area: Some(&inf_a),
    };
    let (z_814, a_814) = solve_voronoi_k5(&vg_814, &z0_814, Some(&k_814), Some(&u_814), Some(&rw_814), &out_814, &cfg_814);
    let d814: Vec<f64> = z_814.iter().zip(zb_814.iter()).map(|(z, b)| z - b).collect();
    let h_814 = extract_voronoi_hydro(&vg_814, &z_814, &rw_814, &ro_814, &out_814, Some(&inf_a), Some(&inf_q), 16.0 * dx_reg * dx_reg);
    let z_814_grid = vg_814.eval_mls_to_grid(&z_814, RW, RH, 0.0, 0.0, 1.0, 1.85, threads);
    write_f32_le(&fdir.join("solution_voro_2l.k5.f32"), &z_814_grid);

    let (w204, h204) = (CORE_REG * 4, CORE_REG * 4);
    let dx_204 = dx_reg / 4.0;
    let vg_204 = VoronoiGrid::build(2, (i0 * 4) as i64, (j0 * 4) as i64, w204, h204, dx_204, SEED ^ 0x2040_0002, 1, threads);
    let d814_204 = vg_814.eval_mls_to_voro(&d814, &vg_204, MARGIN as f64, MARGIN as f64, 0.25, 1.80, threads);
    let a814_204 = vg_814.eval_mls_to_voro(&a_814, &vg_204, MARGIN as f64, MARGIN as f64, 0.25, 1.75, threads);
    let q814_204 = vg_814.eval_mls_to_voro(&h_814.q_w, &vg_204, MARGIN as f64, MARGIN as f64, 0.25, 1.75, threads);
    let n204 = w204 * h204;
    let (mut zb_204, mut z0_204, mut k_204, mut rw_204, mut ro_204, mut ia_204, mut iq_204, mut out_204) =
        (vec![0.0; n204], vec![0.0; n204], vec![0.0; n204], vec![0.0; n204], vec![0.0; n204], vec![0.0; n204], vec![0.0; n204], vec![false; n204]);
    for j in 0..h204 {
        for i in 0..w204 {
            let p = j * w204 + i;
            let (gi, gj) = (i0 as f64 + vg_204.px[p] * 0.25, j0 as f64 + vg_204.py[p] * 0.25);
            let d = dir_reg(gi, gj);
            let b = f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("b204"));
            zb_204[p] = b;
            z0_204[p] = if b <= 0.0 { b } else { (b + d814_204[p]).max(EPS_M) };
            k_204[p] = k5_erodibility(inputs.carve_factor(d) * inputs.climate_k(d, z0_204[p]).k, K5_K_EXPONENT);
            let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
            rw_204[p] = discharge_weight(ro);
            ro_204[p] = ro * 1e-3 / SECONDS_PER_YEAR;
            if b <= 0.0 || i == 0 || j == 0 || i + 1 == w204 || j + 1 == h204 { out_204[p] = true; }
            if (i < 8 || i + 8 >= w204 || j < 8 || j + 8 >= h204) && !out_204[p] {
                ia_204[p] = a814_204[p].max(0.0) * 0.25;
                iq_204[p] = q814_204[p].max(0.0) * 0.25;
            }
        }
    }
    let cfg_204 = VoroSolveCfg {
        rounds: 2, steps_per_round: 3, k_dt: 0.032, mfd_p: 1.30, diff_kappa: 0.032,
        a_hill_cells: 16.0, ridge_preserve: true, breach_max_m: 140.0,
        max_area: 120.0 * dx_204 * dx_204, incise_only: true,
        k_boost: None, primer_rounds: 0, forced_next: None, inflow_area: Some(&ia_204),
    };
    let (z_204, _) = solve_voronoi_k5(&vg_204, &z0_204, Some(&k_204), None, Some(&rw_204), &out_204, &cfg_204);
    let d204: Vec<f64> = z_204.iter().zip(zb_204.iter()).map(|(z, b)| z - b).collect();
    let h_204 = extract_voronoi_hydro(&vg_204, &z_204, &rw_204, &ro_204, &out_204, Some(&ia_204), Some(&iq_204), 24.0 * dx_204 * dx_204);

    let d204_loc = vg_204.eval_mls_to_grid(&d204, LW, LH, 0.0, 0.0, 0.5, 1.75, threads);
    let s0_loc: Vec<f64> = b_loc.iter().zip(d204_loc.iter()).map(|(&b, &d)| if b <= 0.0 { b } else { (b + d).max(EPS_M) }).collect();
    let z102_raw = run_k7_mfd_sharp(&s0_loc, LW, LH, dx_loc, 0.028, 3, 72.0, SEED, threads);
    let l_f32: Vec<f32> = z102_raw.iter().zip(b_loc.iter()).map(|(z, b)| (z - b) as f32).collect();
    let l_q = dequantise(&quantise(&l_f32));
    let z102_q: Vec<f64> = b_loc.iter().zip(l_q.iter()).map(|(&b, &q)| b + f64::from(q)).collect();
    let z102_e3p = bspline_l(&b_loc, &z102_q, LW, LH);
    let z102_sub = apply_subcell_river_bed(&vg_204, &h_204, &out_204, &z102_e3p, LW, LH, dx_loc, 2.0, 3);

    write_f32_le(&fdir.join("solution_voro_2l_e3p.height.f32"), &z102_e3p);
    write_f32_le(&fdir.join("solution_voro_2l_subcell.height.f32"), &z102_sub);
    write_rivers_csv(
        &fdir.join("solution_voro_2l.rivers.csv"),
        Level::L,
        (REGIONAL * 4) as u64,
        &vg_204,
        &h_204,
        &out_204,
        2,
        &|px, py| (lx0 as f64 + px * 2.0, ly0 as f64 + py * 2.0),
    );
    let fmeta = format!(
        "{{\n  \"region\": \"f2_m3b_t59_45\",\n  \"face\": 2,\n  \"seed\": {SEED},\n  \"width\": {LW},\n  \"height\": {LH},\n  \"origin_face_102m\": [{lx0}, {ly0}],\n  \"cell_size_m\": {dx_loc:.4},\n  \"k5_width\": {RW},\n  \"k5_height\": {RH},\n  \"k5_origin_face_814m\": [{ri0}, {rj0}],\n  \"k5_cell_size_m\": {dx_reg:.4},\n  \"stage\": \"runtime_e3p_and_subcell\",\n  \"baseline_is_production_default\": false,\n  \"baseline_deviation\": \"margin=128 (production default is 200) AND baseline base terrain includes continental M3b delta so K5/K7 solvers compare on identical edited valley\"\n}}\n"
    );
    fs::write(fdir.join("meta.json"), fmeta).unwrap();
    println!("[export] f2_m3b_t59_45 exported in {:.1}s", t1.elapsed().as_secs_f64());
}

pub fn export_all_study_data(out_root: &Path, threads: usize) {
    fs::create_dir_all(out_root).unwrap();
    export_r1h_alpine(out_root, threads);
    let cont = load_or_build_continent(threads);
    export_f2_m3b_and_continent(&cont, out_root, threads);
}
