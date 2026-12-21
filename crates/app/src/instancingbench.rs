//! `planet test-render --scene instancing-bench` and `--perf --scene instancing-bench` (REND-095, S-Instancing-1 X1 / O2).
//!
//! Renders the synthetic procedural instancing bench (2 rock kinds, 2 grass-clump kinds in both geometry and
//! alpha-card modes) with GPU compute cull + indirect draw, optional depth prepass, exact `R16Float` overdraw
//! counts, `DebugKind` view, and IC8 2-degree backlit grass + layer-1 shadow upsample measurements.
//! Off by default on all existing scenes and viewer frames (zero golden moves).

use crate::{err, facts, readiness_gate, Options};
use planet_frame::instances::{
    build_bench_cell, build_ic8_backlit_cell, GrassRenderMode, InstanceDrawMode, InstanceKind, InstanceView, MeshLibrary,
    ProceduralMeshLibrary, DEFAULT_FADE_END_M, DEFAULT_FADE_START_M,
};
use planet_perf::Protocol;
use planet_render::{GpuContext, InstanceOverdrawStats, InstancingRenderConfig, InstancingRenderer};
use std::io::Write;
use std::time::Instant;

pub const SCENE: &str = "instancing-bench";

pub fn is_scene(name: &str) -> bool {
    name == SCENE
}

#[derive(Clone, Copy, Debug)]
struct ModeMetrics {
    grass_mode: GrassRenderMode,
    prepass: bool,
    visible_instances: u64,
    triangles: u64,
    overdraw: InstanceOverdrawStats,
    median_wall_ms: f64,
    median_gpu_cull_ms: Option<f64>,
    median_gpu_prepass_ms: Option<f64>,
    median_gpu_draw_ms: Option<f64>,
}

impl ModeMetrics {
    fn total_gpu_ms(&self) -> Option<f64> {
        let draw = self.median_gpu_draw_ms?;
        let cull = self.median_gpu_cull_ms.unwrap_or(0.0);
        let pre = self.median_gpu_prepass_ms.unwrap_or(0.0);
        Some(cull + pre + draw)
    }

    fn m_triangles(&self) -> f64 {
        self.triangles as f64 / 1.0e6
    }

    fn ms_per_m_triangles(&self) -> Option<f64> {
        let gpu = self.total_gpu_ms()?;
        let mt = self.m_triangles();
        (mt > 1.0e-9).then(|| gpu / mt)
    }

    fn ms_per_m_fragments(&self) -> Option<f64> {
        let gpu = self.total_gpu_ms()?;
        let mf = self.overdraw.shaded_m_fragments();
        (mf > 1.0e-9).then(|| gpu / mf)
    }
}

fn median(mut xs: Vec<f64>) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    xs.sort_by(|a, b| a.total_cmp(b));
    xs[xs.len() / 2]
}

fn median_opt(xs: Vec<Option<f64>>) -> Option<f64> {
    let vals: Vec<f64> = xs.into_iter().flatten().collect();
    (!vals.is_empty()).then(|| median(vals))
}

