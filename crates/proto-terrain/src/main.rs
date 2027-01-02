//! Prototype terrain & rivers harness CLI (Steps 1..8).
//!
//! Usage:
//!   proto-terrain draw-unseen [--threads N]
//!   proto-terrain mem-audit [--side 512] [--threads 4]
//!   proto-terrain bake --region <NAME|quick|all> [--margin 200|320] [--threads 4] [--fine-base] [--mesh] [--no-fixed-rivers] [--out DIR] [--control-dir DIR] [--no-raw]
//!   proto-terrain border --region <NAME> [--shift 96] [--margin 200|320] [--threads 4] [--out DIR]
//!   proto-terrain check-det --region <NAME> [--margin 200] [--fine-base] [--mesh]

mod base_cache;
mod bends;
mod control;
mod cost_audit;
mod dump;
mod edit_814;
mod fine_base;
mod lakes;
mod mesh_erosion;
mod metrics;
mod params;
mod regions;
mod render;
mod rivers;
mod smooth_courses;
mod sparse_814;
mod spline;
mod valleys;
mod voronoi;
mod voronoi_part;
mod water_plan;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use planet_cache::global_store::class_inputs;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_generators::bake::inputs::BakeInputs;
use planet_world_def::WorldDefinition;

use crate::control::{run_control, RunOutput, StageSurface};
use crate::dump::write_run_dump;
use crate::fine_base::run_fine_base;
use crate::mesh_erosion::{run_border_test, run_mesh_approach_c, run_w8_prove};
use crate::metrics::{evaluate_stage, peak_rss_mib, StageMetrics};
use crate::params::Params;
use crate::regions::{draw_four_unseen, find_region, select_regions, RegionDef};
use crate::render::{write_border_sheet, write_compare_sheet, write_compare_zoom1x_sheet, write_stage_sheet, write_zoom1x_sheet};
use crate::voronoi::audit_landmass_memory;

fn git_short_sha() -> String {
    Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .output()
        .ok()
        .and_then(|o| o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string()))
        .unwrap_or_else(|| "unknown".into())
}

fn arg_val(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn print_stage_table(region_name: &str, label: &str, margin: usize, ms: &[StageMetrics]) {
    println!(
        "\n=== {region_name} [{label}] (margin={margin}) ===\n{:<12} {:>6} {:>6} {:>6} {:>6} {:>6} {:>9} {:>10} {:>6} {:>6} {:>7} {:>6} {:>6} {:>6}",
        "stage", "L6", "L8", "L2", "Lctrl", "X8", "A1b(ax/45)", "str(all/nh)", "b_vgrd", "b_chrd", "R2p50", "R10p50", "up%", "blk%"
    );
    for m in ms {
        println!(
            "{:<12} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>+6.3} {:>4.1}/{:<4.1} {:>4.1}/{:<5.1} {:>+6.3} {:>+6.3} {:>7.1} {:>6.1} {:>6.1} {:>6.2}",
            m.stage_id,
            m.lock6,
            m.lock8,
            m.lock2,
            m.lock_ctrl,
            m.x8_all,
            m.a1b_axial_km,
            m.a1b_rot45_km,
            m.longest_straight_km,
            m.longest_straight_nonhollow_km,
            m.dir_bias_valley_grad,
            m.dir_bias_chord,
            m.relief_2km_p50_m,
            m.relief_10km_p50_m,
            m.uphill_river_pct,
            m.blocked_land_pct,
        );
    }
    for m in ms {
        if m.stage_id == "05_mesh_204" || m.stage_id == "08_final_bl" {
            println!(
                "  [A1 {region_name} {:<11}] plain L6={:.3} L8={:.3} L2={:.3} ctrl={:.3} | cap5% L6={:.3} L8={:.3} L2={:.3} ctrl={:.3} | qmax L6:{}[{},{},{},{}] L8:{}[{},{},{},{}] L2:{}[{},{},{},{}]",
                m.stage_id,
                m.lock6,
                m.lock8,
                m.lock2,
                m.lock_ctrl,
                m.lock6_cap,
                m.lock8_cap,
                m.lock2_cap,
                m.lock_ctrl_cap,
                m.lock6_axis,
                m.lock6_qmax[0], m.lock6_qmax[1], m.lock6_qmax[2], m.lock6_qmax[3],
                m.lock8_axis,
                m.lock8_qmax[0], m.lock8_qmax[1], m.lock8_qmax[2], m.lock8_qmax[3],
                m.lock2_axis,
                m.lock2_qmax[0], m.lock2_qmax[1], m.lock2_qmax[2], m.lock2_qmax[3],
            );
        }
    }
}

fn get_or_build_seed<'a>(
    cache: &'a mut BTreeMap<u64, (WorldDefinition, Arc<BakeInputs>)>,
    seed: u64,
    threads: usize,
) -> &'a (WorldDefinition, Arc<BakeInputs>) {
    cache.entry(seed).or_insert_with(|| {
        let t0 = Instant::now();
        let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
        let inputs = class_inputs(&def, seed, threads);
        inputs.lithology();
        let _ = inputs.orography();
        println!("  [seed {seed} world inputs built in {:.1}s]", t0.elapsed().as_secs_f64());
        (def, inputs)
    })
}

