// spec: REND-011, REND-095, TEST-253
//! Tier-A tests for the O2 instancing core: procedural mesh library validity and determinism,
//! IC3 progressive distance thinning monotonicity and shared cell-border continuity at 50 % and 10 % keep,
//! CPU f32 frustum + thinning cull ordering/bounds, and InstancePathCounters zero-when-off invariant.

use planet_core::PlanetFixed;
use planet_frame::instances::{
    build_bench_cell, build_border_pair_cells, cull_and_thin_cpu_f32, distance_keep_fraction, CullParamsF32, GrassRenderMode, InstanceKind,
    InstancePathCounters, MeshLibrary, ProceduralMeshLibrary, DEFAULT_FADE_END_M, DEFAULT_FADE_START_M, INSTANCE_KIND_COUNT,
};
use planet_frame::Camera;

const R: f64 = 6_371_000.0;

// spec: REND-095, TEST-253
#[test]
fn procedural_mesh_library_is_finite_valid_and_deterministic() {
    let a = ProceduralMeshLibrary::build();
    let b = ProceduralMeshLibrary::build();
    assert_eq!(a.alpha_card_texture(), b.alpha_card_texture(), "alpha card texture is deterministic");
    let tex = a.alpha_card_texture();
    assert_eq!(tex.width, 64);
    assert_eq!(tex.height, 64);
    assert_eq!(tex.rgba.len(), 64 * 64 * 4);
    let opaque = tex.rgba.as_chunks::<4>().0.iter().filter(|px| px[3] >= 128).count();
    let transparent = tex.rgba.as_chunks::<4>().0.iter().filter(|px| px[3] < 128).count();
    assert!(opaque > 500 && transparent > 500, "alpha card has both blades ({opaque}) and cutouts ({transparent})");

    for kind in InstanceKind::ALL {
        for mode in [GrassRenderMode::Geometry, GrassRenderMode::AlphaCards] {
            let ma = a.mesh(kind, mode);
            let mb = b.mesh(kind, mode);
            assert_eq!(ma, mb, "{kind:?} {mode:?} is bit-deterministic");
            assert!(ma.triangle_count() >= 6, "{kind:?} {mode:?} has triangles");
            assert_eq!(ma.indices.len() % 3, 0);
            assert!(ma.bound_r_m.is_finite() && ma.bound_r_m > 0.0);
            assert_eq!(ma.alpha_tested, kind.is_grass() && mode == GrassRenderMode::AlphaCards);
            for &idx in &ma.indices {
                assert!((idx as usize) < ma.vertices.len(), "{kind:?} {mode:?} index in range");
            }
            for v in &ma.vertices {
                assert!(v.pos.iter().all(|x| x.is_finite()), "{kind:?} finite pos");
                let n2 = v.normal[0] * v.normal[0] + v.normal[1] * v.normal[1] + v.normal[2] * v.normal[2];
                assert!((n2 - 1.0).abs() < 1e-3, "{kind:?} unit normal: |n|^2 = {n2}");
                assert!((0.0..=1.0).contains(&v.tip_factor), "{kind:?} tip_factor in [0, 1]");
                let r = (v.pos[0] * v.pos[0] + v.pos[1] * v.pos[1] + v.pos[2] * v.pos[2]).sqrt();
                assert!(r <= ma.bound_r_m, "{kind:?} vertex {r} inside bound_r_m {}", ma.bound_r_m);
            }
        }
    }
    // Both rock kinds must have outward right-handed CCW triangle winding and outward vertex normals (no cancellation).
    for (kind, y_shift) in [(InstanceKind::RockAngular, 0.28f32), (InstanceKind::RockCobble, 0.20f32)] {
        let m = a.mesh(kind, GrassRenderMode::Geometry);
        for tri in m.indices.as_chunks::<3>().0 {
            let p0 = m.vertices[tri[0] as usize].pos;
            let p1 = m.vertices[tri[1] as usize].pos;
            let p2 = m.vertices[tri[2] as usize].pos;
            let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let gn = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let c = [(p0[0] + p1[0] + p2[0]) / 3.0, (p0[1] + p1[1] + p2[1]) / 3.0 - y_shift, (p0[2] + p1[2] + p2[2]) / 3.0];
            let dot_g = gn[0] * c[0] + gn[1] * c[1] + gn[2] * c[2];
            assert!(dot_g > 0.0, "{kind:?}: rock triangle has inward geometric winding (dot={dot_g})");
            for &vi in tri {
                let v = m.vertices[vi as usize];
                let out = [v.pos[0], v.pos[1] - y_shift, v.pos[2]];
                let len = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt().max(1e-6);
                let dot_n = (v.normal[0] * out[0] + v.normal[1] * out[1] + v.normal[2] * out[2]) / len;
                assert!(dot_n > 0.25, "{kind:?}: vertex normal points inward/tangential (dot={dot_n})");
            }
        }
    }
    // Alpha cards have strictly fewer triangles than grass blade geometry (Q3).
    assert!(
        a.mesh(InstanceKind::GrassTuftTall, GrassRenderMode::AlphaCards).triangle_count()
            < a.mesh(InstanceKind::GrassTuftTall, GrassRenderMode::Geometry).triangle_count()
    );
    // All four DebugKind colours are mutually distinct.
    for i in 0..INSTANCE_KIND_COUNT {
        for j in (i + 1)..INSTANCE_KIND_COUNT {
            let ca = InstanceKind::ALL[i].debug_color();
            let cb = InstanceKind::ALL[j].debug_color();
            let (dr, dg, db) = (ca[0] - cb[0], ca[1] - cb[1], ca[2] - cb[2]);
            let d2 = dr * dr + dg * dg + db * db;
            assert!(d2 > 0.25, "debug colours for {:?} and {:?} must be clearly distinct", InstanceKind::ALL[i], InstanceKind::ALL[j]);
        }
    }
}

