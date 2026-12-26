//! Raw data dumps, metadata (HR4, HR6), and CSV metric tables.

use std::fmt::Write as _;
use std::path::Path;

use crate::control::RunOutput;
use crate::metrics::{peak_rss_mib, HydroSummary, StageMetrics};
use crate::params::Params;

fn write_f32_le(path: &Path, vals: &[f32]) -> Result<(), String> {
    let mut raw = Vec::with_capacity(vals.len() * 4);
    for &v in vals {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, raw).map_err(|e| format!("write {}: {e}", path.display()))
}

/// Writes raw f32 stage grids, side data (`lake_mask.u8`, final `river_area.f32`), `meta.txt`, and `metrics.csv`.
pub fn write_run_dump(
    dir: &Path,
    run: &RunOutput,
    metrics: &[StageMetrics],
    final_hydro: Option<&HydroSummary>,
    params: &Params,
    commit: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;

    // Raw height grids (HR4)
    for st in &run.stages {
        write_f32_le(&dir.join(format!("{}.f32", st.id)), &st.z)?;
    }

    // Side data (HR2)
    std::fs::write(dir.join("lake_mask.u8"), &run.lake_mask_l).map_err(|e| format!("write lake_mask.u8: {e}"))?;
    if let Some(h) = final_hydro {
        let area_km2: Vec<f32> = h.area_m2.iter().map(|&a| (a / 1.0e6) as f32).collect();
        write_f32_le(&dir.join("river_area_km2.f32"), &area_km2)?;
        std::fs::write(dir.join("river_mask.u8"), &h.river_mask).map_err(|e| format!("write river_mask.u8: {e}"))?;
    }

    // Identity & timing metadata (HR6, HR7)
    let mut meta = String::new();
    let _ = writeln!(meta, "format=proto-terrain-dump 1");
    let _ = writeln!(meta, "commit={commit}");
    let _ = writeln!(meta, "label={}", run.label);
    let _ = writeln!(meta, "region={}", run.region.name);
    let _ = writeln!(meta, "role={}", run.region.role);
    let _ = writeln!(meta, "face={}", run.region.face);
    let _ = writeln!(meta, "seed={}", run.region.seed);
    let _ = writeln!(meta, "reg_box={},{},{},{}", run.region.i0, run.region.i1, run.region.j0, run.region.j1);
    let _ = writeln!(meta, "origin_l={},{}", run.x0, run.y0);
    let _ = writeln!(meta, "dims_l={}x{}", run.w, run.h);
    let _ = writeln!(meta, "cell_m={:.6}", run.cell_m);
    let _ = writeln!(meta, "lake_count={}", run.lake_count);
    let _ = writeln!(meta, "total_chain_s={:.3}", run.total_s);
    let _ = writeln!(meta, "peak_rss_mib={:.1}", peak_rss_mib());
    for line in params.summary_lines() {
        let _ = writeln!(meta, "param.{line}");
    }
    for st in &run.stages {
        let _ = writeln!(meta, "stage.{}.elapsed_s={:.3}", st.id, st.elapsed_s);
    }
    std::fs::write(dir.join("meta.txt"), meta).map_err(|e| format!("write meta.txt: {e}"))?;

    // Per-stage metrics CSV
    let mut csv = String::from(
        "region,label,margin,stage,land_frac,rmse_ref_m,max_err_ref_m,p6_peak,p8_peak,x6_all,x8_all,x8_cx,x8_cv,lock6,lock8,lock2,lock_ctrl,fft102_lat,fft102_axis,rms102_m,straight_km,bias_vgrad,bias_agrad,bias_chord,r2_p50_m,r2_p95_m,r10_p50_m,r10_p95_m,uphill_pct,riv_len_km,blocked_pct,mean_fill_m\n",
    );
    for m in metrics {
        let _ = writeln!(
            csv,
            "{},{},{},{},{:.4},{:.3},{:.3},{:.2},{:.2},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.3},{:.2},{:.4},{:.4},{:.4},{:.2},{:.2},{:.2},{:.2},{:.2},{:.1},{:.2},{:.3}",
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
        );
    }
    std::fs::write(dir.join("metrics.csv"), csv).map_err(|e| format!("write metrics.csv: {e}"))?;
    Ok(())
}
