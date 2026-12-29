//! Pure-Rust PNG stage sheets, dual-sun hillshades, height maps, diffs, and 1:1 zoom crops (HR3).

use std::path::Path;

use planet_cache::stage_sheet::{shade_at, Manifest, View};
use planet_generators::dump::Rgba;
use planet_generators::preview::{put_text, TEXT_ROW_H};

use crate::control::RunOutput;
use crate::metrics::HydroSummary;

pub const SUN_NW_DEG: f64 = 315.0;
pub const SUN_NE_DEG: f64 = 45.0;
const PAD: usize = 6;
const HEADER_H: usize = TEXT_ROW_H + 6;

fn to_u8(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8
}

fn manifest_for(run: &RunOutput) -> Manifest {
    Manifest {
        x0: run.x0 as u64,
        y0: run.y0 as u64,
        w: run.w,
        h: run.h,
        coarse: 8,
        cell_m: run.cell_m,
        sea_m: 0.0,
        label: run.label.clone(),
        run: Vec::new(),
    }
}

/// Hypsometric elevation colormap (sea blue -> coastal green -> lowland yellow-tan -> brown -> alpine white).
fn hypso_colour(h: f64, z_max: f64) -> [f64; 3] {
    if h <= 0.0 {
        let t = (h / -4000.0).clamp(0.0, 1.0);
        return [0.18 * (1.0 - 0.6 * t), 0.36 * (1.0 - 0.5 * t), 0.62 * (1.0 - 0.3 * t)];
    }
    let stops: &[(f64, [f64; 3])] = &[
        (0.00, [0.24, 0.52, 0.28]),
        (0.15, [0.46, 0.66, 0.36]),
        (0.35, [0.76, 0.74, 0.46]),
        (0.60, [0.64, 0.46, 0.30]),
        (0.82, [0.52, 0.48, 0.46]),
        (1.00, [0.95, 0.96, 0.98]),
    ];
    let t = (h / z_max.max(50.0)).clamp(0.0, 1.0);
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let u = (t - w[0].0) / (w[1].0 - w[0].0).max(1.0e-9);
            return [
                w[0].1[0] + (w[1].1[0] - w[0].1[0]) * u,
                w[0].1[1] + (w[1].1[1] - w[0].1[1]) * u,
                w[0].1[2] + (w[1].1[2] - w[0].1[2]) * u,
            ];
        }
    }
    stops.last().expect("stops").1
}

fn hillshade_rgb(z: &[f32], m: &Manifest, v: &View, az_deg: f64, gain_boost: f64) -> Vec<[f64; 3]> {
    let (grey, mean_h) = shade_at(z, m, v, az_deg);
    grey.iter()
        .zip(&mean_h)
        .map(|(&g0, &h)| {
            let g = (0.5 + (g0 - 0.5) * gain_boost).clamp(0.0, 1.0);
            if h <= m.sea_m {
                [0.14 + 0.25 * g, 0.24 + 0.32 * g, 0.44 + 0.38 * g]
            } else {
                [0.18 + 0.78 * g, 0.17 + 0.76 * g, 0.15 + 0.72 * g]
            }
        })
        .collect()
}

fn height_rgb(z: &[f32], m: &Manifest, v: &View, z_max: f64) -> Vec<[f64; 3]> {
    let (pw, ph) = v.px();
    let mut out = vec![[0.0; 3]; pw * ph];
    let inv = 1.0 / (v.step * v.step) as f64;
    for py in 0..ph {
        for px in 0..pw {
            let mut sum = 0.0;
            for dy in 0..v.step {
                for dx in 0..v.step {
                    let x = v.x + px * v.step + dx;
                    let y = v.y + py * v.step + dy;
                    sum += f64::from(z[y * m.w + x]);
                }
            }
            out[py * pw + px] = hypso_colour(sum * inv, z_max);
        }
    }
    out
}

