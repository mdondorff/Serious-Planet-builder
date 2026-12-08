## MODIFIED Requirements

### Requirement: REND-044 The ground shading costs at most 2.0 ms of the terrain pass
At 1440p at each pose of the pose stills (TEST-048), the per-pixel ground shading (today's material map, LOOK-008 and LOOK-009, and the materials of the ground-textures epic, O3) SHALL cost at most 2.0 ms of terrain-pass GPU time, measured by `cargo xtask perf stream shadow-cost` as the median over three round-robin rounds of the median of 41 waited frames of the full draw minus the same draw with the ground shading compiled out of the shader (`MeasureVariant::NoMaterial`, a measurement build; the product source is unchanged). The runtime-off draw is logged beside it; a pose within 20 % of the budget by it SHALL NOT be called met before the compiled-out draw is measured. The shadows have their own limit (REND-052).

Verify: A, C
Status: active
Source: owner (2026-10-23, D4), opus-planner (2026-10-27), M8 exit criterion 5, ADR 0085; owner (2026-12-08, D1 of S-GroundTex-1: the ground share is 2.0 ms of per-pixel ground shading, replacing 1.5 ms of the material map; BUDG-002's terrain, water and shadows share stays 5.0 ms), the E2 baseline (REND-077: today's material map 1.2 to 2.9 ms)

#### Scenario: The verdict
- **WHEN** a pose's full draw takes 5.5 ms and the draw without the ground shading 3 ms
- **THEN** the pose fails the budget (2.5 ms), and a pose at 1.7 ms is flagged as within 20 % of it
