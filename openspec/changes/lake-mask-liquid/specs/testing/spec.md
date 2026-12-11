## MODIFIED Requirements

### Requirement: TEST-233 The per-pixel liquid depth is tested at node edges, against the CPU and for its cost
REND-092 SHALL be tested: at tier A, `liquid_depth` on the sea, a fill, both, a dry basin below the sea and the known limit, a marked lake node with its mask wet (the lake's depth over the ground) and dry (unchanged), the word's free bits 16 to 29, the tint paths naming no water record and the lake term gated by the water pass's predicate, and fixtures of a lake edge and an ocean edge across two nodes with no step at the edge; at tier B, the shader's liquid read against `liquid_depth` and its lake term against `lake_liquid` bit-exact (TEST-226's node oracle with the fill depth); at the F9 pose (frame 27989) sheets of main against the change, with every node whose word changes a lake node; and the terrain pass's cost with the function on at most 0.05 ms above main's on the mean over the bench's poses, on the RTX.

Verify: A, B, C, D
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; S3), REND-092, TEST-226
Detail:
- a step: the liquid depths of one ground point read through the two nodes of an edge differ by more than 1e-3 m;
- the known limit is counted and reported, not gated (ADR 0051 point 6);
- the lake term (S3): its arithmetic (`material_lake_depth`) at tier B bit-exact against `lake_liquid` (TEST-226's node oracle with a level and a cover about the threshold); its record and mask read, which the probe cannot bind, at tier C on REND-070's stripes with the material on (the pixels the water pass leaves dry unchanged, the bed under the drawn water the bed a sea at the lake's level draws, and the sea term past the drawn water counted); frame 65416's material view (WARP, before and after S3) for the owner's look;
- the F9 pose: the owner's frame bundle cannot rebuild the world, so the pose is crusader's `f9.toml` over `worlds/s9-bench-c1` (seed 14); the sheets (dominant material and lit, WARP, a diff panel; the lit view also moves with the exposure) go to the owner's next look, and the plan's nodes classify the change (lead, 2026-12-11);
- the cost: a perf window on Rasierklinge (the lead's), the bench's ground shading before and after.

#### Scenario: The fixtures
- **WHEN** the lake-edge and ocean-edge fixtures are read through both nodes of their edge
- **THEN** no point of the edge has a step

#### Scenario: The F9 pose
- **WHEN** the F9 pose is drawn by main and by the change with the function on, dominant material and lit
- **THEN** only lake nodes change their words, the dominant-material view's changed pixels are counted, and the sheet goes to the owner's look