fn read_f32_le(path: &Path, expected_len: usize) -> Option<Vec<f32>> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() != expected_len * 4 {
        return None;
    }
    Some(bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

fn try_load_control(ctrl_root: &Path, reg: RegionDef, margin: usize, w: usize, h: usize, x0: usize, y0: usize) -> Option<RunOutput> {
    let dir = ctrl_root.join(format!("{}_m{margin}", reg.name));
    let n = w * h;
    let stage_defs = [
        ("01_ref_base", "1 REF BASE (102m)"),
        ("02_base", "2 BASE (611m C1)"),
        ("04_k5_s0", "4 K5 S0 (814m->102m)"),
        ("07_k7", "7 K7 (102m float)"),
        ("08_final_bl", "8 FINAL B+L (0.25m)"),
    ];
    let mut stages = Vec::new();
    for (id, title) in stage_defs {
        let z = read_f32_le(&dir.join(format!("{id}.f32")), n)?;
        stages.push(StageSurface { id: id.into(), title: title.into(), z, elapsed_s: 0.0 });
    }
    let lake_mask_l = std::fs::read(dir.join("lake_mask.u8")).unwrap_or_else(|_| vec![0u8; n]);
    Some(RunOutput {
        label: "control".into(),
        region: reg,
        margin,
        x0,
        y0,
        w,
        h,
        cell_m: planet_cache::window_reads::CELL_M,
        stages,
        lake_mask_l,
        lake_count: 0,
        lake_report: None,
        river_net: None,
        total_s: 0.0,
    })
}

fn run_pipeline(
    def: &WorldDefinition,
    inputs: &BakeInputs,
    reg: RegionDef,
    params: &Params,
    cache_dir: &Path,
) -> Result<RunOutput, String> {
    if params.switches.is_control() {
        run_control(def, inputs, reg, params, cache_dir)
    } else if params.switches.mesh_erosion {
        run_mesh_approach_c(def, inputs, reg, params, cache_dir)
    } else if params.switches.fine_base {
        run_fine_base(def, inputs, reg, params, cache_dir)
    } else {
        Err(format!("unsupported switch combination: {}", params.switches.label()))
    }
}

fn parse_params(args: &[String]) -> Result<Params, String> {
    let mut params = Params::default();
    if let Some(m) = arg_val(args, "--margin") {
        params.margin = m.parse().map_err(|_| format!("bad --margin `{m}`"))?;
    }
    if let Some(t) = arg_val(args, "--threads") {
        params.threads = t.parse().map_err(|_| format!("bad --threads `{t}`"))?;
    }
    if has_flag(args, "--fine-base") {
        params.switches.fine_base = true;
    }
    if has_flag(args, "--mesh") {
        params.switches.fine_base = true;
        params.switches.mesh_erosion = true;
        params.switches.fixed_rivers = !has_flag(args, "--no-fixed-rivers");
        params.switches.real_exits = has_flag(args, "--exits") && !has_flag(args, "--no-exits");
        params.switches.basin_crossings = has_flag(args, "--crossings") && !has_flag(args, "--no-crossings");
        params.switches.l13_hollows = has_flag(args, "--l13");
        params.switches.lakes = has_flag(args, "--lakes");
        params.switches.smooth_courses = has_flag(args, "--smooth-courses");
        params.switches.analytical_valleys = has_flag(args, "--valleys");
        params.switches.meanders = has_flag(args, "--bends") || has_flag(args, "--meanders");
    }
    if let Some(rs) = arg_val(args, "--bend-rock-strength") {
        params.bend_rock_strength = rs.parse().map_err(|_| format!("bad --bend-rock-strength `{rs}`"))?;
    }
    if let Some(a) = arg_val(args, "--lake-age-post") {
        params.lake_age_post_m = a.parse().map_err(|_| format!("bad --lake-age-post `{a}`"))?;
    }
    if let Some(fs) = arg_val(args, "--floor-shape") {
        params.lake_floor_shape_scale = fs.parse().map_err(|_| format!("bad --floor-shape `{fs}`"))?;
    }
    if has_flag(args, "--no-pre-lake-limits") {
        params.use_pre_lake_limits = false;
    }
    Ok(params)
}

fn cmd_bake(args: &[String]) -> Result<(), String> {
    let region_sel = arg_val(args, "--region").unwrap_or_else(|| "quick".into());
    let params = parse_params(args)?;
    let out_root = PathBuf::from(arg_val(args, "--out").unwrap_or_else(|| {
        if params.switches.is_control() {
            "target/proto-runs/g0".into()
        } else {
            format!("target/proto-runs/{}", params.switches.label())
        }
    }));
    let ctrl_root = PathBuf::from(arg_val(args, "--control-dir").unwrap_or_else(|| "target/proto-runs/g0".into()));
    let cache_dir = PathBuf::from(arg_val(args, "--cache").unwrap_or_else(|| "target/proto-cache".into()));
    let write_raw = !has_flag(args, "--no-raw");

    let regs = select_regions(&region_sel)?;
    let commit = git_short_sha();
    std::fs::create_dir_all(&out_root).map_err(|e| format!("mkdir {}: {e}", out_root.display()))?;

    let mut summary_csv = String::from(
        "region,label,margin,stage,land_frac,rmse_ref_m,max_err_ref_m,p6_peak,p8_peak,x6_all,x8_all,x8_cx,x8_cv,lock6,lock8,lock2,lock_ctrl,lock6_cap,lock8_cap,lock2_cap,lock_ctrl_cap,lock6_qmax,lock8_qmax,lock2_qmax,fft102_lat,fft102_axis,rms102_m,a1b_axial_km,a1b_rot45_km,straight_km,straight_nh_km,bias_vgrad,bias_agrad,bias_chord,r2_p50_m,r2_p95_m,r10_p50_m,r10_p95_m,uphill_pct,riv_len_km,blocked_pct,mean_fill_m,elapsed_s\n",
    );

    let mut seed_cache: BTreeMap<u64, (WorldDefinition, Arc<BakeInputs>)> = BTreeMap::new();

    for reg in regs {
        println!(
            "\n>>> Baking {} [{}] (face={}, seed={}, margin={}, threads={})...",
            reg.name,
            params.switches.label(),
            reg.face,
            reg.seed,
            params.margin,
            params.threads
        );
        let (def, inputs) = get_or_build_seed(&mut seed_cache, reg.seed, params.threads);
        let run = run_pipeline(def, inputs, reg, &params, &cache_dir)?;
        let ref_z = &run.stages[0].z;

        let mut all_metrics = Vec::with_capacity(run.stages.len());
        let mut all_hydros = Vec::with_capacity(run.stages.len());
        let has_lakes = run.lake_mask_l.iter().any(|&v| v != 0);
        for st in &run.stages {
            let lm = if has_lakes && (st.id == "06_lakes" || st.id == "07_valleys" || st.id == "08_final_bl") {
                Some(run.lake_mask_l.as_slice())
            } else {
                None
            };
            let (m, h) = evaluate_stage(&st.id, &st.z, ref_z, run.w, run.h, run.cell_m, &params, lm);
            let q6 = format!("{}:{}/{}/{}/{}", m.lock6_axis, m.lock6_qmax[0], m.lock6_qmax[1], m.lock6_qmax[2], m.lock6_qmax[3]);
            let q8 = format!("{}:{}/{}/{}/{}", m.lock8_axis, m.lock8_qmax[0], m.lock8_qmax[1], m.lock8_qmax[2], m.lock8_qmax[3]);
            let q2 = format!("{}:{}/{}/{}/{}", m.lock2_axis, m.lock2_qmax[0], m.lock2_qmax[1], m.lock2_qmax[2], m.lock2_qmax[3]);
            summary_csv.push_str(&format!(
                "{},{},{},{},{:.4},{:.3},{:.3},{:.2},{:.2},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{},{},{},{:.4},{:.4},{:.3},{:.2},{:.2},{:.2},{:.2},{:.4},{:.4},{:.4},{:.2},{:.2},{:.2},{:.2},{:.2},{:.1},{:.2},{:.3},{:.2}\n",
                run.region.name,
                run.label,
                run.margin,
                m.stage_id,
                m.land_frac,
                m.rmse_vs_ref_m,
                m.max_err_vs_ref_m,
                m.p6_peak,
                m.p8_peak,
                m.x6_all,
                m.x8_all,
                m.x8_cx,
                m.x8_cv,
                m.lock6,
                m.lock8,
                m.lock2,
                m.lock_ctrl,
                m.lock6_cap,
                m.lock8_cap,
                m.lock2_cap,
                m.lock_ctrl_cap,
                q6,
                q8,
                q2,
                m.fft102_lat,
                m.fft102_axis,
                m.rms102_m,
                m.a1b_axial_km,
                m.a1b_rot45_km,
                m.longest_straight_km,
                m.longest_straight_nonhollow_km,
                m.dir_bias_valley_grad,
                m.dir_bias_all_grad,
                m.dir_bias_chord,
                m.relief_2km_p50_m,
                m.relief_2km_p95_m,
                m.relief_10km_p50_m,
                m.relief_10km_p95_m,
                m.uphill_river_pct,
                m.river_length_km,
                m.blocked_land_pct,
                m.mean_fill_m,
                st.elapsed_s,
            ));
            all_metrics.push(m);
            all_hydros.push(h);
        }

        print_stage_table(reg.name, &run.label, params.margin, &all_metrics);
        println!(
            "  chain wall={:.1}s (lakes={}, peak RSS={:.0} MiB)",
            run.total_s,
            run.lake_count,
            peak_rss_mib()
        );

        let reg_dir = out_root.join(format!("{}_m{}", reg.name, params.margin));
        std::fs::create_dir_all(&reg_dir).map_err(|e| format!("mkdir {}: {e}", reg_dir.display()))?;
        if write_raw {
            let final_idx = run.stages.iter().position(|s| s.id == "08_final_bl").unwrap_or(run.stages.len() - 1);
            write_run_dump(&reg_dir, &run, &all_metrics, all_hydros.get(final_idx), &params, &commit)?;
        }
        write_stage_sheet(&run, &all_hydros, &reg_dir.join(format!("{}_m{}_stages.png", reg.name, params.margin)), &commit)?;
        write_zoom1x_sheet(&run, &reg_dir.join(format!("{}_m{}_zoom1x.png", reg.name, params.margin)), &commit)?;
        if let Some(lake_stage_idx) = run.stages.iter().position(|s| s.id == "06_lakes") {
            render::write_multi_inflow_lake_check(
                &run,
                &all_hydros[lake_stage_idx],
                &reg_dir.join(format!("{}_m{}_multi_inflow_lake.png", reg.name, params.margin)),
                &commit,
            )?;
        }

        if !params.switches.is_control() {
            let ctrl = match try_load_control(&ctrl_root, reg, params.margin, run.w, run.h, run.x0, run.y0) {
                Some(c) => c,
                None => {
                    let mut cp = params;
                    cp.switches = Default::default();
                    run_control(def, inputs, reg, &cp, &cache_dir)?
                }
            };
            write_compare_sheet(
                &ctrl,
                &run,
                &reg_dir.join(format!("{}_m{}_compare.png", reg.name, params.margin)),
                &commit,
            )?;
            write_compare_zoom1x_sheet(
                &ctrl,
                &run,
                &reg_dir.join(format!("{}_m{}_compare_zoom1x.png", reg.name, params.margin)),
                &commit,
            )?;
            render::write_fixed_spot_checks(&ctrl, &run, &reg_dir, &commit)?;
        }
    }

    let summary_path = out_root.join(format!("summary_m{}.csv", params.margin));
    std::fs::write(&summary_path, summary_csv).map_err(|e| format!("write {}: {e}", summary_path.display()))?;
    println!("\nWrote summary: {}", summary_path.display());
    Ok(())
}

fn cmd_border(args: &[String]) -> Result<(), String> {
    let region_sel = arg_val(args, "--region").unwrap_or_else(|| "M1b,F1".into());
    let shift_reg: usize = arg_val(args, "--shift").and_then(|s| s.parse().ok()).unwrap_or(96);
    let shared_only = args.iter().any(|a| a == "--shared-only");
    let params = parse_params(args)?;
    let out_root = PathBuf::from(arg_val(args, "--out").unwrap_or_else(|| "target/proto-runs/g2-border".into()));
    let ctrl_root = PathBuf::from(arg_val(args, "--control-dir").unwrap_or_else(|| "target/proto-runs/g0".into()));
    let cache_dir = PathBuf::from(arg_val(args, "--cache").unwrap_or_else(|| "target/proto-cache".into()));
    std::fs::create_dir_all(&out_root).map_err(|e| format!("mkdir {}: {e}", out_root.display()))?;

    let regs = select_regions(&region_sel)?;
    let commit = git_short_sha();
    let mut seed_cache: BTreeMap<u64, (WorldDefinition, Arc<BakeInputs>)> = BTreeMap::new();

    for reg in regs {
        println!(
            "\n>>> Gate G2 Border Test: {} (shift={} reg = {:.1} km, margin={}, threads={})",
            reg.name,
            shift_reg,
            shift_reg as f64 * 0.814,
            params.margin,
            params.threads
        );
        let (def, inputs) = get_or_build_seed(&mut seed_cache, reg.seed, params.threads);
        let (stats, visuals) = run_border_test(def, inputs, reg, shift_reg, &params, &cache_dir, &ctrl_root, shared_only)?;
        println!(
            "\n=== G2 BORDER OVERLAP: {} (15km inner guard) ===\n{:<20} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7}",
            reg.name, "mode", "in_max", "in_p99", "in_rms", "in>1m%", "in>10%", "riv_ok%", "riv_p99", "riv_max"
        );
        let mut csv = String::from(
            "region,margin,shift_reg,mode,in_max_m,in_p99_m,in_rmse_m,in_over_1m_pct,in_over_10m_pct,full_max_m,full_over_1m_pct,river_match_pct,river_p99_dz_m,river_max_dz_m\n",
        );
        for s in &stats {
            println!(
                "{:<20} {:>7.2} {:>7.2} {:>7.2} {:>6.2}% {:>6.2}% {:>6.2}% {:>7.2} {:>7.2}",
                s.mode,
                s.inner_max_m,
                s.inner_p99_m,
                s.inner_rmse_m,
                s.inner_over_1m_pct,
                s.inner_over_10m_pct,
                s.river_match_pct,
                s.river_p99_dz_m,
                s.river_max_dz_m,
            );
            csv.push_str(&format!(
                "{},{},{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.2},{:.3},{:.3}\n",
                reg.name,
                params.margin,
                shift_reg,
                s.mode,
                s.inner_max_m,
                s.inner_p99_m,
                s.inner_rmse_m,
                s.inner_over_1m_pct,
                s.inner_over_10m_pct,
                s.full_max_m,
                s.full_over_1m_pct,
                s.river_match_pct,
                s.river_p99_dz_m,
                s.river_max_dz_m,
            ));
        }
        let csv_path = out_root.join(format!("border_{}_m{}.csv", reg.name, params.margin));
        std::fs::write(&csv_path, csv).map_err(|e| format!("write {}: {e}", csv_path.display()))?;
        let png_path = out_root.join(format!("border_{}_m{}.png", reg.name, params.margin));
        write_border_sheet(reg.name, params.margin, &visuals, 147, &png_path, &commit)?;
        println!("  wrote {} and {}", png_path.display(), csv_path.display());
    }
    Ok(())
}

fn cmd_mem_audit(args: &[String]) -> Result<(), String> {
    let side: usize = arg_val(args, "--side").and_then(|s| s.parse().ok()).unwrap_or(512);
    let threads: usize = arg_val(args, "--threads").and_then(|s| s.parse().ok()).unwrap_or(4);
    let a = audit_landmass_memory(side, threads);
    println!("=== Gate G2 Compact Landmass Voronoi Memory Audit ===");
    println!("  sample patch:       {} x {} ({} sites)", side, side, a.measured_sample_n);
    println!("  symmetry check:     {} violations (E7)", a.symmetry_violations);
    println!("  persistent layout:  {} B/site (nbr_mask:4 + area_q16:2 + z:4 + coord:4 + k:2 + up:2 + ro:2 + flags:1)", a.persistent_b_per_site);
    println!("  transient layout:   {} B/site (filled:4 + order:4 + mfd_area:4 + z_work:4 + recv:4 + exit:4 + heap:2)", a.transient_b_per_site);
    println!("  total layout:       {} B/site (measured heap: {:.2} B/site)", a.total_b_per_site, a.measured_sample_b_per_site);
    println!("  143M landmass RAM:  {:.2} GiB (budget <= 12.00 GiB, G2 target ~60 B/site)", a.projected_143m_gib);
    if a.symmetry_violations != 0 || a.total_b_per_site > 60 {
        return Err("Gate G2 memory/symmetry audit FAILED".into());
    }
    println!("G2 MEMORY AUDIT PASS (<= 60 B/site, 0 symmetry violations).");
    Ok(())
}

fn cmd_check_det(args: &[String]) -> Result<(), String> {
    let name = arg_val(args, "--region").unwrap_or_else(|| "n2".into());
    let reg = find_region(&name).ok_or_else(|| format!("unknown region `{name}`"))?;
    let mut p1 = parse_params(args)?;
    p1.threads = 1;
    let mut p4 = p1;
    p4.threads = 4;
    let cache_dir = Path::new("target/proto-cache");

    println!(
        "Checking D1 bit-exactness on {} [{}] (margin={}): 1 thread vs 4 threads...",
        reg.name,
        p1.switches.label(),
        p1.margin
    );
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, reg.seed);
    let inputs = class_inputs(&def, reg.seed, 4);
    inputs.lithology();
    let _ = inputs.orography();
    let r1 = run_pipeline(&def, &inputs, reg, &p1, cache_dir)?;
    let r4 = run_pipeline(&def, &inputs, reg, &p4, cache_dir)?;
    assert_eq!(r1.stages.len(), r4.stages.len());
    for (s1, s4) in r1.stages.iter().zip(&r4.stages) {
        let mut diffs = 0usize;
        for (a, b) in s1.z.iter().zip(&s4.z) {
            if a.to_bits() != b.to_bits() {
                diffs += 1;
            }
        }
        println!("  stage {:<12}: {} bit-diffs (1t={:.1}s, 4t={:.1}s)", s1.id, diffs, s1.elapsed_s, s4.elapsed_s);
        if diffs != 0 {
            return Err(format!("D1 FAIL on stage {}: {diffs} bit-diffs", s1.id));
        }
    }
    let mask_diffs = r1.lake_mask_l.iter().zip(&r4.lake_mask_l).filter(|(a, b)| a != b).count();
    println!("  lake_mask_l : {} diffs (lakes 1t={} vs 4t={})", mask_diffs, r1.lake_count, r4.lake_count);
    if mask_diffs != 0 || r1.lake_count != r4.lake_count {
        return Err(format!("D1 FAIL on lake_mask_l: {mask_diffs} diffs"));
    }
    println!("D1 PASS: 0 bit-diffs across all stages and lake mask (1t == 4t).");
    Ok(())
}

