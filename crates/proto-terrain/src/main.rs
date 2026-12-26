//! Prototype terrain & rivers harness CLI (Steps 1..7).
//!
//! Usage:
//!   proto-terrain draw-unseen [--threads N]
//!   proto-terrain bake --region <NAME|quick|all> [--margin 200|320] [--threads 4] [--out DIR] [--no-raw]
//!   proto-terrain check-det --region <NAME> [--margin 200]

mod base_cache;
mod control;
mod dump;
mod metrics;
mod params;
mod regions;
mod render;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use planet_cache::global_store::class_inputs;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_generators::bake::inputs::BakeInputs;
use planet_world_def::WorldDefinition;

use crate::control::run_control;
use crate::dump::write_run_dump;
use crate::metrics::{evaluate_stage, peak_rss_mib, StageMetrics};
use crate::params::Params;
use crate::regions::{draw_four_unseen, find_region, select_regions};
use crate::render::{write_stage_sheet, write_zoom1x_sheet};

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

fn print_stage_table(region_name: &str, margin: usize, ms: &[StageMetrics]) {
    println!(
        "\n=== {region_name} (margin={margin}) ===\n{:<12} {:>6} {:>6} {:>5} {:>5} {:>7} {:>7} {:>6} {:>6} {:>7} {:>7} {:>6} {:>6} {:>6} {:>6}",
        "stage", "rmse", "maxE", "P6", "P8", "X6", "X8", "FFT102", "str_km", "b_vgrd", "b_chrd", "R2p50", "R10p50", "up%", "blk%"
    );
    for m in ms {
        println!(
            "{:<12} {:>6.2} {:>6.1} {:>5.1} {:>5.1} {:>+7.3} {:>+7.3} {:>6.3} {:>6.1} {:>+7.3} {:>+7.3} {:>6.1} {:>6.1} {:>6.1} {:>6.2}",
            m.stage_id,
            m.rmse_vs_ref_m,
            m.max_err_vs_ref_m,
            m.p6_peak,
            m.p8_peak,
            m.x6_all,
            m.x8_all,
            m.fft102_lat,
            m.longest_straight_km,
            m.dir_bias_valley_grad,
            m.dir_bias_chord,
            m.relief_2km_p50_m,
            m.relief_10km_p50_m,
            m.uphill_river_pct,
            m.blocked_land_pct,
        );
    }
}

fn get_or_build_seed<'a>(
    cache: &'a mut BTreeMap<u64, (WorldDefinition, std::sync::Arc<BakeInputs>)>,
    seed: u64,
    threads: usize,
) -> &'a (WorldDefinition, std::sync::Arc<BakeInputs>) {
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

fn cmd_bake(args: &[String]) -> Result<(), String> {
    let region_sel = arg_val(args, "--region").unwrap_or_else(|| "quick".into());
    let mut params = Params::default();
    if let Some(m) = arg_val(args, "--margin") {
        params.margin = m.parse().map_err(|_| format!("bad --margin `{m}`"))?;
    }
    if let Some(t) = arg_val(args, "--threads") {
        params.threads = t.parse().map_err(|_| format!("bad --threads `{t}`"))?;
    }
    let out_root = PathBuf::from(arg_val(args, "--out").unwrap_or_else(|| "target/proto-runs/g0".into()));
    let cache_dir = PathBuf::from(arg_val(args, "--cache").unwrap_or_else(|| "target/proto-cache".into()));
    let write_raw = !has_flag(args, "--no-raw");

    let regs = select_regions(&region_sel)?;
    let commit = git_short_sha();
    std::fs::create_dir_all(&out_root).map_err(|e| format!("mkdir {}: {e}", out_root.display()))?;

    let mut summary_csv = String::from(
        "region,label,margin,stage,land_frac,rmse_ref_m,max_err_ref_m,p6_peak,p8_peak,x6_all,x8_all,x8_cx,x8_cv,fft102_lat,fft102_axis,rms102_m,straight_km,bias_vgrad,bias_agrad,bias_chord,r2_p50_m,r2_p95_m,r10_p50_m,r10_p95_m,uphill_pct,riv_len_km,blocked_pct,mean_fill_m,elapsed_s\n",
    );

    let mut seed_cache: BTreeMap<u64, (WorldDefinition, std::sync::Arc<BakeInputs>)> = BTreeMap::new();

    for reg in regs {
        println!(
            "\n>>> Baking {} (face={}, seed={}, margin={}, threads={})...",
            reg.name, reg.face, reg.seed, params.margin, params.threads
        );
        let (def, inputs) = get_or_build_seed(&mut seed_cache, reg.seed, params.threads);
        let run = run_control(def, inputs, reg, &params, &cache_dir)?;
        let ref_z = &run.stages[0].z;

        let mut all_metrics = Vec::with_capacity(run.stages.len());
        let mut all_hydros = Vec::with_capacity(run.stages.len());
        for st in &run.stages {
            let (m, h) = evaluate_stage(&st.id, &st.z, ref_z, run.w, run.h, run.cell_m, &params);
            summary_csv.push_str(&format!(
                "{},{},{},{},{:.4},{:.3},{:.3},{:.2},{:.2},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.3},{:.2},{:.4},{:.4},{:.4},{:.2},{:.2},{:.2},{:.2},{:.2},{:.1},{:.2},{:.3},{:.2}\n",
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
                m.fft102_lat,
                m.fft102_axis,
                m.rms102_m,
                m.longest_straight_km,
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

        print_stage_table(reg.name, params.margin, &all_metrics);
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
    }

    let summary_path = out_root.join(format!("summary_m{}.csv", params.margin));
    std::fs::write(&summary_path, summary_csv).map_err(|e| format!("write {}: {e}", summary_path.display()))?;
    println!("\nWrote summary: {}", summary_path.display());
    Ok(())
}

fn cmd_check_det(args: &[String]) -> Result<(), String> {
    let name = arg_val(args, "--region").unwrap_or_else(|| "n2".into());
    let reg = find_region(&name).ok_or_else(|| format!("unknown region `{name}`"))?;
    let mut p1 = Params::default();
    if let Some(m) = arg_val(args, "--margin") {
        p1.margin = m.parse().map_err(|_| format!("bad --margin `{m}`"))?;
    }
    p1.threads = 1;
    let mut p4 = p1;
    p4.threads = 4;
    let cache_dir = Path::new("target/proto-cache");

    println!("Checking D1 bit-exactness on {} (margin={}): 1 thread vs 4 threads...", reg.name, p1.margin);
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, reg.seed);
    let inputs = class_inputs(&def, reg.seed, 4);
    inputs.lithology();
    let _ = inputs.orography();
    let r1 = run_control(&def, &inputs, reg, &p1, cache_dir)?;
    let r4 = run_control(&def, &inputs, reg, &p4, cache_dir)?;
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
    println!("D1 PASS: 0 bit-diffs across all stages (1t == 4t).");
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
        Some("bake") => cmd_bake(&args[1..]),
        Some("check-det") => cmd_check_det(&args[1..]),
        _ => Err("usage: proto-terrain <draw-unseen|bake|check-det> [options]".into()),
    };
    if let Err(e) = res {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