// spec: REND-011, TEST-253
#[test]
fn ic3_progressive_distance_thinning_is_monotone_and_continuous_across_shared_cell_border() {
    let start = 20.0f32;
    let end = 60.0f32;
    let mut prev = 1.0f32;
    for d in 0..=80 {
        let k = distance_keep_fraction(d as f32, start, end);
        assert!((0.0..=1.0).contains(&k));
        assert!(k <= prev + 1e-6, "monotone non-increasing at d={d}: {k} > {prev}");
        prev = k;
    }
    assert_eq!(distance_keep_fraction(start, start, end), 1.0);
    assert!((distance_keep_fraction(0.5 * (start + end), start, end) - 0.5).abs() < 1e-6);
    assert_eq!(distance_keep_fraction(end, start, end), 0.0);

    // IC3 shared-border oracle: two adjacent 40 m x 40 m cells sharing an edge at east = 0,
    // evaluated from a camera along the border axis at 100%, 50%, and 10% keep distances.
    let lib = ProceduralMeshLibrary::build();
    let (cell_a, cell_b) = build_border_pair_cells(42, R, 40.0, 64, &lib);
    assert_eq!(cell_a.instances.len(), 64 * 64);
    assert_eq!(cell_b.instances.len(), 64 * 64);
    let idx_counts = [
        lib.mesh(InstanceKind::RockAngular, GrassRenderMode::Geometry).indices.len() as u32,
        lib.mesh(InstanceKind::RockCobble, GrassRenderMode::Geometry).indices.len() as u32,
        lib.mesh(InstanceKind::GrassTuftShort, GrassRenderMode::Geometry).indices.len() as u32,
        lib.mesh(InstanceKind::GrassTuftTall, GrassRenderMode::Geometry).indices.len() as u32,
    ];
    let midpoint = (cell_a.origin.0 + cell_b.origin.0) * 0.5;
    let fade_start = [20.0; INSTANCE_KIND_COUNT];
    let fade_end = [60.0; INSTANCE_KIND_COUNT];
    // Distances where keep fraction is 1.0 (d=10m), 0.5 (d=40m), and ~0.10 (d=52.17m: t=0.8042 -> 1-t^2(3-2t)=0.10).
    for (label, dist_m, expected_keep) in [("100%", 10.0, 1.0f64), ("50%", 40.0, 0.50f64), ("10%", 52.17, 0.10f64)] {
        // Place camera at `dist_m` above the shared border midpoint looking straight down so both border strips are equidistant.
        let cam = Camera {
            position: PlanetFixed(midpoint + cell_a.up * dist_m),
            forward: -cell_a.up,
            up: cell_a.north,
            fov_y_rad: 110.0_f64.to_radians(),
            aspect: 1.0,
            near_m: 0.1,
        };
        let pa = CullParamsF32::from_camera(cell_a.origin, &cam, fade_start, fade_end);
        let pb = CullParamsF32::from_camera(cell_b.origin, &cam, fade_start, fade_end);
        let ca = cull_and_thin_cpu_f32(&cell_a.instances, &pa, idx_counts);
        let cb = cull_and_thin_cpu_f32(&cell_b.instances, &pb, idx_counts);

        // Count kept instances within a 4 m strip on each side of the shared border (east in [-4, 0] for A, [0, 4] for B).
        let strip_count = |cell: &planet_frame::instances::InstanceCell, vis: &[u32], side_sign: f64| -> (usize, usize) {
            let mut total = 0usize;
            let mut kept = 0usize;
            let vis_set: std::collections::HashSet<u32> = vis.iter().copied().collect();
            for (idx, inst) in cell.instances.iter().enumerate() {
                let world_rel = (cell.origin.0 - midpoint)
                    + planet_core::Vec3::new(f64::from(inst.local_pos[0]), f64::from(inst.local_pos[1]), f64::from(inst.local_pos[2]));
                let x = world_rel.dot(cell.east);
                let y = world_rel.dot(cell.north);
                if y.abs() <= 10.0 && x * side_sign >= 0.0 && x * side_sign <= 4.0 {
                    total += 1;
                    if vis_set.contains(&(idx as u32)) {
                        kept += 1;
                    }
                }
            }
            (kept, total)
        };
        let (ka, ta) = strip_count(&cell_a, &ca.visible_by_kind[InstanceKind::GrassTuftShort.index()], -1.0);
        let (kb, tb) = strip_count(&cell_b, &cb.visible_by_kind[InstanceKind::GrassTuftShort.index()], 1.0);
        assert!(ta >= 150 && tb >= 150, "{label}: strip totals too small ({ta}, {tb})");
        let fa = ka as f64 / ta as f64;
        let fb = kb as f64 / tb as f64;
        let diff = (fa - fb).abs();
        // 3.5-sigma binomial tolerance for two independent strips.
        let p = expected_keep.clamp(0.05, 0.95);
        let sigma = libm::sqrt(p * (1.0 - p) * (1.0 / ta as f64 + 1.0 / tb as f64));
        let bound = (3.5 * sigma).max(0.03);
        println!("IC3 border {label} (d={dist_m:.2} m): strip A {ka}/{ta} ({fa:.3}), strip B {kb}/{tb} ({fb:.3}), diff {diff:.4} (bound {bound:.4})");
        assert!(diff <= bound, "IC3 border discontinuity at {label}: A={fa:.3}, B={fb:.3}, diff={diff:.4} > {bound:.4}");
        if expected_keep < 0.99 {
            assert!(
                (fa - expected_keep).abs() < 0.12 && (fb - expected_keep).abs() < 0.12,
                "{label}: keep fractions ({fa:.3}, {fb:.3}) track expected {expected_keep}"
            );
        }
    }
}

