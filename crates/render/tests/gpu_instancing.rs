// spec: REND-008, REND-011, REND-053, REND-095, TEST-253
//! Tier B/C GPU tests for the O2 instancing draw path:
//! - REND-008 / IC4: GPU compute cull & progressive thinning parity against CPU f32 reference in ascending order
//! - REND-095: Indirect draw equals PerDraw bit-for-bit (`max |diff| == 0`), geometry and alpha-cards
//! - REND-053: Repeat-run pixel determinism (`max |diff| == 0`)
//! - Depth prepass reduces shaded overdraw vs no-prepass (both geometry and alpha-card grass)
//! - CON-18: DebugKind view renders all four distinct kind colours
//! - IC8: 2-degree backlit grass transmission increases blade luminance while rocks stay unchanged,
//!   and layer-1 half/quarter-res depth-aware shadow upsample reports silhouette edge flicker.

use std::collections::HashSet;

use planet_frame::instances::{
    build_bench_cell, build_ic8_backlit_cell, cull_and_thin_cpu_f32, CullParamsF32, GrassRenderMode, InstanceDrawMode, InstanceKind,
    InstanceView, MeshLibrary, ProceduralMeshLibrary, DEFAULT_FADE_END_M, DEFAULT_FADE_START_M, INSTANCE_KIND_COUNT,
};
use planet_render::{AdapterPolicy, GpuContext, InstancingRenderConfig, InstancingRenderer};

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (256, 144);

fn max_channel_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(&x, &y)| x.abs_diff(y)).max().unwrap_or(0)
}

// spec: REND-008, REND-011, TEST-253
#[test]
fn gpu_cull_and_thinning_matches_cpu_f32_reference_in_ascending_order() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let lib = ProceduralMeshLibrary::build();
    let (cell, cam) = build_bench_cell(14, R, 600, 3200, 65.0, f64::from(SIZE.0) / f64::from(SIZE.1), &lib);

    let mut r = InstancingRenderer::new(&ctx, SIZE, &lib);
    r.upload_cell(&ctx, &cell, 70.0);

    let params = CullParamsF32::from_camera(cell.origin, &cam, DEFAULT_FADE_START_M, DEFAULT_FADE_END_M);
    let mesh_indices: [u32; INSTANCE_KIND_COUNT] =
        std::array::from_fn(|k| lib.mesh(InstanceKind::ALL[k], GrassRenderMode::Geometry).indices.len() as u32);
    let cpu = cull_and_thin_cpu_f32(&cell.instances, &params, mesh_indices);
    let gpu = r.run_gpu_cull_readback(&ctx, &params, GrassRenderMode::Geometry);

    let boundary: HashSet<u32> = cpu.boundary_indices.iter().copied().collect();
    let mut total_cpu = 0usize;
    let mut total_gpu = 0usize;
    for (k, &expected_idx) in mesh_indices.iter().enumerate() {
        let g = &gpu.visible_by_kind[k];
        let c = &cpu.visible_by_kind[k];
        total_cpu += c.len();
        total_gpu += g.len();
        assert_eq!(gpu.indirect[k].index_count, expected_idx);
        assert_eq!(gpu.indirect[k].instance_count as usize, g.len());
        assert_eq!(gpu.indirect[k].first_instance, 0);
        // Strictly ascending order guaranteed by atomic-free prefix-sum compaction (REND-008, REND-053).
        assert!(g.windows(2).all(|w| w[0] < w[1]), "kind {k}: GPU visible indices must be strictly ascending");

        // Every non-boundary index must match identically and in exact ascending order.
        let c_non_b: Vec<u32> = c.iter().copied().filter(|id| !boundary.contains(id)).collect();
        let g_non_b: Vec<u32> = g.iter().copied().filter(|id| !boundary.contains(id)).collect();
        assert_eq!(
            g_non_b,
            c_non_b,
            "kind {k} ({}): GPU cull differs from CPU f32 reference outside stated parity band (boundary count {})",
            InstanceKind::ALL[k].name(),
            boundary.len()
        );
    }
    println!(
        "REND-008 GPU vs CPU f32 cull: submitted {}, CPU visible {}, GPU visible {}, boundary {}",
        cell.instances.len(),
        total_cpu,
        total_gpu,
        boundary.len()
    );
    assert!(total_gpu > 100 && total_gpu < cell.instances.len(), "cull must keep visible instances and cull out-of-frustum/distant ones");
    assert!(ctx.first_error().is_none(), "wgpu error: {:?}", ctx.first_error());
}

