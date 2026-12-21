// spec: REND-008, REND-011, REND-053, REND-095, TEST-253
//! Tier-B differential oracle for GPU-side instance culling and progressive distance thinning
//! (`REND-008`, `ADR 0009`, `ADR 0013`, `docs/design/instancing-testability.md` IC3/IC4).

use std::collections::HashSet;

use planet_frame::instances::{
    build_bench_cell, cull_and_thin_cpu_f32, CullParamsF32, GrassRenderMode, InstanceKind, MeshLibrary, ProceduralMeshLibrary,
    DEFAULT_FADE_END_M, DEFAULT_FADE_START_M, INSTANCE_KIND_COUNT,
};
use planet_render::{AdapterPolicy, GpuContext, InstancingRenderer};

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (256, 144);

// spec: REND-008, REND-011, REND-095, TEST-253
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
        "REND-008 Tier-B GPU vs CPU f32 cull: submitted {}, CPU visible {}, GPU visible {}, boundary {}",
        cell.instances.len(),
        total_cpu,
        total_gpu,
        boundary.len()
    );
    assert!(total_gpu > 100 && total_gpu < cell.instances.len(), "cull must keep visible instances and cull out-of-frustum/distant ones");
    assert!(ctx.first_error().is_none(), "wgpu error: {:?}", ctx.first_error());
}
