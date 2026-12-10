//! Tier C: the ground pack (REND-090, TEST-231) on the GPU: what the shaders read on the BC path equals the decoded fallback, BC7
//! exactly and BC5 within 1/255 (hardware may interpolate BC5 above 8 bits). On an adapter without `TEXTURE_COMPRESSION_BC` only the
//! fallback exists, and the probe compares it with itself.

use std::path::Path;

use planet_render::groundpack::{probe_pack, GroundPack};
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
