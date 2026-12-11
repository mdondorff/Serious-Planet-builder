## ADDED Requirements

### Requirement: TEST-236 The shader statistics command is tested against wgpu's options and a real driver
The shader statistics command (BUILD-093) SHALL be tested at tier A for its SPIR-V options against wgpu-hal 30's, its pipeline layout (every declared resource), vertex inputs and colour targets from a fixture WGSL, its source hash against the shader dump's, its entry point pairing and refusals, an override constant reaching the SPIR-V, NVIDIA's local-memory decode and the change column; the shader dump for writing each new source once with its index line and nothing when off; and locally by an ignored test on a driver with `VK_KHR_pipeline_executable_properties` that a small fragment shader reports registers and no local memory and an indexed 64-element `vec4` array reports at least its own size (64 x 16 bytes); and that `generate` refuses `--shader-dump`.

Verify: A
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 S4; IDs), BUILD-093, ADR 0142
Detail:
- the tier A tests run without a GPU (naga only) in the example's own test binary (`shader_stats`, `test = true`); the ignored test runs on Rasierklinge (`cargo test -p planet-render --example shader_stats -- --ignored the_driver_reports`); xtask's launcher test checks that WGSL paths are made absolute;
- the options test pins the values wgpu-hal 30 sets (`spv_options` against `wgpu-hal/src/vulkan/adapter.rs`'s `naga_options`); a naga or wgpu upgrade updates both in one change (ADR 0142).

#### Scenario: The fixture's layout
- **WHEN** the layout is reflected for a module that declares a uniform, a storage buffer, a texture array, a sampler and a texture no entry point uses
- **THEN** all five bindings are listed by group and binding with their descriptor types
