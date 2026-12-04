## MODIFIED Requirements

### Requirement: ATMO-016 The water pass in the render graph and the frame targets
The lit frame graph SHALL, for a frame with water, run the copy of the scene target and the water pass after the terrain and before the composite (with an atmosphere) or the exposure passes (without), the water pass reading the copy, the scene target, the one depth buffer and the sky-view table, and drawing over the scene target and the depth so that the aerial perspective applies to water as to terrain (ADR 0042 point 2); a frame without water SHALL compile and draw as before. The copy (an HDR-sized `Rgba16Float`, 29,491,200 B at 1440p) SHALL be a frame target counted by the graph and equal to what the renderer allocates, the frame with the atmosphere and water at 1440p 103,926,032 B inside the share of 181,010,432 B (ADR 0048); no pipeline, target or bind group SHALL be created in a frame after `enable_water`; a plan with water on a renderer without it SHALL be refused naming `enable_water`, and so SHALL a water part without a lit part, a node the plan does not have and a phase outside `[0, 2 pi]`. The water shaders SHALL pass the backend's validation and the planet-scale scan (REND-005), and their vertex stages SHALL NOT read the atmosphere's block. The frustum cut of the node selection SHALL keep the tiles whose water the view sees: a field may name a water level, per tile (`HeightField::water_cull_level_at`, by default `water_cull_level`: the sea's; the viewer's world adds its lakes' levels, REND-071) and a tile whose terrain lies below it is culled by a volume that reaches up to it, only for the frustum test, so a camera low over deep water does not lose the water above the seabed it does not see.

Verify: A, C
Status: active
Source: ADR 0042 points 2 and 5, ADR 0048 point 1, ADR 0041 point 4, REND-005

#### Scenario: The frame graph
- **WHEN** the lit frame with water is compiled with and without an atmosphere
- **THEN** the passes run in the order terrain, copy, water, composite (or exposure), a water pass without its copy fails the compile naming it, and the frames without water are the graphs of before

#### Scenario: Nothing per frame
- **WHEN** frames with water are drawn after `enable_water`
- **THEN** no object is created, the graph is compiled once, the pass list names the copy and the water, and the renderer's targets equal the graph's count

#### Scenario: Water above culled seabed
- **WHEN** a camera 6 m over water 6 m deep looks 6 degrees down
- **THEN** the water covers the frame down to its bottom edge

