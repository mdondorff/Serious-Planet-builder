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
    if let Some(net) = run.river_net.as_ref() {
        let x0f = run.x0 as f64;
        let y0f = run.y0 as f64;
        let wf = run.w as f64;
        let hf = run.h as f64;
        let mut rcsv = String::from("reach_id,pt_idx,x_l,y_l,width_m,area_km2,z_water_m,z_bank_m,near_cutoff,has_widened_floor\n");
        for reach in &net.reaches {
            let mut touches = false;
            for pt in &reach.pts {
                let xl = pt.x102 - x0f;
                let yl = pt.y102 - y0f;
                if xl >= -50.0 && xl <= wf + 50.0 && yl >= -50.0 && yl <= hf + 50.0 {
                    touches = true;
                    break;
                }
            }
            if !touches {
                continue;
            }
            let wf_flag = u8::from(reach.has_widened_floor);
            for (pi, pt) in reach.pts.iter().enumerate() {
                let _ = writeln!(
                    rcsv,
                    "{},{},{:.3},{:.3},{:.2},{:.2},{:.2},{:.2},{},{}",
                    reach.id,
                    pi,
                    pt.x102 - x0f,
                    pt.y102 - y0f,
                    pt.width_m,
                    pt.area_m2 * 1.0e-6,
                    pt.z_water,
                    pt.z_bank,
                    u8::from(pt.near_cutoff),
                    wf_flag,
                );
            }
        }
        std::fs::write(dir.join("rivers.csv"), rcsv).map_err(|e| format!("write rivers.csv: {e}"))?;
        if !net.belt_segs.is_empty() {
            let mut bcsv = String::from("reach_id,x0_l,y0_l,x1_l,y1_l,hw0_m,hw1_m,zb0_m,zb1_m\n");
            for seg in &net.belt_segs {
                let x0l = seg.x0 - x0f;
                let y0l = seg.y0 - y0f;
                let x1l = seg.x1 - x0f;
                let y1l = seg.y1 - y0f;
                if x0l.max(x1l) < -50.0 || x0l.min(x1l) > wf + 50.0 || y0l.max(y1l) < -50.0 || y0l.min(y1l) > hf + 50.0 {
                    continue;
                }
                let _ = writeln!(
                    bcsv,
                    "{},{:.3},{:.3},{:.3},{:.3},{:.2},{:.2},{:.2},{:.2}",
                    seg.reach_id, x0l, y0l, x1l, y1l, seg.hw0_m, seg.hw1_m, seg.zb0_m, seg.zb1_m,
                );
            }
            std::fs::write(dir.join("belts.csv"), bcsv).map_err(|e| format!("write belts.csv: {e}"))?;
        }
    }
    if let Some(lrep) = run.lake_report.as_ref() {
        if !lrep.w3_lakes.is_empty() {
            let mut lcsv = String::from(
                "lake_id,state,level_m,area_km2,inflows,spill_x_l,spill_y_l,max_bed_depth_m,outlet_204_ok,shore10m_closed,shore10m_holes,shore10m_sep\n",
            );
            for lk in &lrep.w3_lakes {
                let _ = writeln!(
                    lcsv,
                    "{},{},{:.3},{:.3},{},{:.2},{:.2},{:.2},{},{},{},{}",
                    lk.id,
                    lk.state.tag(),
                    lk.level_m,
                    lk.area_km2,
                    lk.inflow_count,
                    lk.spill_x_l,
                    lk.spill_y_l,
                    lk.max_bed_depth_m,
                    u8::from(lk.outlet_connected),
                    u8::from(lk.shore10m_closed),
                    lk.shore10m_subcell_holes,
                    lk.shore10m_separate_patches,
                );
            }
            std::fs::write(dir.join("lakes.csv"), lcsv).map_err(|e| format!("write lakes.csv: {e}"))?;
        }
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
