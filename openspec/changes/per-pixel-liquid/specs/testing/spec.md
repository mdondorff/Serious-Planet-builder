## ADDED Requirements

### Requirement: TEST-233 The per-pixel liquid depth is tested at node edges, against the CPU and for its cost
REND-092 SHALL be tested: at tier A, `liquid_depth` on the sea, a fill, both, a dry basin below the sea and the known limit, and fixtures of a lake edge and an ocean edge across two nodes with no step at the edge; at tier B, the shader's liquid read against `liquid_depth` bit-exact (TEST-226's node oracle with the fill depth); at the F9 pose (frame 27989) no node-shaped step outside the known limit, counted from the frame's plan and tiles; and the ground shading's cost with the function on at most 0.05 ms above the node read's on the RTX.

Verify: A, B, C, D
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242), REND-092, TEST-226
Detail:
- a step: the liquid depths of one ground point read through the two nodes of an edge differ by more than 1e-3 m;
- the known limit is counted and reported, not gated (ADR 0051 option 1);
- the cost: a perf window on Rasierklinge (the lead's), the bench's ground shading before and after.

#### Scenario: The fixtures
- **WHEN** the lake-edge and ocean-edge fixtures are read through both nodes of their edge
- **THEN** no point of the edge has a step

#### Scenario: The F9 pose
- **WHEN** the stills scene draws the F9 pose with the function on
- **THEN** the frame's node edges have no step outside the known limit, and the count is logged