fn cmd_w8_prove(args: &[String]) -> Result<(), String> {
    let region_sel = arg_val(args, "--region").unwrap_or_else(|| "M1b,F1,n2".into());
    let params = parse_params(args)?;
    let cache_dir = PathBuf::from(arg_val(args, "--cache").unwrap_or_else(|| "target/proto-cache".into()));
    let regs = select_regions(&region_sel)?;
    let mut seed_cache: BTreeMap<u64, (WorldDefinition, Arc<BakeInputs>)> = BTreeMap::new();
    for (idx, reg) in regs.iter().enumerate() {
        let (def, inputs) = get_or_build_seed(&mut seed_cache, reg.seed, params.threads);
        run_w8_prove(def, inputs, *reg, &params, &cache_dir, idx == 0)?;
    }
    Ok(())
}

fn cmd_cost_audit(args: &[String]) -> Result<(), String> {
    let region_sel = arg_val(args, "--region").unwrap_or_else(|| "M1b".into());
    let margin: usize = arg_val(args, "--margin").and_then(|s| s.parse().ok()).unwrap_or(320);
    let cache_dir = PathBuf::from(arg_val(args, "--cache").unwrap_or_else(|| "target/proto-cache-c1-empty".into()));
    let phase = arg_val(args, "--phase").unwrap_or_else(|| "all".into());
    let names: Vec<&str> = region_sel.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    crate::cost_audit::run_cost_audit(&names, margin, &cache_dir, &phase)
}