/// Signed difference panel: mid-grey = 0, red = lower (a < b), blue = higher (a > b), saturating at `scale_m`.
fn diff_rgb(a: &[f32], b: &[f32], m: &Manifest, v: &View, scale_m: f64) -> Vec<[f64; 3]> {
    let (pw, ph) = v.px();
    let mut out = vec![[0.5, 0.5, 0.5]; pw * ph];
    let inv = 1.0 / (v.step * v.step) as f64;
    for py in 0..ph {
        for px in 0..pw {
            let mut sum = 0.0;
            for dy in 0..v.step {
                for dx in 0..v.step {
                    let p = (v.y + py * v.step + dy) * m.w + (v.x + px * v.step + dx);
                    sum += f64::from(a[p]) - f64::from(b[p]);
                }
            }
            let d = (sum * inv / scale_m).clamp(-1.0, 1.0);
            out[py * pw + px] = if d < 0.0 {
                let t = -d;
                [0.92 * t + 0.88 * (1.0 - t), 0.14 * t + 0.88 * (1.0 - t), 0.14 * t + 0.88 * (1.0 - t)]
            } else {
                let t = d;
                [0.14 * t + 0.88 * (1.0 - t), 0.36 * t + 0.88 * (1.0 - t), 0.94 * t + 0.88 * (1.0 - t)]
            };
        }
    }
    out
}

fn overlay_water(rgb: &mut [[f64; 3]], z: &[f32], m: &Manifest, v: &View, hydro: Option<&HydroSummary>, lakes: &[u8]) {
    const RIV_50_M2: f64 = 50.0e6;
    const RIV_300_M2: f64 = 300.0e6;
    let (pw, ph) = v.px();
    for py in 0..ph {
        for px in 0..pw {
            let mut is_lake = false;
            let mut max_area_m2 = 0.0f64;
            let mut is_uphill = false;
            for dy in 0..v.step {
                for dx in 0..v.step {
                    let p = (v.y + py * v.step + dy) * m.w + (v.x + px * v.step + dx);
                    if lakes.get(p).copied().unwrap_or(0) != 0 {
                        is_lake = true;
                    }
                    if let Some(h) = hydro {
                        if f64::from(z[p]) > m.sea_m {
                            let a = h.area_m2[p];
                            if a > max_area_m2 {
                                max_area_m2 = a;
                            }
                        }
                        if h.uphill_mask[p] != 0 {
                            is_uphill = true;
                        }
                    }
                }
            }
            let c = &mut rgb[py * pw + px];
            if is_lake {
                *c = [0.15 * c[0] + 0.12, 0.15 * c[1] + 0.45, 0.15 * c[2] + 0.82];
            }
            if is_uphill {
                *c = [0.98, 0.16, 0.16];
            } else if max_area_m2 >= RIV_300_M2 {
                // > 300 km^2 (major fixed rivers, Rule 25): vivid royal blue
                *c = [0.05, 0.30, 0.98];
            } else if max_area_m2 >= RIV_50_M2 {
                // 50-300 km^2 (river network tier, Rule 28): bright cyan
                *c = [0.10, 0.88, 0.86];
            }
        }
    }
}

struct GridPanel {
    label: String,
    rgb: Vec<[f64; 3]>,
}

fn compose_sheet(cols: usize, rows: usize, pw: usize, ph: usize, panels: &[GridPanel], banner: &str) -> Rgba {
    let banner_h = TEXT_ROW_H + 8;
    let cell_w = pw + PAD;
    let cell_h = ph + HEADER_H + PAD;
    let img_w = PAD + cols * cell_w;
    let img_h = banner_h + PAD + rows * cell_h;
    let mut data = vec![24u8; img_w * img_h * 4];
    for px in data.chunks_exact_mut(4) {
        px[3] = 255;
    }

    let mut rgba = Rgba { width: img_w as u32, height: img_h as u32, data };
    put_text(&mut rgba, PAD, 4, banner, [240, 240, 240]);

    for (idx, panel) in panels.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let ox = PAD + col * cell_w;
        let oy = banner_h + PAD + row * cell_h;
        put_text(&mut rgba, ox, oy + 2, &panel.label, [225, 225, 225]);
        let py0 = oy + HEADER_H;
        for py in 0..ph {
            for px in 0..pw {
                let c = panel.rgb[py * pw + px];
                let dst = ((py0 + py) * img_w + (ox + px)) * 4;
                rgba.data[dst] = to_u8(c[0]);
                rgba.data[dst + 1] = to_u8(c[1]);
                rgba.data[dst + 2] = to_u8(c[2]);
                rgba.data[dst + 3] = 255;
            }
        }
    }
    rgba
}