// spec: REND-095, REND-053, TEST-253
#[test]
fn indirect_equals_per_draw_and_repeat_runs_are_bit_identical_for_geometry_and_cards() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let lib = ProceduralMeshLibrary::build();
    // Moderate count so PerDraw per-instance loop stays fast on WARP while still exercising all 4 kinds and overlap.
    let (cell, cam) = build_bench_cell(7, R, 60, 240, 28.0, f64::from(SIZE.0) / f64::from(SIZE.1), &lib);

    let mut r = InstancingRenderer::new(&ctx, SIZE, &lib);
    r.upload_cell(&ctx, &cell, 40.0);

    for grass_mode in [GrassRenderMode::Geometry, GrassRenderMode::AlphaCards] {
        for prepass in [false, true] {
            let cfg_ind =
                InstancingRenderConfig { grass_mode, draw_mode: InstanceDrawMode::Indirect, prepass, ..InstancingRenderConfig::default() };
            let res_ind = r.render(&ctx, &cell, &cam, &cfg_ind);
            let img_ind = r.read_color(&ctx);

            let cfg_pd = InstancingRenderConfig { draw_mode: InstanceDrawMode::PerDraw, ..cfg_ind };
            let res_pd = r.render(&ctx, &cell, &cam, &cfg_pd);
            let img_pd = r.read_color(&ctx);

            assert_eq!(
                max_channel_diff(&img_ind.rgba, &img_pd.rgba),
                0,
                "{grass_mode:?} prepass={prepass}: indirect must equal per-draw pixel-for-pixel"
            );
            assert_eq!(res_ind.counters.visible_instances, res_pd.counters.visible_instances);
            assert_eq!(res_ind.counters.triangles_drawn, res_pd.counters.triangles_drawn);

            // Repeat-run pixel determinism (REND-053) on a fresh renderer instance.
            let mut r2 = InstancingRenderer::new(&ctx, SIZE, &lib);
            r2.upload_cell(&ctx, &cell, 40.0);
            r2.render(&ctx, &cell, &cam, &cfg_ind);
            let img_repeat = r2.read_color(&ctx);
            assert_eq!(
                max_channel_diff(&img_ind.rgba, &img_repeat.rgba),
                0,
                "{grass_mode:?} prepass={prepass}: repeat run must be bit-identical"
            );
        }
    }
    assert!(ctx.first_error().is_none(), "wgpu error: {:?}", ctx.first_error());
}

