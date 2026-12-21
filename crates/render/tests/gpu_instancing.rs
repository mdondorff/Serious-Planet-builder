// spec: REND-008, REND-053, REND-095, TEST-253
//! Tier-C GPU rendering tests for the O2 instancing draw path (Tier-B GPU cull differential lives in `oracle_instancing.rs`):
//! - REND-008 / REND-053 / REND-095: Indirect draw equals PerDraw bit-for-bit (`max |diff| == 0`), geometry and alpha-cards,
//!   and repeat-run pixel determinism (`max |diff| == 0`)
//! - Right-handed instance basis & outward rock normals: overhead sun lights rock top hemisphere above ambient floor
//! - Ground-seeded depth prepass reduces shaded overdraw vs no-prepass (both geometry and alpha-card grass),
//!   and underground instances are excluded from shaded overdraw when `draw_ground == true`
//! - CON-18: DebugKind view renders all four distinct kind colours
//! - IC8: 2-degree backlit grass transmission increases blade luminance while rocks stay unchanged,
//!   and layer-1 half/quarter-res depth-aware shadow upsample reports silhouette edge flicker.

use planet_core::PlanetFixed;
use planet_frame::instances::{
    bench_ground_height, build_bench_cell, build_ic8_backlit_cell, tangent_frame, CellInstance, GrassRenderMode, InstanceCell,
    InstanceDrawMode, InstanceKind, InstanceView, MeshLibrary, ProceduralMeshLibrary,
};
use planet_frame::Camera;
use planet_render::{AdapterPolicy, GpuContext, InstancingRenderConfig, InstancingRenderer};

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (256, 144);

fn max_channel_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(&x, &y)| x.abs_diff(y)).max().unwrap_or(0)
}

// spec: REND-008, REND-095, REND-053, TEST-253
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
fn overhead_sun_lights_rock_top_hemisphere_and_ground_occludes_underground_overdraw() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let lib = ProceduralMeshLibrary::build();
    let up = planet_core::Vec3::new(0.4, 0.5, 0.76811457).normalized();
    let (east, north, up) = tangent_frame(up);
    let origin = PlanetFixed(up * (R + 120.0));
    let gh0 = bench_ground_height(0.0, 0.0);

    // 1. Overhead sun lighting test on both RockAngular and RockCobble (proves outward normals & right-handed basis).
    let cam_top = Camera {
        position: PlanetFixed(origin.0 + up * (gh0 + 3.5)),
        forward: -up,
        up: north,
        fov_y_rad: 50.0_f64.to_radians(),
        aspect: f64::from(SIZE.0) / f64::from(SIZE.1),
        near_m: 0.1,
    };
    for kind in [InstanceKind::RockAngular, InstanceKind::RockCobble] {
        let mesh = lib.mesh(kind, GrassRenderMode::Geometry);
        let p = up * (gh0 + 0.25);
        let cell = InstanceCell {
            origin,
            east,
            north,
            up,
            instances: vec![CellInstance {
                local_pos: [p.x as f32, p.y as f32, p.z as f32],
                scale: 1.5,
                yaw_rad: 0.3,
                bound_r_m: mesh.bound_r_m * 1.5,
                rank_q: 0.0,
                kind,
                base_color: [0.35, 0.35, 0.35],
                ground_normal: [up.x as f32, up.y as f32, up.z as f32],
            }],
        };
        let mut r = InstancingRenderer::new(&ctx, SIZE, &lib);
        r.upload_cell(&ctx, &cell, 15.0);
        // Overhead sun (+up) vs underside sun (-up): top hemisphere must be strictly brighter with overhead sun!
        r.render(&ctx, &cell, &cam_top, &InstancingRenderConfig { draw_ground: false, sun_dir: up, ..InstancingRenderConfig::default() });
        let lit_top = r.read_color(&ctx);
        r.render(&ctx, &cell, &cam_top, &InstancingRenderConfig { draw_ground: false, sun_dir: -up, ..InstancingRenderConfig::default() });
        let lit_under = r.read_color(&ctx);
        r.render(
            &ctx,
            &cell,
            &cam_top,
            &InstancingRenderConfig { draw_ground: false, view: InstanceView::DebugKind, ..InstancingRenderConfig::default() },
        );
        let dbg = r.read_color(&ctx);
        let target = kind.debug_color().map(|c| (c * 255.0).round() as i32);
        let (mut sum_top, mut sum_under, mut n_px) = (0.0f64, 0.0f64, 0usize);
        for ((dpx, tpx), upx) in
            dbg.rgba.as_chunks::<4>().0.iter().zip(lit_top.rgba.as_chunks::<4>().0.iter()).zip(lit_under.rgba.as_chunks::<4>().0.iter())
        {
            if (i32::from(dpx[0]) - target[0]).abs() <= 3
                && (i32::from(dpx[1]) - target[1]).abs() <= 3
                && (i32::from(dpx[2]) - target[2]).abs() <= 3
            {
                sum_top += f64::from(tpx[0]) + f64::from(tpx[1]) + f64::from(tpx[2]);
                sum_under += f64::from(upx[0]) + f64::from(upx[1]) + f64::from(upx[2]);
                n_px += 1;
            }
        }
        assert!(n_px >= 200, "{kind:?}: rock must cover >= 200 pixels, got {n_px}");
        let mean_top = sum_top / (3.0 * n_px as f64);
        let mean_under = sum_under / (3.0 * n_px as f64);
        println!("{kind:?} top hemisphere ({n_px} px): overhead sun luma {mean_top:.1}, underside sun luma {mean_under:.1}");
        assert!(
            mean_top > mean_under + 40.0,
            "{kind:?}: top hemisphere must be much brighter under overhead sun ({mean_top:.1}) than underside sun ({mean_under:.1})"
        );
    }

    // 2. Ground-seeded overdraw occlusion: an instance buried 3 m below ground must produce 0 shaded fragments
    //    while still rasterizing > 0 fragments without depth test.
    let buried_pos = up * (gh0 - 3.0);
    let mesh = lib.mesh(InstanceKind::RockAngular, GrassRenderMode::Geometry);
    let buried_cell = InstanceCell {
        origin,
        east,
        north,
        up,
        instances: vec![CellInstance {
            local_pos: [buried_pos.x as f32, buried_pos.y as f32, buried_pos.z as f32],
            scale: 1.0,
            yaw_rad: 0.0,
            bound_r_m: mesh.bound_r_m,
            rank_q: 0.0,
            kind: InstanceKind::RockAngular,
            base_color: [0.4, 0.4, 0.4],
            ground_normal: [up.x as f32, up.y as f32, up.z as f32],
        }],
    };
    let mut r = InstancingRenderer::new(&ctx, SIZE, &lib);
    r.upload_cell(&ctx, &buried_cell, 15.0);
    for prepass in [false, true] {
        let res = r.render(
            &ctx,
            &buried_cell,
            &cam_top,
            &InstancingRenderConfig { draw_ground: true, prepass, measure_overdraw: true, ..InstancingRenderConfig::default() },
        );
        let ov = res.overdraw.expect("overdraw measured");
        assert!(ov.total_rasterized_fragments > 100, "prepass={prepass}: buried rock must still rasterize fragments");
        assert_eq!(
            ov.total_shaded_fragments, 0,
            "prepass={prepass}: ground-seeded depth must occlude buried rock (got {} shaded)",
            ov.total_shaded_fragments
        );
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