fn region_z_max(z: &[f32]) -> f64 {
    let mut land: Vec<f32> = z.iter().copied().filter(|&v| v > 0.0).step_by(17).collect();
    if land.is_empty() {
        return 1000.0;
    }
    land.sort_by(f32::total_cmp);
    f64::from(land[(land.len() * 995) / 1000]).max(100.0)
}

/// Renders the full-region stage sheet (4 rows x N stages: Height, Sun 315 NW + rivers/lakes, Sun 45 NE, Diff vs prev).
pub fn write_stage_sheet(
    run: &RunOutput,
    hydros: &[HydroSummary],
    out_path: &Path,
    commit: &str,
) -> Result<(), String> {
    let m = manifest_for(run);
    let step = (run.w / 384).max(1);
    let view = View::whole(&m, step);
    let (pw, ph) = view.px();
    let cols = run.stages.len();
    let z_max = region_z_max(&run.stages[0].z);
    let gain_boost = if z_max < 180.0 { 3.5 } else if z_max < 500.0 { 1.8 } else { 1.0 };

    let mut panels = Vec::with_capacity(cols * 4);
    // Row 0: Height maps
    for st in &run.stages {
        panels.push(GridPanel {
            label: format!("{} H(0..{:.0}m)", st.title, z_max),
            rgb: height_rgb(&st.z, &m, &view, z_max),
        });
    }
    // Row 1: Hillshade NW (315 deg) + river (50-300 km^2 cyan, >300 km^2 blue) / uphill (red) / lake overlay
    for (i, st) in run.stages.iter().enumerate() {
        let mut rgb = hillshade_rgb(&st.z, &m, &view, SUN_NW_DEG, gain_boost);
        let lakes: &[u8] = if st.id != "01_ref_base" && st.id != "02_base" && st.id != "03_water_plan" {
            &run.lake_mask_l
        } else {
            &[]
        };
        overlay_water(&mut rgb, &st.z, &m, &view, hydros.get(i), lakes);
        panels.push(GridPanel {
            label: format!("{} 315NW +WATER", st.id),
            rgb,
        });
    }
    // Row 2: Hillshade NE (45 deg) clean terrain (no overlays)
    for st in &run.stages {
        panels.push(GridPanel {
            label: format!("{} 45NE CLEAN", st.id),
            rgb: hillshade_rgb(&st.z, &m, &view, SUN_NE_DEG, gain_boost),
        });
    }
    // Row 3: Diff vs previous stage
    let base_diff_scale = if z_max < 250.0 { 5.0 } else { 15.0 };
    for (i, st) in run.stages.iter().enumerate() {
        let (label, rgb) = if i == 0 {
            (
                format!("REF BASE (GAIN {:.1}X)", gain_boost),
                hillshade_rgb(&st.z, &m, &view, SUN_NW_DEG, gain_boost),
            )
        } else if st.id == "03_water_plan" {
            let scale = if z_max < 250.0 { 25.0 } else { 50.0 };
            (
                format!("{} - BASE (+/-{:.0}m)", st.id, scale),
                diff_rgb(&st.z, &run.stages[i - 1].z, &m, &view, scale),
            )
        } else {
            let scale = if i == 1 { base_diff_scale } else { 50.0 };
            (
                format!("{} - PREV (+/-{:.0}m)", st.id, scale),
                diff_rgb(&st.z, &run.stages[i - 1].z, &m, &view, scale),
            )
        };
        panels.push(GridPanel { label, rgb });
    }

    let banner = format!(
        "{} ({}) | {} | F{} S{} m={} | {} | WATER: CYAN=50-300KM2 BLUE=>300KM2 RED=UP",
        run.region.name, run.region.role, run.label, run.region.face, run.region.seed, run.margin, commit
    );
    let img = compose_sheet(cols, 4, pw, ph, &panels, &banner);
    img.write_png(out_path).map_err(|e| format!("write {}: {e}", out_path.display()))
}

