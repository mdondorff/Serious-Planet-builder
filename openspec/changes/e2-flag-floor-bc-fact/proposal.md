## Why
S-GroundTex-1 E2 [ground-textures O1], lead orders #210 and #208 (owner, 2026-12-08): the first window flagged 17 of 268 times, seven of them the tone-map pass of 0.05 ms whose "13 % spread" is 7 microseconds. The gate becomes spread under 10 % or under 0.05 ms absolute. D2 (BC7 required or an RGBA8 fallback, due 2026-12-10) needs lavapipe's `TEXTURE_COMPRESSION_BC` in the CI log. S1 (side track): the adapter gate's test asserts four storage buffers where the lit fragment stage reads five.

## What Changes
- REND-077 (modified): the flag needs a spread of 10 % or more of the median and 0.05 ms or more (`FLAG_FLOOR_MS`; the log carries `flag_floor_ms`); the adapter's facts are one line, `adapter facts: ...` (`GpuContext::adapter_facts_line`), printed by the window runs and by the tier C hello-triangle test for the software adapter, whose output `.config/nextest.toml` keeps when it passes: the CI logs of WARP and lavapipe name `TEXTURE_COMPRESSION_BC`.
- TEST-218 (modified): the floor's cases (14 % of a 0.05 ms pass not flagged, 16 % at 0.06 ms flagged, 0.1 ms at 5 % not flagged) and the tier C facts line.
- Gate test (`crates/render/src/gate.rs`, VIEW-001 and REND-016): `max_storage_buffers_per_shader_stage` is asserted at 5 (the vertex stage reads nodes, draw records, tile references and a block; the lit fragment stage those and the river layers), not 4. The default wgpu limit is 8, so no adapter is newly refused.
- No shader, stage or golden change. The measurement path is unchanged: only which times are flagged. The first window's logs (`perf/logs/ground-baseline-*.json`, flags under the 10 % rule alone) are kept with the report in `lanes/digest/sprints/S-GroundTex-1/`, not in the repo; the report re-reads them under the floor.

## Impact
- Specs: renderer (REND-077), testing (TEST-218). Code: `crates/app/src/{baselinestats,stills}.rs`, `crates/render/src/{lib,gate}.rs`, `crates/render/tests/gpu_hello_triangle.rs`, `.config/nextest.toml`.
- Not in this change: layer 1 at low sun and `scene_copy` (tracked outside the sprint), the short window's re-timing of `cone-oblique` and `lod-step-near` (the E2 report's "Second window").
