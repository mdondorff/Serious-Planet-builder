## ADDED Requirements

### Requirement: REND-096 The cover part of the lit frame
A terrain plan MAY carry a cover part (ADR 0145 point 11): the keys, f64 origins and counts of resident placement cells, their scene-unit sun and sky radiance and their distance thinning. The renderer SHALL draw it in the lit frame after the terrain and its shadow and before the water, through the GPU cull and indirect draw of REND-095, into the HDR scene target against the terrain's reversed-Z depth, lit by the lit plan's sun with the terrain's pre-exposure. Cells are resident and evicted by key; a named cell not resident, or of another count, SHALL not be drawn and SHALL be counted. A plan without the part SHALL draw, and have the text and hash, it had before.

Verify: A, C
Status: active
Source: S-Instancing-2 X2, ADR 0145 points 7, 8 and 11 (accepted), REND-008, REND-095, CON-03, CON-11, CON-12, GEN-241
Detail:
- the part: `planet_frame::cover::CoverPlan` (`cover` and `cdraw` text lines, floats as hex bits, round-trip; a cell's key is `cover_cell_key(cell, identity)`, the identity folding the placement words, the surface material table, the body's radius and the field's revision, so an edit re-keys the cells it touches);
- residency: the app queues `CoverOp::Upload(key, InstanceCell)` and `Evict(key)` in the renderer's `CoverInbox`; the renderer applies the queue before it records a frame, and the first upload makes the cover pass (it needs the lit path); each cell has its own buffers and uniforms, so one frame draws many cells; positions are cell-local f32 from the cell's f64 origin, rounded once camera-relative (CON-11);
- the pass: one compute pass of the cull over the drawn cells (REND-008), then one render pass over the scene target and the terrain's depth (load, keep) with an indirect draw per kind per cell; the fragment is `fs_scene` of the instancing shaders: albedo times the sun's and the sky's scene-unit radiance, no tone map; shadows and the atmosphere's ambient are a later row (O5): the sky term is constant;
- counts in `TerrainStats::cover` (cells drawn, cells missing, instances in, indirect draws; zero without the part) and `TerrainRenderer::cover_resident` (cells, instances, GPU bytes, uploads, evictions): recorded, never a gate;
- uploads and builds rank below terrain (BUDG-004, STRM-006): the app feed builds at most `builds_per_plan` cells and `build_ms_per_plan` (8 ms) per plan, all classes in one nearest-first list, the cell's distance measured to its own ground, and draws the cells that are ready; the time of each build is recorded; a still builds them all;
- known limits of X2: the cover's sun is the unattenuated 1/pi (no atmospheric transmittance) and its sky term an Earth-blue constant scaled by the sun's elevation (it reads no look or atmosphere parameter yet); the base colour is a per-kind constant, not the ground's; no embed below the surface is applied (the gap is measured);
- the switch is `--cover on` (or `PLANET_COVER=1`), off by default: without it no part is made and no pass is enabled.
- the base gap (IC5, never a gate): `abs(h_auth - h_drawn)` per class and drawn level on the real LOD path of a still, `h_drawn` the height of the triangle of the node's grid under the instance with each vertex at its morph to the parent band by its distance from the camera (`CoverFeed::base_gap`, `drawn_height_m`; the stitch and cap masks are not applied); a still writes `cover base gap: <class> on level L: N instances, p50, p95, max`; the embed skirts of IC5 (0.10 m grass within 45 m, 0.25 m rock within 120 m) are the references;

#### Scenario: Resident cells in the lit frame
- **WHEN** a lit frame is rendered without the part, with a resident cell the plan does not name, with a plan that names it, and again with that plan
- **THEN** the first two frames are pixel-identical, the third changes the picture and counts one cell, two instances and four indirect draws, and the fourth is pixel-identical to the third

#### Scenario: Stale, missing, evicted and hidden cells
- **WHEN** the plan names a cell with another count, a key that is not resident, an evicted cell, and a cell placed behind the terrain
- **THEN** the first three are counted missing and not drawn, and the picture is the one without the part; the fourth is drawn and every fragment fails the terrain's depth test

#### Scenario: The part's text
- **WHEN** a cover part is written as text and read back
- **THEN** it equals the part, and a plan without the part has no cover line

#### Scenario: The drawn height
- **WHEN** the drawn height is read at an interior vertex with the morph beyond every distance, and with the morph ended before every distance
- **THEN** it is the vertex's own height in the first case and its parent-band height in the second, to 1 mm