/// Renders a 1:1 full-resolution 512x512 central crop sheet so 611 m & 814 m grid artifacts are crystal clear.
pub fn write_zoom1x_sheet(run: &RunOutput, out_path: &Path, commit: &str) -> Result<(), String> {
    let m = manifest_for(run);
    let sz = 512usize.min(run.w).min(run.h);
    let view = View {
        x: (run.w - sz) / 2,
        y: (run.h - sz) / 2,
        size_x: sz,
        size_y: sz,
        step: 1,
    };
    let z_max = region_z_max(&run.stages[0].z);
    let gain_boost = if z_max < 180.0 { 3.5 } else if z_max < 500.0 { 1.8 } else { 1.0 };
    let base_diff_scale = if z_max < 250.0 { 5.0 } else { 15.0 };

    // Pick key stages: RefBase, Base, K5 S0, Final B+L (up to 4 columns)
    let pick_ids = ["01_ref_base", "02_base", "04_k5_s0", "08_final_bl"];
    let picked: Vec<_> = pick_ids.iter().filter_map(|id| run.stage(id)).collect();
    if picked.is_empty() {
        return Ok(());
    }
    let cols = picked.len();
    let (pw, ph) = view.px();
    let mut panels = Vec::with_capacity(cols * 3);
    for st in &picked {
        panels.push(GridPanel {
            label: format!("{} 1:1 315NW", st.title),
            rgb: hillshade_rgb(&st.z, &m, &view, SUN_NW_DEG, gain_boost),
        });
    }
    for st in &picked {
        panels.push(GridPanel {
            label: format!("{} 1:1 45NE", st.title),
            rgb: hillshade_rgb(&st.z, &m, &view, SUN_NE_DEG, gain_boost),
        });
    }
    for (i, st) in picked.iter().enumerate() {
        let (label, rgb) = if i == 0 {
            (
                format!("REF HEIGHT (0..{:.0}m)", z_max),
                height_rgb(&st.z, &m, &view, z_max),
            )
        } else {
            let scale = if i == 1 { base_diff_scale } else { 50.0 };
            (
                format!("{} - PREV (+/-{:.0}m)", st.id, scale),
                diff_rgb(&st.z, &picked[i - 1].z, &m, &view, scale),
            )
        };
        panels.push(GridPanel { label, rgb });
    }

    let banner = format!(
        "{} ZOOM 1:1 (52km, 1px=102m) | {} | F{} S{} m={} | {} | gain={:.1}x",
        run.region.name, run.label, run.region.face, run.region.seed, run.margin, commit, gain_boost
    );
    let img = compose_sheet(cols, 3, pw, ph, &panels, &banner);
    img.write_png(out_path).map_err(|e| format!("write {}: {e}", out_path.display()))
}

/// Renders a side-by-side comparison sheet (Control vs Candidate) for matching stages (full region).
pub fn write_compare_sheet(
    ctrl: &RunOutput,
    cand: &RunOutput,
    out_path: &Path,
    commit: &str,
) -> Result<(), String> {
    let m = manifest_for(ctrl);
    let step = (ctrl.w / 384).max(1);
    let view = View::whole(&m, step);
    let (pw, ph) = view.px();
    let z_max = region_z_max(&ctrl.stages[0].z);
    let gain_boost = if z_max < 180.0 { 3.5 } else if z_max < 500.0 { 1.8 } else { 1.0 };

    // Pair (ctrl_stage_id, cand_stage_id, row_tag)
    let pairs: &[(&str, &str, &str)] = &[
        ("02_base", "02_base", "BASE"),
        ("04_k5_s0", if cand.stage("04_mesh_814").is_some() { "04_mesh_814" } else { "04_k5_s0" }, "814M"),
        ("08_final_bl", "08_final_bl", "FINAL"),
    ];
    let mut rows = 0usize;
    let mut panels = Vec::new();
    for &(cid, nid, tag) in pairs {
        let (Some(cs), Some(ns)) = (ctrl.stage(cid), cand.stage(nid)) else {
            continue;
        };
        rows += 1;
        let scale = if tag == "BASE" {
            if z_max < 250.0 { 5.0 } else { 15.0 }
        } else {
            25.0
        };
        panels.push(GridPanel { label: format!("CTRL {tag} 315NW"), rgb: hillshade_rgb(&cs.z, &m, &view, SUN_NW_DEG, gain_boost) });
        panels.push(GridPanel { label: format!("CAND {tag} 315NW"), rgb: hillshade_rgb(&ns.z, &m, &view, SUN_NW_DEG, gain_boost) });
        panels.push(GridPanel { label: format!("CTRL {tag} 45NE"), rgb: hillshade_rgb(&cs.z, &m, &view, SUN_NE_DEG, gain_boost) });
        panels.push(GridPanel { label: format!("CAND {tag} 45NE"), rgb: hillshade_rgb(&ns.z, &m, &view, SUN_NE_DEG, gain_boost) });
        panels.push(GridPanel {
            label: format!("CAND-CTRL {tag} (+/-{scale:.0}m)"),
            rgb: diff_rgb(&ns.z, &cs.z, &m, &view, scale),
        });
    }
    if rows == 0 {
        return Ok(());
    }
    let banner = format!(
        "COMPARE {} | CTRL vs {} | F{} S{} m={} | {} | gain={:.1}x",
        ctrl.region.name, cand.label, ctrl.region.face, ctrl.region.seed, ctrl.margin, commit, gain_boost
    );
    let img = compose_sheet(5, rows, pw, ph, &panels, &banner);
    img.write_png(out_path).map_err(|e| format!("write {}: {e}", out_path.display()))
}

