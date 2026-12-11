## ADDED Requirements

### Requirement: TEST-233 The per-pixel liquid depth is tested at node edges, against the CPU and for its cost
REND-092 SHALL be tested: at tier A, `liquid_depth` on the sea, a fill, both, a dry basin below the sea and the known limit, and fixtures of a lake edge and an ocean edge across two nodes with no step at the edge; at tier B, the shader's liquid read against `liquid_depth` bit-exact (TEST-226's node oracle with the fill depth); at the F9 pose (frame 27989) every pixel the change moves is one where REND-080 read a lake level with no fill, by look-compare sheets of main against the change; and the ground shading's cost with the function on at most 0.05 ms above the node read's on the RTX.

Verify: A, B, C, D
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242), REND-092, TEST-226
Detail:
- a step: the liquid depths of one ground point read through the two nodes of an edge differ by more than 1e-3 m;
- the known limit is counted and reported, not gated (ADR 0051 option 1);
- the F9 pose: the owner's frame bundle cannot rebuild the world, so the pose is crusader's `f9.toml` over `worlds/s9-bench-c1` (seed 14); the sheets (dominant material and lit, WARP, a diff panel) go to the owner's next look, and a CPU replica of the plan's nodes classifies the changed pixels (lead, 2026-12-11);
- the cost: a perf window on Rasierklinge (the lead's), the bench's ground shading before and after.

#### Scenario: The fixtures
- **WHEN** the lake-edge and ocean-edge fixtures are read through both nodes of their edge
- **THEN** no point of the edge has a step

#### Scenario: The F9 pose
- **WHEN** the F9 pose is drawn by main and by the change with the function on, dominant material and lit
- **THEN** every changed pixel lies on a lake node's ground with no fill, and the sheet goes to the owner's look