// spec: REND-095, TEST-253
#[test]
fn depth_prepass_reduces_shaded_overdraw_for_geometry_and_alpha_cards() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let lib = ProceduralMeshLibrary::build();
    // Dense foreground grass patch so overlapping blades create real depth complexity > 1.
    let (cell, cam) = build_bench_cell(14, R, 150, 2400, 22.0, f64::from(SIZE.0) / f64::from(SIZE.1), &lib);

    let mut r = InstancingRenderer::new(&ctx, SIZE, &lib);
    r.upload_cell(&ctx, &cell, 25.0);

    for grass_mode in [GrassRenderMode::Geometry, GrassRenderMode::AlphaCards] {
        let no_pre = r.render(
            &ctx,
            &cell,
            &cam,
            &InstancingRenderConfig { grass_mode, prepass: false, measure_overdraw: true, ..InstancingRenderConfig::default() },
        );
        let with_pre = r.render(
            &ctx,
            &cell,
            &cam,
            &InstancingRenderConfig { grass_mode, prepass: true, measure_overdraw: true, ..InstancingRenderConfig::default() },
        );
        let o_no = no_pre.overdraw.expect("overdraw measured");
        let o_pre = with_pre.overdraw.expect("overdraw measured");
        println!(
            "{}: covered {} | no-prepass shaded mean {:.3} (max {}) | prepass shaded mean {:.3} (max {}) | rasterized mean {:.3} (max {})",
            grass_mode.name(),
            o_no.covered_pixels,
            o_no.shaded_mean,
            o_no.shaded_max,
            o_pre.shaded_mean,
            o_pre.shaded_max,
            o_no.rasterized_mean,
            o_no.rasterized_max
        );
        assert!(o_no.covered_pixels > 500, "{grass_mode:?}: scene must cover foreground pixels");
        assert_eq!(o_no.covered_pixels, o_pre.covered_pixels, "{grass_mode:?}: covered pixels equal with/without prepass");
        assert!(o_no.rasterized_mean > 1.2, "{grass_mode:?}: dense grass must produce > 1.2x rasterized overdraw");
        assert!(o_no.shaded_mean <= o_no.rasterized_mean + 1e-6);
        assert!(
            o_pre.shaded_mean < o_no.shaded_mean,
            "{grass_mode:?}: depth prepass must reduce shaded overdraw ({:.3} vs {:.3})",
            o_pre.shaded_mean,
            o_no.shaded_mean
        );
        assert!(o_pre.shaded_mean <= 1.05, "{grass_mode:?}: prepassed Equal shaded mean should be near 1.0, got {:.3}", o_pre.shaded_mean);
    }
    assert!(ctx.first_error().is_none(), "wgpu error: {:?}", ctx.first_error());
}

// spec: REND-095, TEST-253
#[test]
fn debug_kind_view_shows_all_four_distinct_kind_colours() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let lib = ProceduralMeshLibrary::build();
    let (cell, cam) = build_bench_cell(14, R, 240, 1200, 28.0, f64::from(SIZE.0) / f64::from(SIZE.1), &lib);
    let mut r = InstancingRenderer::new(&ctx, SIZE, &lib);
    r.upload_cell(&ctx, &cell, 32.0);

    let cfg = InstancingRenderConfig { view: InstanceView::DebugKind, ..InstancingRenderConfig::default() };
    r.render(&ctx, &cell, &cam, &cfg);
    let frame = r.read_color(&ctx);

    for kind in InstanceKind::ALL {
        let target = kind.debug_color().map(|c| (c * 255.0).round() as i32);
        let hits = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| {
                (i32::from(px[0]) - target[0]).abs() <= 3
                    && (i32::from(px[1]) - target[1]).abs() <= 3
                    && (i32::from(px[2]) - target[2]).abs() <= 3
            })
            .count();
        println!("DebugKind {}: {} pixels matching {:?}", kind.name(), hits, target);
        assert!(hits >= 10, "DebugKind view must show visible pixels for {}", kind.name());
    }
    assert!(ctx.first_error().is_none(), "wgpu error: {:?}", ctx.first_error());
}