/// Renders a 1:1 full-resolution 512x512 central crop comparing Control vs Candidate at Base, 814m, and Final B+L.
pub fn write_compare_zoom1x_sheet(
    ctrl: &RunOutput,
    cand: &RunOutput,
    out_path: &Path,
    commit: &str,
) -> Result<(), String> {
    let m = manifest_for(ctrl);
    let sz = 512usize.min(ctrl.w).min(ctrl.h);
    let view = View {
        x: (ctrl.w - sz) / 2,
        y: (ctrl.h - sz) / 2,
        size_x: sz,
        size_y: sz,
        step: 1,
    };
    let (pw, ph) = view.px();
    let z_max = region_z_max(&ctrl.stages[0].z);
    let gain_boost = if z_max < 180.0 { 3.5 } else if z_max < 500.0 { 1.8 } else { 1.0 };

    let pairs: &[(&str, &str, &str)] = &[
        ("02_base", "02_base", "BASE"),
        ("04_k5_s0", if cand.stage("04_mesh_814").is_some() { "04_mesh_814" } else { "04_k5_s0" }, "814M"),
        ("08_final_bl", "08_final_bl", "FINAL"),
    ];
    let mut rows = 0usize;
    let mut panels = Vec::new();
    for &(cid, nid, tag) in pairs {
        let (Some(cs), Some(ns)) = (ctrl.stage(cid), cand.stage(nid)) else {
            continue;
        };
        rows += 1;
        let scale = if tag == "BASE" {
            if z_max < 250.0 { 5.0 } else { 15.0 }
        } else {
            25.0
        };
        panels.push(GridPanel { label: format!("CTRL {tag} 1:1 315NW"), rgb: hillshade_rgb(&cs.z, &m, &view, SUN_NW_DEG, gain_boost) });
        panels.push(GridPanel { label: format!("CAND {tag} 1:1 315NW"), rgb: hillshade_rgb(&ns.z, &m, &view, SUN_NW_DEG, gain_boost) });
        panels.push(GridPanel { label: format!("CTRL {tag} 1:1 45NE"), rgb: hillshade_rgb(&cs.z, &m, &view, SUN_NE_DEG, gain_boost) });
        panels.push(GridPanel { label: format!("CAND {tag} 1:1 45NE"), rgb: hillshade_rgb(&ns.z, &m, &view, SUN_NE_DEG, gain_boost) });
        panels.push(GridPanel {
            label: format!("CAND-CTRL {tag} (+/-{scale:.0}m)"),
            rgb: diff_rgb(&ns.z, &cs.z, &m, &view, scale),
        });
    }
    if rows == 0 {
        return Ok(());
    }
    let banner = format!(
        "COMPARE 1:1 {} (52km, 1px=102m) | CTRL vs {} | F{} S{} m={} | {} | gain={:.1}x",
        ctrl.region.name, cand.label, ctrl.region.face, ctrl.region.seed, ctrl.margin, commit, gain_boost
    );
    let img = compose_sheet(5, rows, pw, ph, &panels, &banner);
    img.write_png(out_path).map_err(|e| format!("write {}: {e}", out_path.display()))
}

