//! TEST-232 (S-GroundTex-5 E1, REND-091): the material pipelines' sources with the ground pack bound validate on the adapter (tier B).

// spec: REND-091, TEST-232
#[test]
fn the_ground_sets_sources_validate() {
    let ctx = planet_render::GpuContext::new(planet_render::AdapterPolicy::from_env()).expect("adapter");
    for (name, source, _) in planet_render::terrain::ground_sets_sources(32) {
        if let Err(e) = ctx.validate_wgsl(name, &source) {
            panic!("{e}");
        }
    }
}