fn cmd_edit_814(args: &[String]) -> Result<(), String> {
    let region_sel = arg_val(args, "--region").unwrap_or_else(|| "F1".into());
    let suite = arg_val(args, "--suite").unwrap_or_else(|| "all".into());
    let fast = has_flag(args, "--fast");
    let params = parse_params(args)?;
    let cache_dir = PathBuf::from(arg_val(args, "--cache").unwrap_or_else(|| "target/proto-cache-step8-ref".into()));
    let out_dir = PathBuf::from(arg_val(args, "--out").unwrap_or_else(|| "target/proto-runs/step8-part-a".into()));
    let regs = select_regions(&region_sel)?;
    let mut seed_cache: BTreeMap<u64, (WorldDefinition, Arc<BakeInputs>)> = BTreeMap::new();
    for reg in regs {
        let (def, inputs) = get_or_build_seed(&mut seed_cache, reg.seed, params.threads);
        let _ = def;
        if fast {
            crate::edit_814::run_part_a_fast_suite(inputs, reg, &params, &cache_dir, &out_dir)?;
        } else {
            crate::edit_814::run_part_a_suite(inputs, reg, &params, &cache_dir, &out_dir, &suite)?;
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("draw-unseen") => {
            let t: usize = arg_val(&args[1..], "--threads").and_then(|s| s.parse().ok()).unwrap_or(4);
            draw_four_unseen(t);
            Ok(())
        }
        Some("mem-audit") => cmd_mem_audit(&args[1..]),
        Some("bake") => cmd_bake(&args[1..]),
        Some("border") => cmd_border(&args[1..]),
        Some("check-det") => cmd_check_det(&args[1..]),
        Some("w8-prove") => cmd_w8_prove(&args[1..]),
        Some("cost-audit") => cmd_cost_audit(&args[1..]),
        Some("edit-814") => cmd_edit_814(&args[1..]),
        _ => Err("usage: proto-terrain <draw-unseen|mem-audit|bake|border|check-det|w8-prove|cost-audit|edit-814> [options]".into()),
    };
    if let Err(e) = res {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