/// Renders Gate G2 border overlap sheet:
/// Row 1: Stitched seam hillshade (Box A left of seam | Box B right of seam, 315NW, green ticks at seam)
/// Row 2: Box B - Box A diff (+/-10 m) with green 10 km inner guard box
/// Row 3: Box B - Box A diff (+/-1 m) with green 10 km inner guard box
pub fn write_border_sheet(
    region_name: &str,
    margin: usize,
    visuals: &[crate::mesh_erosion::BorderVisual],
    guard_l: usize,
    out_path: &Path,
    commit: &str,
) -> Result<(), String> {
    if visuals.is_empty() {
        return Ok(());
    }
    let ow = visuals[0].w;
    let oh = visuals[0].h;
    let step = (oh / 512).max(1);
    let pw = ow / step;
    let ph = oh / step;
    let cols = visuals.len();
    let mut panels = Vec::with_capacity(cols * 3);

    let z_max = region_z_max(&visuals[0].stitched);
    let gain_boost = if z_max < 180.0 { 3.5 } else if z_max < 500.0 { 1.8 } else { 1.0 };
    let m = Manifest {
        x0: 0,
        y0: 0,
        w: ow,
        h: oh,
        coarse: 8,
        cell_m: planet_cache::window_reads::CELL_M,
        sea_m: 0.0,
        label: String::new(),
        run: Vec::new(),
    };
    let view = View {
        x: 0,
        y: 0,
        size_x: pw * step,
        size_y: ph * step,
        step,
    };

    // Row 1: Stitched seam hillshade (A left | B right) with green top/bottom ticks at seam_x
    for vis in visuals {
        let mut rgb = hillshade_rgb(&vis.stitched, &m, &view, SUN_NW_DEG, gain_boost);
        let seam_px = pw / 2;
        for py in 0..16usize.min(ph) {
            for dx in -1isize..=1 {
                let px = (seam_px as isize + dx).clamp(0, pw as isize - 1) as usize;
                rgb[py * pw + px] = [0.1, 0.85, 0.2];
                rgb[(ph - 1 - py) * pw + px] = [0.1, 0.85, 0.2];
            }
        }
        panels.push(GridPanel {
            label: format!("{} STITCH A|B", vis.label),
            rgb,
        });
    }

    // Rows 2 & 3: B - A diffs at +/-10 m and +/-1 m
    for &scale_m in &[10.0f64, 1.0f64] {
        for vis in visuals {
            let mut rgb = vec![[0.88, 0.88, 0.88]; pw * ph];
            let inv = 1.0 / (step * step) as f64;
            for py in 0..ph {
                for px in 0..pw {
                    let mut sum = 0.0;
                    for dy in 0..step {
                        for dx in 0..step {
                            sum += f64::from(vis.diff_ba[(py * step + dy) * vis.w + (px * step + dx)]);
                        }
                    }
                    let d = (sum * inv / scale_m).clamp(-1.0, 1.0);
                    rgb[py * pw + px] = if d < 0.0 {
                        let t = -d;
                        [0.92 * t + 0.90 * (1.0 - t), 0.14 * t + 0.90 * (1.0 - t), 0.14 * t + 0.90 * (1.0 - t)]
                    } else {
                        let t = d;
                        [0.14 * t + 0.90 * (1.0 - t), 0.36 * t + 0.90 * (1.0 - t), 0.94 * t + 0.90 * (1.0 - t)]
                    };
                    // Mark 10 km inner guard box in green
                    let lx = px * step;
                    let ly = py * step;
                    let on_x = lx.abs_diff(guard_l) < step || lx.abs_diff(vis.w - guard_l) < step;
                    let on_y = ly.abs_diff(guard_l) < step || ly.abs_diff(oh - guard_l) < step;
                    if (on_x && ly >= guard_l && ly <= oh - guard_l) || (on_y && lx >= guard_l && lx <= vis.w - guard_l) {
                        rgb[py * pw + px] = [0.1, 0.72, 0.2];
                    }
                }
            }
            panels.push(GridPanel {
                label: format!("{} (+/-{scale_m:.0}m)", vis.label),
                rgb,
            });
        }
    }

    let guard_km = (guard_l as f64 * planet_cache::window_reads::CELL_M * 1.0e-3).round() as usize;
    let banner = format!(
        "G2 BORDER OVERLAP {} (78x156km, GREEN={}KM GUARD / SEAM) | m={} | {} | gain={:.1}x",
        region_name, guard_km, margin, commit, gain_boost
    );
    let img = compose_sheet(cols, 3, pw, ph, &panels, &banner);
    img.write_png(out_path).map_err(|e| format!("write {}: {e}", out_path.display()))
}