// spec: REND-011, REND-095, TEST-253
#[test]
fn cpu_f32_cull_preserves_ascending_order_and_counters_default_to_zero() {
    let lib = ProceduralMeshLibrary::build();
    let (cell, cam) = build_bench_cell(14, R, 200, 1200, 50.0, 16.0 / 9.0, &lib);
    let idx_counts = [
        lib.mesh(InstanceKind::RockAngular, GrassRenderMode::Geometry).indices.len() as u32,
        lib.mesh(InstanceKind::RockCobble, GrassRenderMode::Geometry).indices.len() as u32,
        lib.mesh(InstanceKind::GrassTuftShort, GrassRenderMode::Geometry).indices.len() as u32,
        lib.mesh(InstanceKind::GrassTuftTall, GrassRenderMode::Geometry).indices.len() as u32,
    ];
    let params = CullParamsF32::from_camera(cell.origin, &cam, DEFAULT_FADE_START_M, DEFAULT_FADE_END_M);
    let res = cull_and_thin_cpu_f32(&cell.instances, &params, idx_counts);
    assert!(res.total_visible() > 0 && res.total_visible() < cell.instances.len());
    for (k, &expected_idx) in idx_counts.iter().enumerate() {
        let vis = &res.visible_by_kind[k];
        assert_eq!(res.indirect[k].instance_count as usize, vis.len());
        assert_eq!(res.indirect[k].index_count, expected_idx);
        assert_eq!(res.indirect[k].first_instance, 0);
        assert!(vis.windows(2).all(|w| w[0] < w[1]), "kind {k} visible indices must be strictly ascending");
    }
    let counters = InstancePathCounters::default();
    assert!(counters.is_zero(), "off-by-default instance counters must all be zero");
}