/// `planet test-render --scene instancing-bench --out-dir DIR [--size WxH]` (REND-095):
/// renders `lit-geom.png`, `lit-cards.png`, `debug-kind.png`, `ic8-backlit-on.png`, `ic8-backlit-off.png`,
/// and `bench.txt` (overdraw with/without prepass, geometry vs alpha-cards, IC8 metrics). Never a perf measurement.
pub fn run_bench(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.out_dir.as_ref().ok_or("instancing-bench needs --out-dir DIR")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;

    let size = o.size.unwrap_or((1280, 720));
    let aspect = f64::from(size.0) / f64::from(size.1);
    let density_scale = (f64::from(size.0) / 1280.0).clamp(0.20, 1.0);
    let bench_rocks = ((400.0 * density_scale).round() as usize).max(60);
    let bench_grass = ((4800.0 * density_scale).round() as usize).max(600);
    let ic8_grass = ((2400.0 * density_scale).round() as usize).max(400);
    let lib = ProceduralMeshLibrary::build();
    let (cell, cam) = build_bench_cell(o.seed, crate::skeleton::RADIUS_M, bench_rocks, bench_grass, 42.0, aspect, &lib);

    let mut r = InstancingRenderer::new(ctx, size, &lib);
    r.upload_cell(ctx, &cell, 45.0);

    writeln!(
        out,
        "instancing-bench: NOT a measurement (no gate); {}x{}, {} instances ({})",
        size.0,
        size.1,
        cell.instances.len(),
        ctx.adapter_log_line()
    )
    .map_err(err)?;

    let mut report = String::new();
    report.push_str(&format!("# instancing-bench (REND-095) {}x{} seed={}\n", size.0, size.1, o.seed));
    report.push_str(&format!("# adapter: {}\n", ctx.adapter_log_line()));
    report.push_str("# grass_mode prepass visible_inst m_tris covered_px shaded_m_frags raster_m_frags shaded_overdraw raster_overdraw\n");

    for grass_mode in [GrassRenderMode::Geometry, GrassRenderMode::AlphaCards] {
        for prepass in [false, true] {
            let cfg = InstancingRenderConfig {
                grass_mode,
                draw_mode: InstanceDrawMode::Indirect,
                view: InstanceView::Lit,
                prepass,
                measure_overdraw: true,
                measure_gpu_time: false,
                ..InstancingRenderConfig::default()
            };
            let res = r.render(ctx, &cell, &cam, &cfg);
            let ov = res.overdraw.unwrap_or_default();
            report.push_str(&format!(
                "{} {} {} {:.4} {} {:.4} {:.4} {:.3} {:.3}\n",
                grass_mode.name(),
                if prepass { "prepass" } else { "no-prepass" },
                res.counters.visible_instances,
                res.counters.triangles_drawn as f64 / 1.0e6,
                ov.covered_pixels,
                ov.shaded_m_fragments(),
                ov.rasterized_m_fragments(),
                ov.shaded_mean,
                ov.rasterized_mean
            ));
            if prepass {
                let fname = match grass_mode {
                    GrassRenderMode::Geometry => "lit-geom.png",
                    GrassRenderMode::AlphaCards => "lit-cards.png",
                };
                let path = dir.join(fname);
                r.read_color(ctx).write_png(&path).map_err(|e| format!("writing {}: {e}", path.display()))?;
                writeln!(out, "wrote {}", path.display()).map_err(err)?;
            }
        }
    }

    // DebugKind view (CON-18).
    r.render(ctx, &cell, &cam, &InstancingRenderConfig { view: InstanceView::DebugKind, ..InstancingRenderConfig::default() });
    let dbg_path = dir.join("debug-kind.png");
    r.read_color(ctx).write_png(&dbg_path).map_err(|e| format!("writing {}: {e}", dbg_path.display()))?;
    writeln!(out, "wrote {}", dbg_path.display()).map_err(err)?;

    // IC8 backlit 2-degree grass + layer-1 shadow upsample check.
    let (ic8_cell, ic8_cam, sun_dir) = build_ic8_backlit_cell(o.seed, crate::skeleton::RADIUS_M, ic8_grass, 24, aspect, &lib);
    r.upload_cell(ctx, &ic8_cell, 25.0);
    let ic8_base = InstancingRenderConfig { view: InstanceView::Lit, sun_dir, ..InstancingRenderConfig::default() };
    r.render(ctx, &ic8_cell, &ic8_cam, &InstancingRenderConfig { transmission_on: false, ..ic8_base });
    let off_frame = r.read_color(ctx);
    let off_path = dir.join("ic8-backlit-off.png");
    off_frame.write_png(&off_path).map_err(|e| format!("writing {}: {e}", off_path.display()))?;

    r.render(ctx, &ic8_cell, &ic8_cam, &InstancingRenderConfig { transmission_on: true, ..ic8_base });
    let on_frame = r.read_color(ctx);
    let on_path = dir.join("ic8-backlit-on.png");
    on_frame.write_png(&on_path).map_err(|e| format!("writing {}: {e}", on_path.display()))?;

    let upsample = r.run_ic8_shadow_upsample_check(ctx, &ic8_cell, &ic8_cam, sun_dir, GrassRenderMode::Geometry);
    report.push_str(&format!(
        "# ic8_upsample half_res scale={} grass_px={} sil_px={} fallback={} flicker_mean={:.4} p95={:.4} p99={:.4} max={:.4}\n",
        upsample.half_res.march_scale,
        upsample.half_res.grass_pixels,
        upsample.half_res.silhouette_pixels,
        upsample.half_res.fallback_pixels,
        upsample.half_res.flicker_mean,
        upsample.half_res.flicker_p95,
        upsample.half_res.flicker_p99,
        upsample.half_res.flicker_max
    ));
    report.push_str(&format!(
        "# ic8_upsample quarter_res scale={} grass_px={} sil_px={} fallback={} flicker_mean={:.4} p95={:.4} p99={:.4} max={:.4}\n",
        upsample.quarter_res.march_scale,
        upsample.quarter_res.grass_pixels,
        upsample.quarter_res.silhouette_pixels,
        upsample.quarter_res.fallback_pixels,
        upsample.quarter_res.flicker_mean,
        upsample.quarter_res.flicker_p95,
        upsample.quarter_res.flicker_p99,
        upsample.quarter_res.flicker_max
    ));

    let txt_path = dir.join("bench.txt");
    std::fs::write(&txt_path, &report).map_err(|e| format!("writing {}: {e}", txt_path.display()))?;
    writeln!(out, "wrote {}", txt_path.display()).map_err(err)?;
    Ok(())
}