fn upscale_nearest(rgb: &[[f64; 3]], w: usize, h: usize, zoom: usize) -> Vec<[f64; 3]> {
    if zoom <= 1 {
        return rgb.to_vec();
    }
    let zw = w * zoom;
    let zh = h * zoom;
    let mut out = vec![[0.0; 3]; zw * zh];
    for y in 0..zh {
        let sy = y / zoom;
        for x in 0..zw {
            out[y * zw + x] = rgb[sy * w + (x / zoom)];
        }
    }
    out
}

/// Renders fixed close-up spot checks (Spec v18: Unseen1 Box 1 & Box 2 ravine checks, M1b Spot A G5 fixed-bed check).
pub fn write_fixed_spot_checks(
    ctrl: &RunOutput,
    cand: &RunOutput,
    out_dir: &Path,
    commit: &str,
) -> Result<(), String> {
    struct SpotSpec {
        region: &'static str,
        tag: &'static str,
        title: &'static str,
        x0: usize,
        y0: usize,
        w: usize,
        h: usize,
        zoom: usize,
    }
    const SPOTS: &[SpotSpec] = &[
        SpotSpec { region: "Unseen1", tag: "box1", title: "UNSEEN1 BOX 1 (NW MARK)", x0: 665, y0: 650, w: 314, h: 212, zoom: 2 },
        SpotSpec { region: "Unseen1", tag: "box2", title: "UNSEEN1 BOX 2 (NE MARK)", x0: 802, y0: 741, w: 155, h: 176, zoom: 4 },
        SpotSpec { region: "M1b", tag: "spotA", title: "M1B SPOT A (FIXED RIVER G5)", x0: 732, y0: 512, w: 260, h: 140, zoom: 3 },
    ];
    let (Some(cs), Some(ns)) = (ctrl.stage("08_final_bl"), cand.stage("08_final_bl")) else {
        return Ok(());
    };
    let m = manifest_for(ctrl);
    let z_max = region_z_max(&ctrl.stages[0].z);
    let gain_boost = if z_max < 180.0 { 3.5 } else if z_max < 500.0 { 1.8 } else { 1.0 };

    for sp in SPOTS {
        if ctrl.region.name != sp.region || sp.x0 + sp.w > ctrl.w || sp.y0 + sp.h > ctrl.h {
            continue;
        }
        let view = View { x: sp.x0, y: sp.y0, size_x: sp.w, size_y: sp.h, step: 1 };
        let pw = sp.w * sp.zoom;
        let ph = sp.h * sp.zoom;
        let panels = vec![
            GridPanel {
                label: "CTRL FINAL 315NW".into(),
                rgb: upscale_nearest(&hillshade_rgb(&cs.z, &m, &view, SUN_NW_DEG, gain_boost), sp.w, sp.h, sp.zoom),
            },
            GridPanel {
                label: "CAND FINAL 315NW".into(),
                rgb: upscale_nearest(&hillshade_rgb(&ns.z, &m, &view, SUN_NW_DEG, gain_boost), sp.w, sp.h, sp.zoom),
            },
            GridPanel {
                label: "CTRL FINAL 45NE".into(),
                rgb: upscale_nearest(&hillshade_rgb(&cs.z, &m, &view, SUN_NE_DEG, gain_boost), sp.w, sp.h, sp.zoom),
            },
            GridPanel {
                label: "CAND FINAL 45NE".into(),
                rgb: upscale_nearest(&hillshade_rgb(&ns.z, &m, &view, SUN_NE_DEG, gain_boost), sp.w, sp.h, sp.zoom),
            },
        ];
        let banner = format!(
            "SPOT CHECK {} | {}x ZOOM (x={}..{}, y={}..{}) | {} | m={} | {}",
            sp.title, sp.zoom, sp.x0, sp.x0 + sp.w, sp.y0, sp.y0 + sp.h, cand.label, ctrl.margin, commit
        );
        let img = compose_sheet(2, 2, pw, ph, &panels, &banner);
        let path = out_dir.join(format!("{}_m{}_spot_{}.png", ctrl.region.name, ctrl.margin, sp.tag));
        img.write_png(&path).map_err(|e| format!("write {}: {e}", path.display()))?;
    }
    Ok(())
}

