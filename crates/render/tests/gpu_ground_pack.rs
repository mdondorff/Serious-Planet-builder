//! Tier C: the ground pack (REND-090, TEST-231) on the GPU: what the shaders read on the BC path equals the decoded fallback, BC7
//! exactly and BC5 within 1/255 (hardware may interpolate BC5 above 8 bits). On an adapter without `TEXTURE_COMPRESSION_BC` only the
//! fallback exists, and the probe compares it with itself.

use std::path::Path;

use planet_render::groundpack::{layout, probe_pack, ArrayLayout, GroundPack};
use planet_render::{AdapterPolicy, GpuContext};

// spec: REND-090
// spec: TEST-231
#[test]
fn the_bc_path_reads_what_the_decoded_fallback_reads() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack");
    let pack = GroundPack::load(&dir).expect("the CI pack loads");
    let probe = probe_pack(&ctx, &pack);
    println!("ground pack probe on {}: bc {}, max diff {:?} over {:?} texels", ctx.adapter_key(), probe.bc, probe.max_diff, probe.texels);
    for (f, n) in probe.texels.iter().enumerate() {
        assert!(*n > 0, "block file {f}: no texel compared");
    }
    assert_eq!(probe.max_diff[0], 0.0, "BC7 albedo + height: the BC path differs from the decoded fallback by {}", probe.max_diff[0]);
    for f in 1..3 {
        assert!(
            probe.max_diff[f] <= 1.0 / 255.0 + 1e-6,
            "BC5 file {f}: the BC path differs from the decoded fallback by {} (> 1/255)",
            probe.max_diff[f]
        );
    }
}

// spec: REND-090
#[test]
fn the_arrays_hold_one_layer_per_set_with_the_full_chain_or_one_texel_without_a_pack() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack");
    let pack = GroundPack::load(&dir).expect("the CI pack loads");
    let bc = probe_pack(&ctx, &pack).bc;
    let with = layout(&ctx, Some(&pack));
    let fmts: [&str; 3] = if bc { ["Bc7RgbaUnormSrgb", "Bc5RgUnorm", "Bc5RgUnorm"] } else { ["Rgba8UnormSrgb", "Rg8Unorm", "Rg8Unorm"] };
    for (a, f) in with.iter().zip(fmts) {
        assert_eq!(*a, ArrayLayout { format: f.into(), size: 128, layers: 5, levels: 8 });
    }
    let without = layout(&ctx, None);
    for (a, f) in without.iter().zip(["Rgba8UnormSrgb", "Rg8Unorm", "Rg8Unorm"]) {
        assert_eq!(*a, ArrayLayout { format: f.into(), size: 1, layers: 1, levels: 1 }, "no pack: the 1 x 1 arrays");
    }
}