// spec: REND-095, TEST-253
#[test]
fn ic8_backlit_grass_transmission_and_layer1_shadow_upsample() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let lib = ProceduralMeshLibrary::build();
    let (cell, cam, sun_dir) = build_ic8_backlit_cell(14, R, 1800, 24, f64::from(SIZE.0) / f64::from(SIZE.1), &lib);

    let mut r = InstancingRenderer::new(&ctx, SIZE, &lib);
    r.upload_cell(&ctx, &cell, 25.0);

    // 1. Render DebugKind first so we know exactly which pixels belong to grass vs rocks.
    r.render(&ctx, &cell, &cam, &InstancingRenderConfig { view: InstanceView::DebugKind, sun_dir, ..InstancingRenderConfig::default() });
    let dbg = r.read_color(&ctx);
    let match_kind = |px: &[u8], kind: InstanceKind| -> bool {
        let t = kind.debug_color().map(|c| (c * 255.0).round() as i32);
        (i32::from(px[0]) - t[0]).abs() <= 3 && (i32::from(px[1]) - t[1]).abs() <= 3 && (i32::from(px[2]) - t[2]).abs() <= 3
    };

    // 2. Render 2-degree backlit grass with transmission OFF vs ON.
    let base_cfg = InstancingRenderConfig { view: InstanceView::Lit, sun_dir, ..InstancingRenderConfig::default() };
    r.render(&ctx, &cell, &cam, &InstancingRenderConfig { transmission_on: false, ..base_cfg });
    let off = r.read_color(&ctx);
    r.render(&ctx, &cell, &cam, &InstancingRenderConfig { transmission_on: true, ..base_cfg });
    let on = r.read_color(&ctx);

    let luma = |px: &[u8]| 0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
    let (mut g_off, mut g_on, mut g_n) = (0.0, 0.0, 0usize);
    let (mut rock_max_diff, mut rock_n) = (0u8, 0usize);
    for ((dpx, opx), npx) in
        dbg.rgba.as_chunks::<4>().0.iter().zip(off.rgba.as_chunks::<4>().0.iter()).zip(on.rgba.as_chunks::<4>().0.iter())
    {
        if match_kind(dpx, InstanceKind::GrassTuftShort) || match_kind(dpx, InstanceKind::GrassTuftTall) {
            g_off += luma(opx);
            g_on += luma(npx);
            g_n += 1;
        } else if match_kind(dpx, InstanceKind::RockAngular) || match_kind(dpx, InstanceKind::RockCobble) {
            rock_max_diff = rock_max_diff.max(opx[0].abs_diff(npx[0]).max(opx[1].abs_diff(npx[1])).max(opx[2].abs_diff(npx[2])));
            rock_n += 1;
        }
    }
    assert!(g_n >= 500, "IC8 scene must have >= 500 grass pixels, got {g_n}");
    assert!(rock_n >= 20, "IC8 scene must have >= 20 rock pixels, got {rock_n}");
    let mean_off = g_off / g_n as f64;
    let mean_on = g_on / g_n as f64;
    let pct = 100.0 * (mean_on - mean_off) / mean_off.max(1e-6);
    println!("IC8 backlit 2-deg grass: pixels {g_n}, mean luma off {mean_off:.2}, on {mean_on:.2} ({pct:+.1} %); rocks ({rock_n} px) max diff {rock_max_diff}");
    assert!(mean_on > mean_off * 1.15, "IC8 backlit transmission must brighten grass blades by > 15% (got {pct:.1}%)");
    assert_eq!(rock_max_diff, 0, "IC8 grass transmission must leave rock pixels untouched");

    // 3. Layer-1 shadow half/quarter-res depth-aware upsample silhouette edge flicker check.
    let upsample = r.run_ic8_shadow_upsample_check(&ctx, &cell, &cam, sun_dir, GrassRenderMode::Geometry);
    for s in [upsample.half_res, upsample.quarter_res] {
        println!(
            "IC8 shadow upsample scale={}x: grass_px={} silhouette_px={} fallback_px={} flicker mean={:.4} p95={:.4} p99={:.4} max={:.4}",
            s.march_scale,
            s.grass_pixels,
            s.silhouette_pixels,
            s.fallback_pixels,
            s.flicker_mean,
            s.flicker_p95,
            s.flicker_p99,
            s.flicker_max
        );
        assert!(s.grass_pixels > 200 && s.silhouette_pixels > 20, "must exercise grass silhouettes");
        assert!(s.flicker_mean.is_finite() && (0.0..=1.0).contains(&s.flicker_max));
    }
    assert!(ctx.first_error().is_none(), "wgpu error: {:?}", ctx.first_error());
}