/// `planet test-render --perf --scene instancing-bench` (and `--perf-smoke`):
/// measures GPU cost table (ms per M triangles, ms per M fragments, overdraw with & without depth prepass,
/// geometry vs alpha-card grass) on the discrete reference GPU (or short unmeasured smoke on software).
pub fn perf_bench(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    let smoke = o.perf_smoke;
    if !smoke {
        planet_perf::check_reference_adapter(&facts(ctx)).map_err(|r| r.to_string())?;
        let _owner_override = readiness_gate(o, ctx, out)?;
    }

    let size = o.size.unwrap_or(if smoke { (320, 180) } else { (2560, 1440) });
    let aspect = f64::from(size.0) / f64::from(size.1);
    let (rocks, grass, warmup, measured) = if smoke {
        (80usize, 500usize, 1usize, 2usize)
    } else {
        let p = Protocol { warmup_frames: 8, measured_frames: 31, runs: 1, ..Protocol::default() };
        (2500usize, 48_000usize, p.warmup_frames, p.measured_frames)
    };

    let lib = ProceduralMeshLibrary::build();
    let (cell, cam) = build_bench_cell(o.seed, crate::skeleton::RADIUS_M, rocks, grass, 55.0, aspect, &lib);
    let mut r = InstancingRenderer::new(ctx, size, &lib);
    r.upload_cell(ctx, &cell, 60.0);

    writeln!(
        out,
        "instancing-bench perf ({}): {}x{}, {} instances (rocks={}, grass={}), warmup={}, measured={}, {}",
        if smoke { "SMOKE - NOT a measurement" } else { "MEASURED" },
        size.0,
        size.1,
        cell.instances.len(),
        rocks,
        grass,
        warmup,
        measured,
        ctx.adapter_log_line()
    )
    .map_err(err)?;

    let mut rows: Vec<ModeMetrics> = Vec::with_capacity(4);
    for grass_mode in [GrassRenderMode::Geometry, GrassRenderMode::AlphaCards] {
        for prepass in [false, true] {
            let base_cfg = InstancingRenderConfig {
                grass_mode,
                draw_mode: InstanceDrawMode::Indirect,
                view: InstanceView::Lit,
                prepass,
                measure_overdraw: false,
                measure_gpu_time: true,
                fade_start_m: DEFAULT_FADE_START_M,
                fade_end_m: DEFAULT_FADE_END_M,
                ..InstancingRenderConfig::default()
            };
            // Measure exact overdraw once outside the timed loop.
            let ov_res =
                r.render(ctx, &cell, &cam, &InstancingRenderConfig { measure_overdraw: true, measure_gpu_time: false, ..base_cfg });
            let overdraw = ov_res.overdraw.unwrap_or_default();
            let visible_instances = ov_res.counters.visible_instances;
            let triangles = ov_res.counters.triangles_drawn;

            for _ in 0..warmup {
                r.render(ctx, &cell, &cam, &base_cfg);
            }
            let mut walls = Vec::with_capacity(measured);
            let mut culls = Vec::with_capacity(measured);
            let mut pres = Vec::with_capacity(measured);
            let mut draws = Vec::with_capacity(measured);
            for _ in 0..measured {
                let t0 = Instant::now();
                let res = r.render(ctx, &cell, &cam, &base_cfg);
                walls.push(t0.elapsed().as_secs_f64() * 1000.0);
                culls.push(res.counters.gpu_cull_ms);
                pres.push(res.counters.gpu_prepass_ms);
                draws.push(res.counters.gpu_draw_ms);
            }
            rows.push(ModeMetrics {
                grass_mode,
                prepass,
                visible_instances,
                triangles,
                overdraw,
                median_wall_ms: median(walls),
                median_gpu_cull_ms: median_opt(culls),
                median_gpu_prepass_ms: median_opt(pres),
                median_gpu_draw_ms: median_opt(draws),
            });
        }
    }

    let mut table = String::new();
    table.push_str("# grass_mode | prepass | visible_inst | M_tris | M_shaded_frags | shaded_overdraw | raster_overdraw | wall_ms | gpu_cull_ms | gpu_prepass_ms | gpu_draw_ms | gpu_total_ms | ms_per_M_tris | ms_per_M_frags\n");
    for m in &rows {
        let fmt_opt = |v: Option<f64>| v.map_or_else(|| "n/a".to_string(), |x| format!("{x:.3}"));
        let line = format!(
            "{:<11} | {:<10} | {:>12} | {:>6.3} | {:>14.3} | {:>15.3} | {:>15.3} | {:>7.3} | {:>11} | {:>14} | {:>11} | {:>12} | {:>13} | {:>14}\n",
            m.grass_mode.name(),
            if m.prepass { "prepass" } else { "no-prepass" },
            m.visible_instances,
            m.m_triangles(),
            m.overdraw.shaded_m_fragments(),
            m.overdraw.shaded_mean,
            m.overdraw.rasterized_mean,
            m.median_wall_ms,
            fmt_opt(m.median_gpu_cull_ms),
            fmt_opt(m.median_gpu_prepass_ms),
            fmt_opt(m.median_gpu_draw_ms),
            fmt_opt(m.total_gpu_ms()),
            fmt_opt(m.ms_per_m_triangles()),
            fmt_opt(m.ms_per_m_fragments()),
        );
        table.push_str(&line);
    }

    // Mesh triangle counts per kind for easy reference in logs.
    table.push_str("# kind_tris_geom:");
    for kind in InstanceKind::ALL {
        table.push_str(&format!(" {}={}", kind.name(), lib.mesh(kind, GrassRenderMode::Geometry).triangle_count()));
    }
    table.push_str("\n# kind_tris_cards:");
    for kind in InstanceKind::ALL {
        table.push_str(&format!(" {}={}", kind.name(), lib.mesh(kind, GrassRenderMode::AlphaCards).triangle_count()));
    }
    table.push('\n');

    write!(out, "{table}").map_err(err)?;
    if let Some(path) = &o.out {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
        }
        std::fs::write(path, &table).map_err(|e| format!("writing {}: {e}", path.display()))?;
        writeln!(out, "wrote {}", path.display()).map_err(err)?;
    }
    Ok(())
}
