# renderer Specification

## Purpose
The GPU side: it executes a FramePlan and decides nothing about what to draw (CON-03, ADR 0009), with reversed-Z depth (CON-12, ADR 0002), camera-relative tile-local precision with no planet-scale shader values (CON-11, CON-13, ADR 0001), the terrain mesh, vertex-shader morph and persistent terrain renderer (ADRs 0013, 0014, 0016), shader validation, deterministic debug views (CON-18) and adapter selection.

## Requirements

### Requirement: REND-001 FramePlan executor
The renderer SHALL execute a FramePlan and SHALL make no decisions about which nodes, levels, batches, tiles, rectangles or colours to draw; the number of draw calls SHALL equal the number of draws in the plan, and a plan that cannot be executed (a resource for any drawn tile is missing, in any view, rectangle outside the frame, unusable height range or resolution) SHALL be reported, not guessed.

Verify: C
Status: active
Source: CON-03, ADR 0009

#### Scenario: Plan in, pixels out
- **WHEN** a FramePlan listing two tiles is executed
- **THEN** exactly those two rectangles are drawn, the draw-call count is 2, and the GPU frame equals the CPU twin of the executor (exactly for flat views, within 1 grey level for the height view)

#### Scenario: Unexecutable plan
- **WHEN** the plan names a tile whose resource is missing
- **THEN** execution fails with the tile id

#### Scenario: Missing resource in a flat-colour view
- **WHEN** the face or tile-id view is executed with a plan that names a tile for which no resource was supplied
- **THEN** execution fails with the tile id and draws nothing; no placeholder data is substituted

### Requirement: REND-002 Shader validation
Every shipped shader module SHALL pass backend validation on the software adapter in CI.

Verify: B
Status: active
Source: ADR 0004, CON-17

#### Scenario: Invalid shader
- **WHEN** a shader module fails validation
- **THEN** the test fails and prints the shader name and the validation message

### Requirement: REND-003 Reversed-Z depth
Rendering SHALL use reversed-Z with a 32-bit float depth buffer, compare function greater, clear value 0 and an infinite far plane.

Verify: C
Status: active
Source: CON-12, ADR 0002

#### Scenario: Depth view
- **WHEN** the depth debug view of a near and a far object is rendered
- **THEN** the near object has the larger depth value and neither is clipped

### Requirement: REND-004 Precision at the surface
At 1 m camera distance anywhere on the planet, including 6,371 km from the origin, rendering jitter SHALL be below 0.25 px. The vertex transform (float64 camera-relative origin rounded once to f32, plus the f32 tile-local offset, through the f32 view-projection) is evaluated on the CPU in f32 exactly as the shader does and compared with the exact float64 projection; the GPU path is covered by the scripted-view tests.

Verify: A
Status: active
Source: CON-13, ADR 0001

#### Scenario: Sub-pixel motion
- **WHEN** the camera is moved in 0.1 mm steps at 1 m distance from a vertex on the far side of the planet
- **THEN** the f32 projected position stays within 0.25 px of the exact projected position

### Requirement: REND-005 No planet-scale shader values
Geometry shaders (terrain, tile quads, windows) SHALL receive only tile-local or camera-relative quantities and SHALL NOT compute values of planet-radius magnitude: no planet-radius uniform or constant. The atmosphere's shaders (the sky-view and aerial-perspective compute passes, the composite, and the terrain's atmosphere lighting in the fragment stage) are presentation shading (CON-11 v1.4, ADR 0043, ADR 0050 point 6): they MAY hold the body's radius as a value in their uniform block, decided in f64 on the CPU, and form ray quantities by the altitude-relative primitives; they SHALL contain no planet-scale literal or radius-like name, no vertex stage SHALL read that block (the scan asserts it), and their declared bound (ATMO-001, ATMO-010) is tested.

Verify: A
Status: active
Source: CON-11, ADR 0043

#### Scenario: Review rule
- **WHEN** a shader contains a planet-radius constant or a geometry shader a planet-radius uniform
- **THEN** the shader scan test fails and names file and line

### Requirement: REND-006 Deterministic debug views
Debug views SHALL render flat, lighting-independent colours (or a grey, colour or normal-colour ramp of data, optionally with contour lines or distance bands that make the data readable) that compare exactly against goldens of the same adapter. Provided: face, tile-id, level, morph, morph-height, height, normals and depth (terrain), and face, tile-id and height (tile quads); streaming state is added with the streaming change. The one exception to flat, lighting-independent colour is the terrain `relief` view, which exists so that frames stay legible at every altitude: a fixed-sun (wrapped, so the night side keeps a gentle gradient) hillshade of the vertex normals on a height tint, an adaptive metric grid (1 cm to 1,000 km) and height contours (1 m to 10 km), each decade fading out continuously once its lines would be closer than about 6 px, and the contours also once the f32 height changes by less than a few of its own steps between pixels (otherwise a plateau of one height at an integer crossing draws as a wide band). The grid is anchored to the world, not to a tile: for every decade and axis the node carries the fractional part of the tile origin over the spacing (taken in f64, so a fraction and never a planet-radius value), and the shader adds the tile-local offset in cells to it, so neighbouring tiles and LOD splits draw the same lines and the line coordinate stays small; a decade whose pixel is narrower than about 8e-7 cells fades out (fully off below 4e-7) because an f32 fraction cannot place its lines to a fraction of a pixel. The height contours, tint and shading use the vertex height as morphed (the normal is not morphed). The view is deterministic and compares exactly like the others, but it has no goldens (TEST-014: the flight review and a property test cover it).

Verify: C
Status: active
Source: CON-18, report §16

#### Scenario: Re-render
- **WHEN** a debug view is rendered twice on one adapter
- **THEN** the images are identical

#### Scenario: Readable data
- **WHEN** the height view of an aerial camera and the depth view of a ground camera are rendered
- **THEN** the height view contains contour pixels darker than the ramp and the depth view contains distance-band pixels darker than the ramp

#### Scenario: Grid anchored to the world
- **WHEN** two tiles with different origins place a grid line for the same world point
- **THEN** the shader's line coordinate (tile-local offset in cells plus the node's phase) agrees between the tiles and with the f64 world coordinate within 1 mm or 1e-7 cells, whichever is larger (an f32 fraction cannot do better where a cell is 100 km or more), at every decade, computed in f32 the way the shader does, and the phases are fractions in [0, 1)

#### Scenario: Ground resolution of the grid
- **WHEN** a tile near a 1 m camera (a pixel is 1.5 mm), with its origin at planet-radius magnitude, places grid lines for every decade at full strength (a pixel of at least 8e-7 cells)
- **THEN** each line coordinate is within a sixth of a pixel (0.25 mm) of the exact value, and the first scheme (a 1,000 km remainder in metres added in f32) is shown to miss it by tens of pixels

#### Scenario: Thin lines at the ground
- **WHEN** the relief view of the ground-200m and ground-1m cameras is rendered
- **THEN** less than 0.1 % of the terrain pixels are dark pixels at the centre of a 6 by 6 window that is at least 80 % dark (a wide band; thin lines and their crossings do not fill such a window), and the same measure flags a committed image of the pre-fix relief view

#### Scenario: Relief is deterministic
- **WHEN** the relief view of an orbit and a ground camera is rendered twice on one adapter
- **THEN** the images are identical

#### Scenario: Relief keeps structure
- **WHEN** the relief view of an aerial camera is rendered
- **THEN** the terrain pixels show many distinct colours (hillshade, grid and contours), not a few flat ones

### Requirement: REND-007 Adapter selection and logging
The headless harness SHALL select the software adapter for test runs (and the high-performance adapter when asked for performance runs), and SHALL log the chosen adapter's backend, name and type as its first output line; interactive adapter selection becomes a requirement when the editor gets a window (M2).

Verify: C
Status: active
Source: CON-21, report §8

#### Scenario: Test render log
- **WHEN** `planet test-render` runs on the software adapter
- **THEN** its output begins with an `adapter:` line naming backend, name and device type

### Requirement: REND-008 GPU culling differential
GPU-side instance culling and progressive distance thinning SHALL be covered by a differential test against the CPU f32 reference (`REND-011`) on the software adapter. Compaction into compacted visible buffers and `DrawIndexedIndirectArgs` SHALL preserve deterministic ascending input index order per kind without atomic ordering races (`REND-053`), and two independent GPU runs SHALL produce bit-identical pixels.

Verify: B, C
Status: active
Source: CON-03, CON-14, ADR 0009, S-Instancing-1 X1 (O2), `docs/design/instancing-testability.md` (IC3, IC4)

#### Scenario: Differential
- **WHEN** the GPU compute culling and progressive distance thinning pass and the CPU f32 reference run on the same cell-local instances, frustum side planes and distance fade window
- **THEN** outside the stated f32 plane (`1e-4 * (1 + |rel|)`) and thinning-rank (`1e-5`) boundary bands the visible index lists per kind are equal in exact ascending order, indirect counts match, and repeat GPU renders have `max |diff| == 0`

### Requirement: REND-009 Terrain mesh
Each terrain tile SHALL be a regular grid whose vertices are float32 offsets from the tile origin (quantisation at the finest level at most 1 mm), with unit outward normals, a morph target on the parent grid for every vertex (a position and a height), skirts hanging below the border vertices, and border vertices of neighbouring tiles of the same level, also across cube faces, agreeing within float32 rounding of the tile-local offsets in position and having equal normals (computed from a tangent frame that depends only on the vertex direction, not on a tile lattice).

Verify: A
Status: active
Source: CON-11, CON-13, ADR 0001, ADR 0003

#### Scenario: Parent grid
- **WHEN** a tile and its four children are meshed
- **THEN** each child's morph target equals the parent's vertex, edge midpoint or cell-diagonal midpoint it corresponds to, within 5 cm, and each child's coarse height equals the same rule applied to the parent's heights, within 2 mm

#### Scenario: Morphed border height
- **WHEN** a tile's border vertices are fully morphed next to a coarser neighbour
- **THEN** their coarse heights equal the coarser neighbour's own border height, linearly interpolated at that point, within 2 mm

#### Scenario: Seam normals
- **WHEN** every tile of level 2 on every face is meshed next to each of its four neighbours
- **THEN** coincident border vertices have normals that differ by less than 1e-6 degrees, across all twelve cube edges

#### Scenario: Seam
- **WHEN** two neighbouring tiles on different faces are meshed
- **THEN** every border vertex of one has a partner of the other within the rounding tolerance

### Requirement: REND-010 Adaptive camera
The camera controller SHALL move at a speed proportional to the height above the terrain (within configured limits), SHALL support orbit and fly modes, SHALL never come closer to the terrain than a clearance, and SHALL be a deterministic function of its state, input and step.

Verify: A
Status: active
Source: report §10, CON-04

#### Scenario: Dive
- **WHEN** the camera descends towards flat ground
- **THEN** its speed never increases and it stops at the clearance

#### Scenario: Orbit
- **WHEN** the camera orbits at a fixed distance
- **THEN** it keeps looking at the planet centre and the distance stays constant

### Requirement: REND-011 Instance culling reference
The instance path SHALL have a CPU reference that conservatively culls bounding spheres against the four side planes of the view frustum (keeping every sphere that touches the frustum, possibly also spheres near its corners; no near or far plane), produces indirect draw arguments and camera-relative float32 instance positions, and provides a cell-local float32 frustum culling and progressive distance thinning reference (`distance_keep_fraction`, smooth Hermite falloff from `fade_start_m` to `fade_end_m` against deterministic per-instance rank `rank_q` in `[0, 1)`) with stated parity bands (`CULL_PLANE_BAND`, `THIN_RANK_BAND`) that the GPU compute culling pass must match (`REND-008`).

Verify: A
Status: active
Source: CON-03, CON-11, ADR 0013, S-Instancing-1 X1 (O2), `docs/design/instancing-testability.md` (IC3, IC4)

#### Scenario: Frustum
- **WHEN** 5,000 instances are culled against a frustum
- **THEN** exactly the spheres whose centre is not farther outside a side plane than their radius are kept, in ascending order, and the indirect instance count equals their number

#### Scenario: Progressive distance thinning across a cell boundary
- **WHEN** two neighbouring cells with uniform deterministic instance placement thin at 100 %, 50 % and 10 % keep fractions
- **THEN** kept density is monotone with distance and agrees across the shared cell border within sampling tolerance with zero seam jump

### Requirement: REND-012 Render graph
Rendering SHALL be described by a render graph whose passes declare reads, writes and side effects; compiling it SHALL reject a read without an earlier producer, drop passes whose outputs are unused, and compute transient lifetimes and alias groups of equal memory class.

Verify: A
Status: active
Source: report §8, ADR 0013

#### Scenario: Unused pass
- **WHEN** a pass writes a resource nobody reads and has no side effect
- **THEN** it is culled from the compiled order

#### Scenario: Missing producer
- **WHEN** a pass reads a resource that no earlier pass writes and that is not external
- **THEN** compiling fails naming the pass and the resource

### Requirement: REND-013 Persistent terrain renderer
The terrain renderer SHALL create its pipeline, uniform buffers and render targets once, keep tiles in pooled fixed-size slots of a few large storage-buffer blocks (allocated on first use or by the warm-up of REND-017, no buffer per tile), upload each tile's slot (GEN-025) once per mesh key (a mesh with a different key takes a new slot and the old one is released), draw a frame by writing only the per-frame uniforms and recording the draws, report CPU and wall time per frame and GPU time from timestamp queries when the device supports them, and produce exactly the image of the one-shot executor. Where a tile sits (the renderer's own free list or a placement chosen by the residency manager) SHALL NOT change the image. The bytes it allocates SHALL equal the pure model of the pool configuration (STRM-006) and a full pool SHALL refuse an upload with the tile id.

Verify: C
Status: active
Source: CON-20, CON-21, ADR 0013, ADR 0033 point 3

#### Scenario: Reuse
- **WHEN** the same tiles are drawn in several frames and views
- **THEN** no tile data is uploaded after the first upload and every frame equals the one-shot result

#### Scenario: Missing tile
- **WHEN** a plan names a tile that was not uploaded
- **THEN** rendering fails with the tile id

#### Scenario: Changed mesh
- **WHEN** a mesh with the same tile id but a different key (other seed) is uploaded
- **THEN** the resident buffer is replaced and the next frame equals the one-shot render of the new mesh

#### Scenario: Stale mesh
- **WHEN** a plan expects a mesh key that differs from the resident buffer's key (the seed changed and the mesh was not re-uploaded)
- **THEN** rendering fails with the tile id and both keys instead of drawing the stale buffer

#### Scenario: Placement
- **WHEN** the same tiles are placed by the renderer's free list, scattered over blocks by the caller, or by the residency manager's slots across evictions
- **THEN** every frame equals the one-shot result

#### Scenario: Full pool
- **WHEN** every slot is in use or still in flight and another tile is uploaded
- **THEN** the upload fails with the tile id, and succeeds into the freed slot once a frame has retired it

### Requirement: REND-014 Vertex-shader morph
The terrain vertex shader SHALL morph each vertex from its own position towards its parent-grid position, and its height towards the parent-grid height, by the factor `clamp((d - start) / (end - start), 0, 1)`, where `d` is the camera distance to the vertex's own position and `start`, `end` are the node's morph interval from the plan; the shader SHALL read no other morph input. The CPU twin is checked on the reference renderer's copy of the shader (REND-031: the same WGSL head and tail as the compact shader, with the vertex stage reading a vertex buffer); the compact vertex stage's morph is checked against the reference by the differential of REND-016 with every vertex morphed to the parent grid. The `morph-height` debug view SHALL show the morphed height minus the vertex's own height over the plan's height range as the delta window.

Verify: B
Status: active
Source: CON-11, ADR 0014, ADR 0016

#### Scenario: GPU against CPU twin
- **WHEN** the morph debug view of a scripted view is rendered on the software adapter
- **THEN** at every visible interior vertex the red channel equals the f64 CPU value of the formula within the steepest neighbour step plus 2/255, and the worst error stays below 0.05

#### Scenario: Height against CPU twin
- **WHEN** the morph-height debug view of the 2,000 km and 200 km views is rendered on the software adapter with the plan's height range set to plus and minus the median nonzero height morph delta
- **THEN** at visible interior vertices whose pixel centre is within 0.15 px, the grey value equals the CPU value (morph factor times the vertex's coarse-minus-own height, as a fraction of the window) within the derived neighbour bound (interpolation share scaled by 5, because adjacent vertices alternate between morphed and not) plus 2/255, the worst error stays below a quarter of the window, at least 60 compared vertices show a morph, and a shader that leaves the height unmorphed fails

### Requirement: REND-015 Indirect multi-draw
The terrain renderer SHALL be able to submit a plan's draws as indirect multi-draws built from the plan on the CPU: one `DrawIndexedIndirect` record per planned node (`first_instance` = the node's index, `base_vertex` 0, because a compact tile has no vertex buffer and the vertex stage pulls from the block (ADR 0054), `instance_count` 1, the index count of the tile grid), grouped by class and block, REND-089's order within each, one `multi_draw_indexed_indirect` per run of one class and block, with the per-node records in a storage buffer the shader indexes with the instance index. The per-draw loop SHALL remain, selectable (`--draw per-draw|indirect`), as the fallback where the adapter lacks `INDIRECT_FIRST_INSTANCE` or indirect execution, and as the reference: both paths SHALL draw identical images for the same plan. The records SHALL come from the plan and the slots alone (no GPU-side culling or decisions, CON-03); per-frame globals, node records and argument records SHALL live in a ring so a frame in flight is never overwritten (STRM-016); shaders SHALL read only camera-relative and tile-local values (REND-005). The bytes written per frame for node and argument records SHALL be reported (TEST-011).

Verify: A, C
Status: active
Source: CON-03, CON-11, ADR 0033, M4 item 7 (review item C), REND-080, REND-089

#### Scenario: Records equal the plan
- **WHEN** the draw list of a standard view's plan is built from the slots of its tiles
- **THEN** there is one record per node, grouped by class and block in REND-089's order, `first_instance` equals the node index, `base_vertex` is 0, the runs cover the records, and the bytes per frame (224 B node record, the 192 B of origin, colour, morph interval and grid phases, the 16 B up vector of ADR 0039 and the 16 B break-up anchor of REND-080, plus 20 B argument record per node) stay within nodes x 244 B (the pin moved from 212 and 228 with the record) for each of the ten views (a declared addition to the pinned counts)

#### Scenario: Identical images
- **WHEN** the ten scripted views are rendered in the level and relief views, with the tiles placed by the free list and scattered over blocks, once per-draw and once indirect, on the software adapter and on the discrete GPU
- **THEN** the images are identical and the renderer reports the same draws, triangles and node-record bytes, one argument record per node, and one multi-draw per run (more than one where the nodes sit in several buffers)

#### Scenario: Unsupported adapter
- **WHEN** indirect mode is requested on an adapter without the feature
- **THEN** the renderer keeps the per-draw loop and reports the mode in effect

#### Scenario: Frames in flight
- **WHEN** more frames than the ring is deep are submitted without waiting, alternating two plans
- **THEN** the last frame shows its own plan, and `--stream` and `--pipelined` runs on either path settle on the same image

### Requirement: REND-089 The plan draws its terrain nodes nearest first
The plan builder SHALL list a plan's terrain nodes nearest first by the distance from the camera to the node's height-bounds volume (the selection's distance, LOD-008), equal distances by TileId ascending. The nodes a frame draws for the cover of STRM-016 SHALL be ordered by the same key from its cached bounds. The pass SHALL draw this order within each class and block (REND-015). Where no two nodes give a pixel the same depth, the order SHALL change no pixel, only which fragments early depth rejects. The selection's order (LOD-001) and the streaming wants (STRM-017) keep the tile order. Ordering 4,096 nodes SHALL take at most 0.25 ms (median).

Verify: B, C
Status: active
Source: SPIKE-162 (S-GroundTex-4 E2; decision: promote, owner 2026-12-10), CON-03, REND-015, STRM-016, LOD-008
Detail:
- why: in tile order a face's coarse levels draw before its fine ones (back to front), so the fragment stage ran 1.33 to 2.53 times a covered pixel at the 13 baseline poses; nearest first it runs 1.01 to 1.03 times (SPIKE-162);
- the key is the plan's own (the selection's distance to the volume), so a cover of a fully resident R is the plan node for node and in the same order (STRM-016);
- a tile the cover's cached bounds lack is ordered by the distance to the sphere of its level's radius bound around its origin (`cover_order_key`);
- the order is total and deterministic: equal distances (a camera inside several volumes gives 0) by TileId ascending; a tile is in a plan once;
- where it runs: the plan builder sorts on the plan worker (STRM-016); a cover or stale frame sorts the nodes it draws on the frame thread (an exact frame keeps its plan's order);
- equal depths: under the reversed-Z `Greater` test the first fragment at a depth wins, so two nodes giving a pixel the same depth could draw differently in another order; TEST-230's tied count finds them: 0 to 1 pixels per scripted view on WARP and lavapipe, on node edges; lavapipe's colour there depends on the order;
- the pass groups its draws by class (the whole nodes, then the cut nodes, STRM-016's two pipelines) and by block (the blocks in the order of their first node), in this order within each group, so a view spread over several blocks keeps one multi-draw per block and class (REND-015); both draw modes draw in the grouped order;
- measured on the scripted views (TEST-230): nearest first, grouped, shades 1.004 to 1.082 fragments a covered pixel on pools of 3 to 576 slots a block, with the runs of the tile order (1 to 4 runs at 128 and 576 slots; without the grouping the nearest-first order split 2 runs into up to 191).

#### Scenario: Nearest first
- **WHEN** a plan is built for a camera over terrain whose tiles overlap on screen
- **THEN** its nodes are in non-decreasing order of the distance to their volumes, equal distances by TileId ascending

#### Scenario: The picture is the tile order's
- **WHEN** a plan and the same plan re-ordered by tile are drawn
- **THEN** the two frames are equal byte for byte and rasterize the same fragments, and the plan shades no more fragments than the re-ordered one

#### Scenario: Cover
- **WHEN** every tile of R is resident
- **THEN** the cover lists the plan's nodes in the plan's order

### Requirement: REND-016 Compact tile rendering
The terrain renderer SHALL hold every drawn tile, levels 3 and finer (the render floor, LOD-011), in the compact format (GEN-019), the only tile format, in pooled slots of storage-buffer blocks and draw them with a vertex stage that places each vertex from the texels of its tile and of the neighbours the morph needs (the exact morph target). A block of the main pool SHALL be one storage buffer of at most 128 MiB (`block_slots x slot_bytes`: 12,237 slots of 10,968 bytes at cells 32, allocated on first use or by the warm-up of REND-017), its slots following one another and the texels row-major in the slot (the slot of GEN-025: a 128-byte header, the 324-byte climate block, the driver block, the channel block and wide texels, a 32-bit height step count and two 15-bit octahedral normal components; `MESH_VERSION` 11); the vertex stage SHALL read the slot's header and the texel `j x (cells + 1) + i` at the offsets of GEN-025 from the block bound for the run and decode the height as `hr_min + f32(q) * hr_step` and the normal by `extractBits`, and the fragment stage the slot's climate block (GEN-021) and driver block; there is no separate record buffer; a draw SHALL name its block by being in a run of that block (consecutive nodes in one block form one run, in the plan's order) and its slot through a per-frame 16-byte tile reference (the slot's first word in its block, the atlas, rain, material words) indexed by the instance index (`first_instance` = the node index). The per-draw loop SHALL remain the reference: both submission paths SHALL draw identical images for the same plan whatever the slots, and the image SHALL equal the reference renderer's (REND-031: the same plan drawn from the CPU meshes) within the model tolerance of the compact tile (position model error, 15-bit normals): in the level view at most 0.05 % of the pixels differ by more than 12 levels, in the relief and normals views at most 0.2 %, and on the steep stress field at most 1 %. With every vertex morphed to the parent grid the images SHALL still agree, so a wrong morph target in the shader fails. A tile below the render floor (a compact tile of level 2 or coarser) or a slot outside the pool SHALL be refused, not written. There is no fallback form: a tile whose relief the wide texel cannot hold is a generator concern (GEN-019), never drawn in another format. The product paths (`test-render` single views, `--stream`, `--pipelined`, `--flight`, `--perf`, the repro replay) SHALL build and draw the compact format only (there is no `--tile-format`); a flight SHALL equal the reference renderer's frames of the same plans within 0.1 % of the pixels over 12 levels. Shaders SHALL read only camera-relative and tile-local values (REND-005 scans the compact shader for every tile size). The allocation SHALL equal the pure model of the pool configuration: compact blocks (buffer bytes), index buffer, and node records, and the mid and high shares SHALL hold 15 and 23 blocks (183,555 and 281,451 slots at cells 32, STRM-006). The known-answer pixel hashes of the buffer path (the ten scripted views in every debug view, persistent renderers per slot and batched, the lit frame with the atmosphere, the lit water frames) SHALL be re-recorded for the wide texel under `MESH_VERSION` 11 on WARP and on the discrete GPU, each change through `golden-review` as rounding noise (ADR 0017), and the pixels SHALL equal them.

The node record's level lane SHALL carry, 256 times, the edge masks of the draw (ADR 0074: `stitch` in the low four bits, `fine` above them; 0 for a node with none, so its record and its pixels are what they were). The vertex stage SHALL morph a vertex on a stitched edge fully to the parent grid and one on a fine edge not at all, whatever its distance, the skirt vertices following the edge vertex they hang from (the vertex's grid coordinates `i` and `j`: east `i = cells`, west `i = 0`, north `j = cells`, south `j = 0`); the stale-tile overlay reads the state from the lane modulo 256. The test-only reference renderer, which morphs by the vertices of a CPU mesh, SHALL refuse a masked node (`ExecError::MaskedNode`).

Verify: A, C
Status: active
Source: ADR 0033 points 3-5, ADR 0054, SPIKE-06, CON-03, CON-11, GEN-019, GEN-021, REND-015, GEN-025, ADR 0062

#### Scenario: Images against the vertex path
- **WHEN** the ten scripted views are rendered in the level, relief and normals views from compact tiles and by the reference renderer from the meshes, on the software adapter (cells 16), and three views at cells 32 including the 1 m ground camera
- **THEN** the pixels that differ by more than 12 levels stay within the stated fractions, and compact tiles were drawn

#### Scenario: Slot reads and binding
- **WHEN** the terrain shaders, the shadow passes and the block bind groups are scanned, and the strides at cells 16, 32 and 64 are computed
- **THEN** every stride is a multiple of 4 and not necessarily of 16, every read of a slot is a `u32` word with no vector or struct view or member access, each block is bound whole with no binding or dynamic offset starting at a slot boundary, and a layout that breaks one of these pads the slot to a multiple of 16

#### Scenario: Default path and flight
- **WHEN** the scripted flight is rendered by the product path and, from the same plans, by the reference renderer
- **THEN** every frame differs in at most 0.1 % of its pixels by more than 12 levels; the golden views drawn from compact tiles agree with their goldens within rounding on the adapters that have them

#### Scenario: Morph target
- **WHEN** every node's morph interval is forced so each vertex is drawn at its parent-grid position and height, on the steep field, in the relief and morph-height views
- **THEN** the compact and reference images agree within the steep tolerance (the morph-height view shows variation, and a shader that morphs the height to the wrong target fails)

#### Scenario: Both submission paths, any placement
- **WHEN** a plan is drawn per-draw and indirect with the tiles placed by the free list and scattered over blocks
- **THEN** all four images are identical, and the scattered indirect path needs more than one multi-draw

#### Scenario: Fallback and coarse tiles beside compact tiles
- **WHEN** the steep stress field is planned with the finest level declared at 9 so finest tiles exceed 65.535 m of relief
- **THEN** every drawn tile is compact with the wide texel, none of level 0-2 is drawn, and the image equals the reference renderer's within the steep tolerance

#### Scenario: Pools and the share
- **WHEN** the tier pools are configured for cells 32 (and a real block of 128 MiB is drawn from, with tiles in its last slots)
- **THEN** the mid share holds 15 blocks (183,555 slots) and the high share 23 (281,451), the model's allocation stays under the share with the fixed items inside their reserve, a renderer's allocation equals the model for its live blocks, and no tile size overflows the reserve with records (the record is in the slot)

#### Scenario: The buffer path draws the recorded pixels
- **WHEN** the ten scripted views are drawn in all nine debug views from compact tiles (one-shot), persistent renderers draw four views per slot and batched, and the lit frame with the atmosphere and the lit water frames are drawn
- **THEN** the hash of the pixels equals the hash recorded for the wide texel under `MESH_VERSION` 11 for the adapter's driver (WARP, the discrete GPU), and a driver without a recorded hash prints its hash

#### Scenario: One slot, one write
- **WHEN** a tile is written to a block and the block is read back
- **THEN** the slot's bytes at its start equal the CPU tile's slot (GEN-025) from one `write_buffer` range, no record buffer exists, and the shader's header, climate and driver reads equal the CPU mirror's

### Requirement: REND-017 No one-time initialisation inside a measured frame
The terrain renderer SHALL be able to do the one-time work of its first frames before the first frame (`warm_up`): create the first block of the pool (the storage buffer of block 0 with its bind group), grow the per-frame ring to a count above the node count of the standard scenes' plans (2048 nodes, within the share's node-record bytes), and submit one throwaway frame, polled to completion, that is representative of the measured frames: it records from every set of the per-frame ring, draws a zeroed tile through every pipeline of the tile format in the active draw mode (the indirect path as a multi-draw with a count above one), and runs the timestamp pass with its resolve and readback where the adapter supports timestamps, so that the lazy first-use work of the driver and of wgpu (pipeline state, resource initialisation) is done outside any measured frame. The throwaway frame SHALL make no tile resident, SHALL NOT count as a frame (the frame clock of the slot retirement and the frames in flight do not move) and SHALL NOT change any image. The bytes it allocates SHALL equal the pure model of the pool configuration with one block live (STRM-006); every other block and ring growth stays on demand and the share stays a ceiling. The renderer SHALL count the long-lived GPU objects it creates (pipelines, pool allocations, ring builds); after `warm_up`, a script whose first frames fit the warmed block and ring SHALL create none in frames 0 and 1. The renderer SHALL also count the parts of itself a submission has used (ring sets, pipelines, timestamp passes, draw modes, lit variants); after `warm_up` these SHALL be the maximum a scene's frames reach, and frames 0 to 3 (untimed and timed) SHALL use no part for the first time. `enable_lit` and `enable_atmosphere` are not part of `warm_up`: `warm_up_lit` SHALL enable the lit path and, for a plan with an atmosphere, the atmosphere, and draw that plan (no node) once for every set of the ring, each polled to completion, after which lit frames with tiles, adaptive and with the atmosphere, SHALL use no part for the first time and create no long-lived object; the lit variants recorded (a lit frame, a lit frame with the atmosphere) are counted. The pipelined loop, the streaming perf scenes and the viewer window SHALL warm the renderer in their setup, outside the timed loop; frame 0 stays in the measured frames (ADR 0032, TEST-018) and records like the frames after it.

Verify: C
Status: active
Source: ADR 0032, REND-013, REND-016, TEST-018, STRM-006, perf windows 1 and 2 (F4, F9), owner 2026-10-17 (item 5b)

#### Scenario: Nothing is created in the first frames
- **WHEN** a renderer, per-draw and indirect, is warmed and then uploads a plan's tiles and submit frames 0, 1 and 2
- **THEN** the pipeline, pool-allocation and ring-build counters and the live blocks are the warm-up's, none became resident during the warm-up, and a renderer that was not warmed allocates in the same frames

#### Scenario: Allocation equals the model
- **WHEN** a renderer is warmed
- **THEN** one block is live, and `pool_allocated_bytes` equals `allocated_bytes_with(1)` with the node records at their allocated size, under the share

#### Scenario: Same image
- **WHEN** the same plan is rendered by a warmed and by a cold renderer
- **THEN** the pixels are identical

#### Scenario: Lit warm-up
- **WHEN** a warmed renderer is given `warm_up_lit` with an atmosphere plan and then draws four lit frames with tiles, untimed and timed
- **THEN** the lit and atmosphere variants are both counted after the warm-up, the other counters and the long-lived lit objects do not change in the four frames, and no tile became resident during the warm-up

#### Scenario: Nothing is first-used by a measured frame
- **WHEN** a renderer, per-draw and indirect, is warmed, then submits frames 0 to 3 alternating untimed and timed
- **THEN** the warm-up used every ring set, every pipeline of the format, the timed pass where supported and the active draw mode in one waited submission, frames 0 to 3 change none of those counts, and a cold renderer reaches every ring set only through its first two frames

### Requirement: REND-018 Batched tile writes
The terrain renderer SHALL write a frame's tiles to the pools in batches: `TerrainRenderer::upload_tiles_at` places the frame's tiles in the order given (the upload order of STRM-006), each exactly as `upload_tile_at` does (the manager's slot, the same checks, errors and bookkeeping), and issues the data writes of the compact tiles after the last one, sorted by slot, with one `write_buffer` per run of adjacent slots of one block for the slots (the run's slots concatenated into one contiguous range of the block: header, climate block and texels, GEN-025); a slot written twice in a batch SHALL hold the last tile. The calls a batch makes for compact tiles SHALL be exactly the number of those runs (slot runs), so at most the per-slot path's one per tile for any slots, and for adjacent slots of one block one run. The reference path (`UploadMode::PerSlot`: `--upload per-slot`, one `write_buffer` call per compact tile) SHALL stay selectable, the default being batched, and the pool contents (every block, read back), the images and the bookkeeping SHALL be identical in both modes. The renderer SHALL count the queue calls (`write_calls`) and the bytes handed to them (`staging_bytes`) of its tile writes; the managed loop SHALL hand the frame's tiles to its sink as one batch (`TileSink::upload_batch`, whose default is the loop over `upload_at`, one call per tile, so a sink that does not batch keeps working), in the upload order, and report the sink's calls in the frame's counts (`upload_calls`, TEST-012). The tile bytes of the 1 MiB cap (STRM-006) and the placement of the manager SHALL NOT change. The compact blocks carry `COPY_SRC` so that tests can read the pools back (`read_compact_pools`; no change to the allocated bytes). The conversion of a tile to bytes (texels) SHALL NOT go through a byte-wise iterator (about eight times the CPU of copying the same bytes in slices). The staging of a batch SHALL NOT allocate per frame once the buffers have grown to the largest batch: the converted texels, the lists of writes, their sort orders, the rectangle of a run live in buffers the renderer keeps and clears between batches (`TerrainRenderer::batch_scratch_capacity` stays constant over frames of the same or a smaller size), because the frame thread shares the heap with the generation threads and the time of an allocation there varies with their load. The managed loop SHALL keep its list of waiting tiles and its batch between frames, SHALL rebuild the draw class of the upload ranking (the draw tiles with their ancestors and plan priorities) only when the draw wants changed and the prefetch closure only when the prefetch wants changed (`ManagedLoop::ranking_rebuilds`), and SHALL rank the residency class by looking the tile up in R, which is closed under parents, never by building a set over R (R is sorted and closed under parents, `ResidencySet::is_sorted_and_closed`, which the loop checks in debug builds; it costs the size of R, about 11,000 tiles at the ground), so that a frame whose wants stayed builds no set over them whatever it uploads, and the draw walk SHALL stop at an ancestor already holding a priority at most the walked tile's (the sets equal those of the full walk), so that the ranking costs the draw set's size and not its size times the depth.

Verify: A, C
Status: active
Source: CON-20, CON-21, STRM-006, REND-013, REND-016, ADR 0033 point 9, ADR 0054, TEST-018, perf window 1 (F5), GEN-025, ADR 0062

#### Scenario: Calls follow runs
- **WHEN** a frame writes 1, 10 and 118 compact tiles into adjacent slots, from the middle of a row, every third slot, and in a shuffled order
- **THEN** the batched path makes the number of runs of adjacent slots in calls (118 adjacent tiles over blocks of 64 slots: 2 runs, 2 calls against 118 per slot; inside one product block, 1 call), never more than the per-slot path, and the same staging bytes

#### Scenario: Same pools and images
- **WHEN** the same tiles are placed per slot and batched, including a slot written twice in one batch and the ten standard views
- **THEN** every block read back equal, the images are identical, and a batch that fails writes the tiles placed before the error

#### Scenario: The loop hands over one batch
- **WHEN** the managed loop runs the ground fill with caps of 1, 10 and 118 tiles
- **THEN** a frame that writes calls `upload_batch` once with its tiles in the order the per-slot path wrote them, in the same slots, with the same counts and bytes, `upload_calls` is the sink's calls (one per tile for a sink that does not batch, the runs of adjacent slots for one that does), and a frame that writes nothing makes no call

#### Scenario: Pipelined loop on the renderer
- **WHEN** the pipelined loop runs the cold start and a jump with `--upload per-slot` and `--upload batched` on the software adapter
- **THEN** the settled frames are identical and the batched log's `upload_calls` per uploaded tile is lower

#### Scenario: Staging buffers are reused
- **WHEN** frames of 118, 10, 20 and 100 compact tiles in moving, reversed and shuffled slots are placed one after another on one renderer
- **THEN** the capacity of its staging buffers is zero before the first batch, equal from the second frame on, and the pools read back equal those of the per-slot path that wrote the same frames

#### Scenario: Ranking sets follow the wants
- **WHEN** the managed loop uploads a fill of hundreds of tiles at two a frame with a camera that stays
- **THEN** no frame whose draw wants equal the previous frame's rebuilds the draw class, no frame whose prefetch wants stayed rebuilds the prefetch closure, and the draw class built with the early-stopping walks equals that of the definition for ascending, shuffled and tied priorities

### Requirement: REND-019 Lit frame graph
The lit path SHALL be declared as a render graph in `render::graph` (`lit_frame_graph`, a function of the frame size and the exposure mode) with the passes `terrain` (writes the scene target `hdr` and `depth`), `exposure-histogram` (reads `hdr`), `exposure-adapt` (reads the histogram only under adaptive exposure; writes the persistent exposure state) and `tonemap` (reads `hdr` and the exposure state; writes the presentable target; a side effect). Compiling it SHALL order the passes, cull the histogram pass under fixed exposure, compute lifetimes and alias groups, and reject a read without a producer (REND-012). The executor SHALL record passes in the compiled order and SHALL compile again only when the frame shape (size or exposure mode) changes, not every frame.

Verify: A
Status: active
Source: ADR 0042 points 1 and 2, ADR 0013, REND-012, CON-03

#### Scenario: Adaptive frame
- **WHEN** the adaptive lit frame is compiled
- **THEN** the order is terrain, exposure-histogram, exposure-adapt, tonemap and nothing is culled

#### Scenario: Fixed exposure
- **WHEN** the fixed-exposure lit frame is compiled
- **THEN** the histogram pass is culled by the compile and the order is terrain, exposure-adapt, tonemap

#### Scenario: Recompile on a shape change only
- **WHEN** three frames of one shape, a frame of another exposure mode and three more of it are executed
- **THEN** the graph is compiled twice

### Requirement: REND-020 Frame-target share
The bytes of the frame targets that the compiled frame graph allocates (transient resources unaliased, plus persistent ones such as the exposure history), besides terrain's pools and the presentable target, SHALL NOT exceed `40 B x pixels + 32 MiB` of the internal resolution (`frame_target_share_bytes`; ADR 0048, an amendment to ADR 0033's remainder). The count SHALL come from the compiled graph (`CompiledGraph::frame_target_bytes`), and the bytes the renderer allocates for the lit path SHALL equal it. A frame that grows beyond the share SHALL fail the test with the byte counts.

Verify: A
Status: active
Source: ADR 0042 point 5, ADR 0033, ADR 0048, CON-20

#### Scenario: 1440p numbers
- **WHEN** the adaptive lit frame at 2560x1440 is compiled
- **THEN** the scene target is 29,491,200 B, the depth target 14,745,600 B, the histogram 256 B, the exposure history 16 B, the total 44,237,072 B and it is within the share of 181,010,432 B

#### Scenario: A frame that outgrows the share
- **WHEN** a frame declares eight further HDR-sized targets
- **THEN** its count exceeds the share

#### Scenario: Allocation equals the graph
- **WHEN** the lit path is enabled on a renderer
- **THEN** the bytes it holds for the scene target, depth, histogram and exposure history equal the compiled graph's frame-target bytes

### Requirement: REND-021 Exposure and tone-mapping maths
`frame::look` SHALL hold, in f64 with `libm`, the formulas the lit path's shaders implement: the exposure scale `1 / (1.2 x 2^EV100)`, the pixel EV `log2(8 L)`, the pre-exposure factor from scene units (one unit is the look's `units.solar_illuminance_lux`, 126,600 cd/m2 at the Earth default, LOOK-003), the 64-bin histogram over the look's axis (EV -10 to +20 at the default; pixels without light not counted, out-of-range pixels in the end bins), the mean EV of the band between the look's fractions (40 % and 90 % at the default) of the counted pixels, the target clamped to the EV100 range (held when nothing is counted), the adaptation step (linear in EV, at most `speed_up x dt` up and `speed_down x dt` down, snapping on a reset), the ACES filmic fit (Narkowicz 2015), the sRGB transfer function and the 8-bit tone-mapped pixel. The look's values come from the look file (LOOK-001) and the functions that take none are the Earth default. Class: presentation data (ADR 0035); the pre-exposure factor is decided in f64 and rounded once to f32 for the shader.

Verify: A
Status: active
Source: ADR 0038 points 1-4, ADR 0048 points 2-4, ADR 0042 point 6, ADR 0035, CON-03, CON-14

#### Scenario: Known answers
- **WHEN** the units, bins, band means, clamps, adaptation steps, ACES and sRGB are evaluated on hand-worked inputs
- **THEN** each equals its worked answer (EV 0 exposure 1/1.2, L = 1 is EV 3, ACES(1) = 2.54/3.16, sRGB(0.5) = 0.735357)

#### Scenario: Adaptation
- **WHEN** the EV is 10, the target 16 and dt 0.5 s with the default speeds, and the target 2 for the other direction
- **THEN** the EV becomes 11.5 and 9.5, a close target is reached without overshoot, no time means no change and a reset snaps

### Requirement: REND-022 Exposure histogram and adaptation on the GPU
The exposure histogram pass SHALL count the scene target's pixels into the 64 bins of REND-021 and the adaptation pass SHALL compute the band mean, the clamped target and the adapted EV from the histogram, with `dt`, the speeds, the clamps, the histogram axis and band, the mode and the pre-exposure taken from the plan (no wall clock, no readback; the axis and band are the look's, LOOK-006). Class: presentation data. Bound: the GPU histogram equals `look::histogram_of` bin for bin on pixels away from bin edges (on a terrain frame at most 0.5 % of the counts may sit in a neighbouring bin, the total is exact); the adapted and target EV equal the CPU step within 1e-4 EV; the same plan sequence gives the same exposure bit for bit; fixed exposure ignores the scene and the history. The adaptation sums bin counts in f32, exact below 2^24 counted pixels (4K is 8.3 million); larger internal resolutions need an integer running sum first. A plan with non-finite or negative time, a reversed range, negative speeds or a non-unit sun is refused with the value named (REND-024).

Verify: B
Status: active
Source: ADR 0038 points 2 and 4, ADR 0048 point 4, ADR 0042 point 6, CON-04

#### Scenario: Histogram against the reference
- **WHEN** an image of pixels at bin centres, black pixels and out-of-range pixels is written to the scene target and the adaptive frame runs
- **THEN** every bin equals the CPU reference and a second frame gives the same counts

#### Scenario: Adaptation sequence
- **WHEN** scenes of EV 8, 14, 14, 3, 3, 25, 25 and black follow each other with different dt
- **THEN** the GPU EV and target match the CPU chain frame by frame and never pass the range maximum

#### Scenario: Fixed exposure
- **WHEN** a fixed-exposure frame runs on a dark and on a bright scene
- **THEN** the EV and the target are the fixed EV and the factor is 1

### Requirement: REND-023 Tone map
The tone-map pass SHALL read the scene target and the exposure state, expose the value (`written x 2^(pre - ev)`), apply the ACES filmic fit and the sRGB transfer function in the shader, and write an `Rgba8Unorm` target (not an sRGB format), so the window and the goldens encode identically. A false-colour mode SHALL show the exposed luminance in whole-stop bands (`look::EV_BAND_COLORS`) as the tone map's debug view (CON-18). Class: presentation data. Bound: within 1/255 per channel of `look::tonemap_pixel` on a ramp image at several exposures and through the adaptive exposure the GPU reports; band colours exact.

Verify: B
Status: active
Source: ADR 0038 points 3-5, CON-18

#### Scenario: Ramp
- **WHEN** a log ramp from 1e-3 to 50 is tone mapped at EV 10 and EV 13.5
- **THEN** every channel is within 1/255 of the f64 reference

#### Scenario: Exposure difference
- **WHEN** the adaptive exposure lands on an EV other than the pre-exposure
- **THEN** the image equals the reference at `2^(pre - ev)` times the written values

#### Scenario: EV bands
- **WHEN** greys at the middle of each band, a clipped value and black are shown in the false-colour mode
- **THEN** each shows its band colour, the clipped value band 0 and black stays black

### Requirement: REND-024 Lit plan
The `FramePlan` (`TerrainPlan`) SHALL carry the lit path's decisions in an optional `LitPlan`: the exposure mode (fixed with its EV100, or adaptive with its range, speeds and the CPU-chosen pre-exposure EV100), `dt` in seconds from the injected clock, the sun direction, a reset flag, the tone-map mode, the look's scene-unit scale and histogram axis and band (LOOK-003), and the base shading's albedo table, water level and debug view (ADR 0039). The sun direction comes from the look's sun (LOOK-001) or from a time of day: `sun_direction(hours, declination)` is the unit vector `(cos d cos l, cos d sin l, sin d)` with `l = -15 degrees (hours - 12)`, in COORD's axes (+z north pole, +x at longitude 0, +y at 90 degrees east), decided in f64 with `libm` and rounded once to f32. Its text form SHALL be exact (floats as bit patterns) and round-trip, a plan without it SHALL keep its text and hash, and a lit plan made with the Earth-default look SHALL keep the text it had before the look file existed (the look's tokens, the albedo table, the water level and the debug view are written, in that order, only when they differ from the default). A plan with it SHALL be refused by a renderer that has not enabled the lit path, with an error naming `enable_lit`.

Verify: A
Status: active
Source: ADR 0042 point 3, ADR 0048 point 3, CON-03, CON-04, CON-19

#### Scenario: Round trip
- **WHEN** a fixed and an adaptive lit plan are written to text and read back
- **THEN** they are equal

#### Scenario: Debug path unchanged
- **WHEN** a plan has no lit part
- **THEN** its text has no `lit` line and equals the text it had before, and a lit plan has exactly one more line

#### Scenario: Not enabled
- **WHEN** a lit plan is rendered by a renderer without the lit path
- **THEN** the render fails with an error that names `enable_lit`

#### Scenario: Sun from a time of day
- **WHEN** the sun is taken at 12:00, 18:00, 6:00 and 0:00 at declination 0, at declination 90, and at assorted times and declinations
- **THEN** it is +x, -y, +y and -x, +z, a unit vector each time, and a time 24 hours later gives the same direction

### Requirement: REND-025 Lit terrain radiance
The terrain fragment stage of the lit path SHALL compute radiance in units of the sun's illuminance as Lambert diffuse `albedo x max(n . sun, 0) / pi` of the normalised shading normal under the plan's sun direction (ADR 0039 point 4: no ambient, no terrain shadows, no specular; the sky's light comes with ADR 0040), where the albedo is `AlbedoParams::albedo` of the climate at the fragment, the cosine of the slope (the angle between the normal and up) and the height above the plan's water level W (ADR 0039 point 3, LOOK-001's `albedo` table): ground from the climate (desert, grass, forest, tundra), bare rock on steep ground, snow by temperature and slope, a beach band above W and the seabed below it. It SHALL multiply by the plan's pre-exposure factor and clamp each channel to [0, 60000] (ADR 0038 point 1). Debug views (CON-18) of the plan SHALL show the albedo alone, the lighting alone (a white surface), the temperature and the precipitation (false colours, written as if lit by a sun facing the surface). Class: presentation data (ADR 0035). Bound: per channel `|GPU - f64 reference| <= max(2e-4 |v|, 2e-5 x factor)` on probe inputs that include unnormalised normals, climates over the whole range, heights above and far below the water, grazing and back-facing suns, two albedo tables and pre-exposures that reach the clamp (the reference sees the f32 inputs and the f32 table the shader receives).

Verify: B
Status: active
Source: ADR 0038 point 1, ADR 0039 points 1, 3 and 4, ADR 0035, ADR 0043, CON-11, CON-18

#### Scenario: Probe set
- **WHEN** 970 probe inputs in all five views are evaluated by the shader's own function (`shade_lit`) and by `look::shading::terrain_radiance` with `look::written_value`
- **THEN** every channel is within the bound, and the set covers clamped, dark and lit results and every view

#### Scenario: Known answers
- **WHEN** a flat warm dry surface, a humid one, a wet one, a steep one, a cold flat one, a cold steep one, a shore and a seabed are evaluated, and a surface faces the sun, faces away or is tilted by 60 degrees
- **THEN** the albedo is exactly the desert, grass, forest, rock, snow, rock, beach and seabed colour, halfway through a transition it is halfway between the two colours, and the radiance is albedo/pi, zero and half

### Requirement: REND-026 Lit terrain frame
A plan with a `LitPlan` SHALL be drawn into the `Rgba16Float` scene target with the same geometry and the same reversed-Z `Depth32Float` test as the debug path (the same pixels covered), every written value finite and within [0, 60000], and tone mapped into the renderer's colour target; the debug path of the same renderer SHALL stay byte-identical, before and after lit frames and compared with a renderer that never enabled the lit path. A lit frame at a fixed exposure SHALL be a pure function of its plan; the sun and the exposure SHALL come from the plan. Lit frames of the orbit, aerial and ground views, the EV-band view and the base shading's debug views (temperature, precipitation, albedo and lighting) SHALL match the adapter's goldens (class lit; TEST-022, TEST-036). After `enable_lit` no frame SHALL create a pipeline, target or ring.

Verify: C
Status: active
Source: ADR 0038, ADR 0042 points 1-3, ADR 0061, ADR 0048, CON-12, CON-18, REND-017

#### Scenario: Coverage and range
- **WHEN** the scripted views are drawn on the lit path and on the debug path
- **THEN** the covered pixels are the same, every scene value is finite and at most 60,000, and the planet is lit

#### Scenario: Debug path untouched
- **WHEN** a renderer with the lit path draws a debug plan before and after lit frames
- **THEN** the image equals the image of a renderer that never enabled the lit path

#### Scenario: Pure function of the plan
- **WHEN** the same fixed-exposure lit plan is drawn twice, then with another sun, then two stops darker
- **THEN** the first two images are equal, the sun changes the image and the darker exposure is darker

#### Scenario: Formats
- **WHEN** the lit path's targets are inspected
- **THEN** the scene target is `Rgba16Float`, the tone-map output `Rgba8Unorm` and the depth `Depth32Float` with the Greater test

### Requirement: REND-027 Climate and slope reach the fragment stage
The tile's climate field (GEN-021) SHALL reach the fragment stage: the fragment stage reads the 9 x 9 texture from the climate block of the tile's slot (GEN-025; the tile reference and the block are visible to the fragment stage) and interpolates it bilinearly at the fragment's tile coordinates. The node record (224 bytes) SHALL carry the unit up vector of the tile origin and the inverse of its distance from the planet centre, decided in f64 and rounded once; the fragment stage SHALL form up as `normalize(up0 + local x inv_r)` from the tile-local position, so no planet-radius value reaches the stage (CON-11 v1.4). Class and bound of each attribute (ADR 0035): the stored climate texture is a **field** (GEN-021: the GPU decode is exact); the climate at a fragment is presentation data, the bilinear interpolation of the stored texels (the climate views agree with the colour of the analytic climate at the point under each pixel with a mean error of at most 0.02 on the orbit view and 0.005 on the 20 km view (at most 3 % of pixels, the limb, more than 0.1 off)); the up vector is presentation data within 5e-7 rad of the exact radial direction at every tile-local offset up to 1 km from the origin of a tile at 8,848 m or at -11,000 m, anywhere on the planet; temporal stability at 1 m (CON-11): the slope input changes by at most 3e-7 between fragments 1 mm apart at the worst case (a finest-level tile far from the origin), the albedo selected from it by at most 1/255, two tiles that cover one point agree about up within 5e-7 rad, and the shading depends only on tile-local quantities, never on the camera; the albedo, the radiance, the sun direction (f32, 6e-8) and the water level (f32) are presentation data with the bounds of REND-025 and LOOK-003.

Verify: B, C
Status: active
Source: ADR 0039 points 2 and 3, ADR 0035, ADR 0043, ADR 0033 point 4, CON-11, CON-14, REND-016, GEN-025, ADR 0062, REND-080
Detail:
- the precipitation of a tile of levels 0 to 5 comes from the rain map (REND-097).
- the temperature at a fragment is the stored sea-level temperature T0 less the lapse of the fragment's own height above the datum (GEN-220);
- the record grew from 208 bytes by the break-up anchor of the surface material function (REND-080).

#### Scenario: Up vector
- **WHEN** 1,584 tile origins and offsets, anywhere on the planet and at 8,848 m, -11,000 m and sea level, are evaluated by the shader's `up_at` and compared with the exact radial direction
- **THEN** every angle is at most 5e-7 rad (measured 1.4e-7) and every vector is a unit vector

#### Scenario: Stability at 1 m
- **WHEN** 1,001 fragments 1 mm apart along three axes of a tile at 8,848 m are evaluated against a surface at the middle of the soil-to-rock transition
- **THEN** the slope input changes by at most 3e-7 and the albedo by at most 1/255 between neighbours, and two neighbouring tiles agree about up at one point within 5e-7 rad

#### Scenario: Climate views
- **WHEN** the temperature and precipitation views of the orbit and the 20 km view are drawn
- **THEN** their colours are the colours of the world's climate at the point under each pixel within the bounds above

#### Scenario: Formats
- **WHEN** every view is drawn with the tiles in different slots of the pool (the only tile format since ADR 0062 leaves no second format to compare)
- **THEN** the pictures are identical, so the shading does not depend on where a tile sits

### Requirement: REND-028 Per-pass GPU timestamps
A timed frame (`TerrainRenderer::render(.., true)`) SHALL report the GPU time of every pass of the frame it ran in `FrameTiming::passes`: the terrain pass, the water pass, the atmosphere's sky-view and aerial-perspective products and its composite, the exposure histogram and adaptation passes and the tone map, each from its own pair of timestamp queries, plus the scene copy (the gap between the end of the terrain pass and the start of the water pass) and the frame's GPU span (first timestamp to last). A pass the frame did not run (no water, no atmosphere, fixed exposure culling the histogram) SHALL report nothing, a zero or negative interval SHALL report nothing instead of 0 ms, and an adapter without timestamp queries SHALL report nothing at all. The terrain and water passes SHALL keep their queries, so `gpu_ms` and `water_gpu_ms` equal the terrain and water entries. Timestamps SHALL change no pixel, no draw and no pipeline, and the passes SHALL not be timed on a frame that is not timed (`render(.., false)`, `submit`). The static tables' upload is a queue write on a body's load and no pass of a steady frame, so it has no entry.

Verify: A, C
Status: active
Source: M5 item 8 (status.md), ADR 0042 point 2, ADR 0034, TEST-012, REND-017

#### Scenario: Every pass of a lit frame
- **WHEN** a timed lit frame with the atmosphere, water and adaptive exposure is drawn on an adapter with timestamps
- **THEN** all eight passes and the scene copy have a time above zero, the span is at least the longest pass, `gpu_ms` is the terrain entry and `water_gpu_ms` the water entry, and the pixels equal those of an untimed frame

#### Scenario: Passes that did not run
- **WHEN** a debug frame, a lit frame without the atmosphere and with fixed exposure, and a lit frame without water are timed
- **THEN** the debug frame has the terrain pass alone, the second has no sky-view, composite or histogram entry but the adaptation and the tone map, and the third has no water entry and no scene copy

#### Scenario: From ticks
- **WHEN** resolved ticks of passes 2 ns apart are converted, with a pass of zero interval and a water pass starting before the terrain pass ended
- **THEN** the times are the ticks times the period, the scene copy is the gap, the span runs from the first to the last timestamp, and the zero interval and the negative gap report nothing

### Requirement: REND-029 Device diagnostics
A `GpuContext` SHALL install on its device, before any resource exists, a device-lost callback and an uncaptured-error handler.
- A lost device (any reason other than a deliberate destroy) SHALL print `wgpu device lost (<reason>): <message>` on stderr and be readable as `GpuContext::device_lost`.
- The first uncaptured error SHALL print `first wgpu error: <description>` on stderr and be readable as `GpuContext::first_error`; later ones SHALL not replace it.
- The uncaptured-error handler SHALL then panic with wgpu's own message (`wgpu error: <description>`), as the default handler does.
- The handlers SHALL change no pixel, draw, pipeline or plan.

Verify: A, C
Status: active
Source: perf window 8 (dive on the lit path, `Buffer with 'globals' label is invalid`), TEST-012

#### Scenario: A destroy is no loss
- **WHEN** the lost-device line is built for the reason `Destroyed` and for another reason
- **THEN** the first gives no line and the second a line with the reason and the message

#### Scenario: The first error is kept
- **WHEN** a buffer with an invalid descriptor is created on a context
- **THEN** `first_error` holds the description, stays the same after a second error, and the creating call panicked with `wgpu error:`

### Requirement: REND-030 The shore ramp follows the mesh's tolerance
The lit terrain's albedo goes from the seabed to the shore over a ramp of height above the water. The ramp at a fragment SHALL be `max(shore_blend_m, shore_ramp_at(per_m, d))` tall, where `d` is the fragment's distance from the camera, `per_m = SHORE_RAMP_K * tau_px * pixel_angle` with `pixel_angle = 2 tan(fov_y / 2) / viewport_h_px` (`LodParams::shore_ramp_per_m`, carried once per plan as `TerrainPlan::shore_ramp_per_m` and in the plan text as `shore_ramp_per_m`; a plan without it reads 0 and ramps by the look's blend alone) and `shore_ramp_at(per_m, d) = min(per_m * d, SHORE_RAMP_MAX_M)` (`planet_frame::lod::shore_ramp_at`, 8 m cap). The ramp SHALL be a function of the fragment's distance and of nothing about the node that draws it: the same ground point has the same ramp, and so the same albedo, under a tile of any level (the cover, stale plans and prefetched tiles draw tiles the exact plan would not; a ramp that depended on the drawn level stepped the albedo of the whole shallow seabed at every tile border between levels). The shader forms `d` as the length of the node's camera-relative origin plus the fragment's tile-local position (camera-relative f32, no planet-radius value) and reads `per_m` from the globals; the same width SHALL enter the f64 reference `AlbedoParams::albedo_with_ramp` and the shader's `albedo_of`, so that `oracle_lit_shading` pins them together.

Derivation of the width (no look number, no screen derivative). A node is drawn only closer than its parent's split distance, where the parent's sample spacing projects to `tau_px` pixels: `tau_px * pixel_angle * split(level - 1) = s(level - 1)` whatever the field of view, the viewport and `tau_px` are. So `tau_px * pixel_angle * d` is the world size of the selection's screen-space tolerance at distance `d`, and the height of one ground point differs between a node's mesh, its parent's mesh and the morph between them by a fraction of it. A ramp narrower than that makes an albedo that differs by a factor of eight in luminance between seabed and beach (0.06 against 0.52) flash with decimetre changes of height between frames. `SHORE_RAMP_K` is the smallest factor found that holds the terrain's own shading flash at the shore of both coastal flights under 0.5 %: on the flights of `gpu_water` (a 1:50 beach, tau 4 px) k = 1 leaves 4.3 % of the glide's shore pixels flashing, k = 1.5, 2 and 3 leave none; 2 is taken. At the far end of a node's drawing range the ramp is `K s(level - 1)` (up to the cap), at the near end half of it; k = 2 was calibrated with the former per-node rule, which blended from `K s(level - 1)` to twice that across the morph, so the distance rule is about 0.5 to 0.7 of it pointwise, and the flights (the scenario "No flash on the coastal flights") are the evidence for it, not the derivation. The cap of 8 m is four absorption lengths of the water pass (0.5 per metre by default: 98 % absorbed), below which the seabed's own colour is hidden whatever the ramp is; the flights need 3 m; without the cap the coarse view of an orbit asks for kilometres and the deep seabed takes the beach's colour in terrain-only views. Near the camera `tau_px * pixel_angle * d` is centimetres and the ramp stays at the look's `shore_blend_m`, 1 m by default; it widens only where the mesh cannot hold 1 m of height. The seabed and the beach colours, the beach band above the water, and every other term of the albedo are unchanged.

Verify: A, B, C
Status: active
Source: M5 gate tracked item "terrain shading at the beach flashes" (6.3 % of the shore-band pixels of the glide and 36.8 % of the descent flashed by more than a quarter between frames with no water drawn), the attribution of 2026-10-18 (one term: the 1 m seabed-to-shore ramp), ADR 0039 point 3, REND-026, SPIKE-16 (the level-dependent ramp as the cause of the dark patches while the camera moves)

#### Scenario: The width
- **WHEN** the tolerance is 0, 0.3, 7.5 m or unreadable
- **THEN** the ramp is the look's blend (1 m), the blend, 7.5 m and the blend; the width never falls below the blend and never shrinks as the tolerance grows

#### Scenario: The node's tolerance
- **WHEN** the ramp is taken at the far end of the drawing range of a node of any level 1 to 22 (the parent's split distance), for two different tau, viewport and field-of-view settings
- **THEN** it is `SHORE_RAMP_K` times the parent's sample spacing up to 8 m, for both settings, `per_m` is `SHORE_RAMP_K * tau_px * pixel_angle`, the ramp is 0 at the camera and 8 m far away, and at 40 m it is below the blend

#### Scenario: Continuous across a level border
- **WHEN** the albedo of a seabed point 2.5 m under the water is taken at a fragment distance from 5 m to 20 km as a tile of any level 16 to 22 would draw it, and the ramp is walked along the ground in 5 m steps
- **THEN** the albedo is the same whichever level draws it (under the former per-level ramp it was 4.9 times brighter under L17 than under L19), and the ramp grows with the distance by at most `per_m` per metre without a step

#### Scenario: Shader and reference
- **WHEN** probes sit at the foot, the middle and the top of a ramp of 8 m and at fragments with random distances and growths up to the cap
- **THEN** the shader's radiance equals the reference's within the declared bound of `oracle_lit_shading`

#### Scenario: No flash on the coastal flights
- **WHEN** the glide and the descent over a 1:50 beach are drawn with the plan's ramp
- **THEN** at most 0.5 % of the shore-band pixels change their terrain-only luminance by more than a quarter between three consecutive frames

### Requirement: REND-031 Reference renderer
`render` SHALL offer a test-only reference renderer (`render::reference`, behind the cargo feature `reference-renderer`, ADR 0062 point 1) that draws a `TerrainPlan` from CPU `TileMesh`es in the debug views, with one pipeline and one vertex buffer per tile, so that the compact renderer's image tests keep an independent geometry source. It SHALL have no pools, no fallback, no lit path, no atmosphere and no water, and SHALL refuse a plan with a lit part. It SHALL NOT be a second production path: the feature is off by default and no product crate and no non-dev dependency edge enables it (BUILD-001).

Verify: C
Status: active
Source: ADR 0062, SPIKE-12 Q4, REND-016

#### Scenario: Reference against the compact renderer
- **WHEN** the ten scripted views are drawn in the level, relief and normals views, once by the reference renderer from the meshes and once by the compact renderer from the same tiles
- **THEN** at most the tolerance of REND-016 of the pixels differ (the model error of the compact base surface), and the compact path is exercised on more than 100 tiles

#### Scenario: Lit plan refused
- **WHEN** a plan with a lit part is given to the reference renderer
- **THEN** it fails with an error naming the missing lit path, and draws nothing

### Requirement: REND-032 Stale while revalidating
A node of the drawn plan whose tile is resident with a mesh key other than the plan's (an edit changed what the tile reads and its refresh, STRM-026, is on the way; the same holds for a loop that keeps its tiles across any change of the field) SHALL be drawn from the resident buffer as it is, not replaced by an ancestor: the drawn plan names the resident key and the resident origin, so the renderer's key check (a plan that expects a key other than the buffer's fails with the tile id) is met, the node counts as substituted and the plan is of kind `Stale`, never `Exact`. This is an exception to the ancestor substitution of STRM-016, which applies to tiles that are not resident. An edited place SHALL therefore never go coarser or blank while it reloads, and when the refresh has replaced the tile the next frame SHALL be the exact plan of the new field again.

Verify: A
Status: active
Source: SPIKE-13 variant B and D (evicting the edited tiles drew 490 nodes as ancestors for the whole interval), M6 plan row E1

#### Scenario: The edited place stays as fine as it was
- **WHEN** an edit makes the plan expect new keys for resident tiles and their refreshes have not finished
- **THEN** every node of the drawn plan is the tile the plan named, with the resident key, no node is replaced by an ancestor or blank, and the plan is `Stale`

#### Scenario: Exact again
- **WHEN** the refreshes have replaced the tiles
- **THEN** the drawn plan equals the synchronous plan of the new field

### Requirement: REND-033 Edit preview
A draw plan SHALL carry (in the `DrawPlan` of the frame) a list of at most 32 preview stamps, each a signed stamp (GEN-026: kind, anchor, reach, parameter, bound) with a sign of +1 or -1, and a flag per node: a node is previewed when its resident tile is stale (REND-032), or when the edit in flight named its tile (the footprint find, `ManagedLoop::edit`) and no plan made after that edit has been delivered yet, and the reach of a preview stamp touches the tile's cap. A tile the edit named is drawn as it is and counts as substituted until such a plan arrives, whatever the mesh key of the older plan says, so the preview shows in the frame after the edit and does not wait for the plan worker; from the delivery of that plan on, the keys decide (REND-032). The list SHALL be computed from the footprint items the stale tiles were built from (the oldest state any resident tile shows) and the current items: an item only in the current set is +1, an item only in the old set is -1, a changed item is both, an unchanged one is absent, so a drag of many steps is one delta from the first state; a removed plateau is not listed (the flattened ground is not in the stale tile) and a changed plateau is listed as its new state. The delta SHALL have at most 16 stamps (`MAX_DELTA_STAMPS`); a longer one SHALL keep the units nearest to the camera, a unit's entries together or not at all (a unit is an item's stamp, or one stroke of a brush item, VIEW-036), and report how many entries it left out. The compact vertex stage SHALL add, for a previewed node, the delta of each preview stamp, times its sign, to the height of the vertex along the tile's up in the order of the list, with the profiles of GEN-026 on the distance from the anchor measured in the tangent plane of the vertex's own radial up (so two tiles sharing a border vertex agree) in camera-relative f32 arithmetic (the anchor is rounded once from f64 on the CPU; no planet-radius value in the shader, CON-11), and SHALL displace the neighbours that make the parent-grid target the same way, so the morph target is the displaced parent grid; it SHALL correct the normal by the slope of the summed delta and lean it to the up by how flat a plateau makes the ground; a plateau uses the vertex's own height as the running height. The stage SHALL loop over the active count of the list (the count the globals carry), not over the table, so that a frame with no stamp or a short list costs what it holds. A transient preview (VIEW-036), the stamps of something being made such as a brush stroke under the pointer (`ManagedLoop::set_transient_preview`, `draw_plan_transient`), SHALL flag every node drawn from a resident tile whose cap a transient stamp touches, whether the tile is stale or exact, and the draw plan SHALL carry the delta's stamps and then the transient ones, at most 32 (the delta's at most 16 and the transient ones at most 16, so that none is cut); it does not change the kind of the frame. A node SHALL apply only the transient stamps (`transient_only`, node record `morph.z` 2) when its tile is exact (it already holds the edit the delta stands for) or when no stamp of the delta touches it; the globals' `extra.w` SHALL carry the active count in its low 6 bits and 64 times the number of the delta's stamps above them, and the vertex stage SHALL start such a node's loop after the delta's stamps. A smooth brush stroke is not previewed (a known limit, VIEW-036). With no preview stamp the stage SHALL not be entered: every frame is bit-identical to a frame of a build without the preview. A node whose resident key equals the plan's SHALL not be previewed, unless the plan predates an edit that named its tile, so the exact tile replaces the preview without a step in the list.

Verify: A, C
Status: active
Source: SPIKE-13, ADR 0066 points 3 and 5, M6 plan row E3, window 14 (2026-10-19)

#### Scenario: Delta
- **WHEN** a stamp is added, removed, moved, and changed in size between two item sets
- **THEN** the list holds the +1 and -1 entries named above, none for an unchanged item, and at most 16 of them, nearest first

#### Scenario: Previewed nodes
- **WHEN** a draw plan has resident tiles with the plan's key, with an older key under a preview stamp, and with an older key away from it
- **THEN** only the second kind is flagged, and a node flagged earlier whose exact tile arrived is not

#### Scenario: The frame after the edit
- **WHEN** an edit names resident tiles under a preview stamp and the next frame is begun before any plan made after the edit is delivered, then the jobs finish
- **THEN** that frame flags the named tiles under the stamp (and only tiles the edit named), is not exact and counts them as substituted, and once the exact tiles are resident the frame is exact and nothing is flagged

#### Scenario: Displacement
- **WHEN** a scene whose nodes are all flagged is drawn on the compact path with no preview stamp, with a stamp on unflagged nodes, with a stamp, with a stamp and its removal, and with a stamp of a smaller reach
- **THEN** the first two frames equal the frame of the build without the preview, the third differs, the fourth equals the first, and the fifth changes no more pixels than the third; the shader's profiles are those of GEN-026 (a scan of the shader text) and the stage is entered only for a flagged node with a stamp

#### Scenario: Close to the exact tiles
- **WHEN** a hill, a crater and a plateau are added to a world, and the Height view is drawn from the stale tiles of the unedited world with the stamp as preview, and from the exact tiles of the edited world planned for it
- **THEN** the preview frame differs from the exact frame by more than three grey levels in at most 5 % of the pixels the edit changes, and the same holds for the Normals view with steeper stamps (more than six grey levels)

### Requirement: REND-034 Procedural ground detail
The lit terrain shader SHALL add a procedural detail term to the albedo and the shading normal, driven by the plan's strength (LOOK-009) and the material weights (LOOK-008): four noise octaves with cells of 16 m, 2 m, 25 cm and 3 cm, an octave fading out while a pixel covers 0.06 to 0.25 of its cell. The octaves SHALL be anchored to the world: a node record holds the integer cell of the tile origin at 1/32 m and the fraction, both decided in f64 on the CPU, in the unused fourth lanes of its grid phases (the record does not grow), and an octave's cell is that integer shifted right by the octave's bits (9, 6, 3 and 0), so two tiles (or two levels of detail) read the same noise at the same ground point; the cell is an exact integer used only for shifts and hashing and no planet-radius float is formed in the shader (CON-11), and the cell range is 6.7e7 m from the centre. The noise SHALL be planar value noise with analytic gradients on the plane of the lattice the surface normal lies closest to (the planes of the axes within 0.12 of it weigh in by weights continuous in the normal), the lattice of every other octave turned by 45 degrees by an integer matrix (so the anchoring stays exact). Its cost SHALL be at most +1.0 ms of GPU time over the detail off at 2560x1440 at the eye heights 1.8 m and 0.5 m (G2c; the window of M7 measures it). With the strength 0 the picture SHALL be what it was before the term, bit for bit; the climate and lighting-only views SHALL not show the albedo term. Per material the procedural term is one source of the albedo multiplier and the normal tilt: a later texture source (a close-range photo layer) SHALL be able to replace or blend into it without a change of the weights function or the node record. Presentation only: heights, collision and picking are untouched (ADR 0028).

Verify: A, C
Status: active
Source: M7 G2a (opus-planner, 2026-10-21), SPIKE-27 option A, owner decisions of 2026-10-21 (the photo layer later, with a seam), ADR 0035

#### Scenario: The anchor
- **WHEN** two node records have origins 64 m apart, one at a negative planet-radius coordinate
- **THEN** their cells differ by 2048 at 1/32 m and by the matching shift at every octave, their fractions are equal, and each record's cell plus fraction recovers its origin to 1e-6 m

#### Scenario: Off, on, and the table
- **WHEN** a ground-level scene is drawn with the strength 0 (with any material table), with 1, with a table of no material, with a table of rock alone and of soil alone, in the temperature and precipitation views, and with the tiles in other slots
- **THEN** the strength 0 pictures are equal whatever the table; the strength 1 picture changes more than a fifth of the ground by more than 2 %, is equal on a second render and keeps its mean brightness within a factor of two; the no-material table equals the off picture; rock alone and soil alone differ on more than a fifth of the ground; the climate views equal their off pictures; other slots give the same picture

### Requirement: REND-035 Specular term of the ground
With the ground detail on (REND-034, strength above 0) the lit fragment stages SHALL add the sun's specular reflection to the detailed ground: GGX distribution with Smith-Schlick visibility and Schlick Fresnel of the plan's `f0` (LOOK-010), times the cosine, with the roughness of the point from the plan's gloss table and the same weights as the detail (LOOK-008), scaled by the strength. The sun's illuminance is one unit without an atmosphere and the transmitted, shadowed sun with one. The term SHALL be added to the lit view only (not the albedo, lighting or climate views), SHALL never darken a pixel, and SHALL be absent when the strength is 0 or no material has weight, so a picture with the detail off is what it was bit for bit. Presentation only (ADR 0028, ADR 0035).

Verify: C
Status: active
Source: M7 G2b (opus-planner, 2026-10-21; owner: roughness and shine are in M7), REND-034, LOOK-010

#### Scenario: The highlight
- **WHEN** a ground-level scene is drawn with the detail on and `f0` 0, with the default `f0`, with a smooth and with a rough table, with the detail off and `f0` 1, and in the albedo view with `f0` 1
- **THEN** no channel of the default-`f0` picture is below the `f0` 0 picture and some pixels are brighter; the smooth and the rough tables give pictures that differ from each other and from the default; the detail-off picture equals the one with `f0` 0 and the albedo view equals its picture with `f0` 0

### Requirement: REND-036 Scale references pass
The lit path SHALL draw the scale references it is given (`TerrainRenderer::set_scale_refs`, VIEW-050) as boxes into the terrain pass, with the terrain's depth test, so the terrain hides what lies under it and the boxes hide what lies behind them. A box is shaded by Lambert diffuse `albedo * (max(n . sun, 0) + 0.12) / pi` at the plan's pre-exposure, in the units of the lit terrain. Positions reach the shader relative to the camera in f32 (CON-11); boxes beyond 200 km of the camera are left out. The light is the plan's sun only, with no planet shadow or atmospheric transmittance (day-side use). A frame without references or on the debug path is what it was.

Verify: C
Status: active
Source: owner (2026-10-22, via opus-planner), VIEW-050, REND-026

#### Scenario: Depth and absence
- **WHEN** a red cube is set half way to the ground on the view axis, then one under the ground, then none, and a debug frame is drawn with and without the cube
- **THEN** the first frame differs from the plain one in red pixels, the second and the third equal the plain frame, and the debug frames are equal

### Requirement: REND-037 The materials have their own colours
With the ground detail on (REND-034), the lit fragment stages SHALL give land its materials' albedo in place of the climate's, by the strength: rock a neutral grey, grass a green, sand a pale yellow-brown and soil a dark brown, each times the detail's multiplier, which is 1 on average. Snow, the beach band and the seabed SHALL keep their own albedo, and the debug views and the strength 0 SHALL be unchanged. The rock's cracks and crevices SHALL be darker than its surface and the grass SHALL carry a pattern at the 3 cm octave.

Verify: C
Status: active
Source: owner (2026-10-22, via opus-planner): "I can't really decipher rocks from grass"; REND-034

#### Scenario: Each material reads as itself
- **WHEN** a ground-level scene is drawn with one material alone at strength 1
- **THEN** the mean colour of the grass has green above 1.3 times red and 1.5 times blue, the rock's channels stay within 12 % of each other, the sand is brighter than the soil by a factor of 2, and the soil is darker than the rock

### Requirement: REND-043 The coarse horizon fades out with distance
The elevation the coarse horizon map gives SHALL be multiplied by a strength that is 1 up to 1,000 km from the camera to the surface point, falls as a smoothstep to 0 at 3,000 km and stays 0 beyond (`planet_generators::horizon::coarse_fade`; the shader's `horizon_coarse_fade` is the same function); the chunk horizon maps SHALL NOT be faded. The probe of the shader SHALL take the distance.

Verify: A, C
Status: deprecated
Source: REND-038, GEN-045, the owner's frame of 2026-10-25 (dark spots near the terminator at 3,904 km)

#### Scenario: Near and far
- **WHEN** a coarse map with a horizon of 10 degrees is probed for a sun at 5 degrees at distances from 0 to 6,000 km
- **THEN** the factor is 0 near, 1 far, monotone between, and equal to the CPU reference with `coarse_fade` within 0.02

### Requirement: REND-044 The ground shading costs at most 2.5 ms of the terrain pass
At 1440p at each pose of the pose stills (TEST-048), the per-pixel ground shading (today's material map, LOOK-008 and LOOK-009, and the materials of the ground-textures epic, O3) SHALL cost at most 2.5 ms of terrain-pass GPU time, measured by `cargo xtask perf stream shadow-cost` as the median over three round-robin rounds of the median of 41 waited frames of the full draw minus the same draw with the ground shading compiled out of the shader (`MeasureVariant::NoMaterial`, a measurement build; the product source is unchanged). The runtime-off draw is logged beside it; a pose within 20 % of the budget by it SHALL NOT be called met before the compiled-out draw is measured. The shadows have their own limit (REND-052).

Verify: A, C
Status: active
Source: owner (2026-10-23, D4), opus-planner (2026-10-27), M8 exit criterion 5, ADR 0085; owner (2026-12-08, D1 of S-GroundTex-1: the ground share is 2.0 ms of per-pixel ground shading, replacing 1.5 ms of the material map), the E2 baseline (REND-077: today's material map 1.2 to 2.9 ms); owner (2026-12-10, D2 of S-GroundTex-4, option A: the ground share is 2.5 ms, the extra 0.5 ms out of BUDG-002's headroom), E4's numbers (E1 feeding M2 at level 11, front to back: 2.11 to 3.39 ms at the 13 baseline poses)

#### Scenario: The verdict
- **WHEN** a pose's full draw takes 6.0 ms and the draw without the ground shading 3 ms
- **THEN** the pose fails the budget (3.0 ms), and a pose at 2.1 ms is flagged as within 20 % of it

### Requirement: REND-045 The preview delta is applied only to a tile at the oldest state
A stale node SHALL be flagged by the delta of REND-033 only while its resident key is the key its tile had when the preview began and no stamp the delta left out at the cap (`PreviewList::left_out`) touches it. Any other stale node (a tile refreshed at an intermediate state of a drag, loaded since, refreshed ahead of the plan, or under a left-out stamp) SHALL be drawn as it is, stale and counted as substituted. The keys SHALL be recorded by the first non-empty `ManagedLoop::set_preview` or `set_preview_list` since the preview ended, kept by an empty `set_preview_list`, and forgotten by `set_preview` with an empty list.

Verify: A
Status: active
Source: owner (2026-10-29, drag vs rest), opus-planner (2026-10-29), REND-033

#### Scenario: A tile refreshed at an intermediate state of a drag
- **WHEN** a hill is dragged in two steps, some tiles are refreshed after the first step, and the frame after the second is drawn with the delta from the oldest state
- **THEN** only tiles still at the oldest state are flagged, a tile at the middle state is drawn as it is and stale, and the heights of a flagged tile with the delta equal the current state while an unflagged tile shows its own

#### Scenario: Left out at the cap
- **WHEN** a delta leaves stamps out at the cap and one of them touches a stale tile
- **THEN** that tile is not flagged by the delta

#### Scenario: The edit named a tile that was refreshed ahead of the plan
- **WHEN** a tile the edit named holds the new key before the plan made after the edit is delivered
- **THEN** it is not flagged: it holds the edit already

### Requirement: REND-056 Scree and wet ground as material slots
The ground materials (REND-034, LOOK-008) SHALL be six slots, rock, sand, grass, soil, scree and wet ground, with the weights normalised over all six; the roughness (LOOK-010) and the octave coefficients (LOOK-013) SHALL have an entry for each new slot, and the look file SHALL take their curve tables and `scree` and `wet` octave entries (look schema version 8). The Earth default and a look of an older version SHALL have both new slots off. This supersedes the four-material wording of LOOK-008, LOOK-010, LOOK-013, REND-034 and REND-035.
With both slots off the picture SHALL be what it was (no golden candidate; the claim is at the 8-bit output).

Verify: A, C
Status: active
Source: SPIKE-100 D1, planner 2026-11-04 (I8a slice 2a, step b), REND-034, LOOK-013

#### Scenario: Six slots
- **WHEN** a look file gives scree and wet curves and octave entries, a bad number, a wrong count and an unknown key, a build that knows version 7 reads the version 8 fixture, and the version 7 fixture is read; and scenes with only scree, only wet ground and only soil are drawn, each entry of the 16 m, 2 m and 25 cm octaves is raised in turn (the 3 cm octave fades out at the pose; its words are checked by the layout test), and the goldens of the lit ground are drawn
- **THEN** the table reads and writes back equal, the bad ones are refused naming the key, the older build refuses the file as a newer schema, the version 7 file reads with both slots off, the three scenes differ from each other and from the plain picture, wet ground is darker than scree, each raised entry changes the picture, and the goldens need no candidate

### Requirement: REND-057 The 64 m and 8 m detail octaves
The ground detail (REND-034) SHALL have six octaves: the four of 16 m, 2 m, 25 cm and 3 cm cells and two more of 64 m and 8 m, each with the coefficients of LOOK-013 and REND-056, from the look's `ground.octave.m64` and `ground.octave.m8` (look schema version 9). The Earth default and a look of an older version SHALL have both new octaves at 0, and an octave at 0 SHALL add nothing. This supersedes the four-octave wording of REND-034 and LOOK-013.
With both at 0 the picture SHALL be what it was (the exact goldens of the lit ground need no candidate; the claim is at the 8-bit output).

Verify: A, C
Status: active
Source: SPIKE-100 D2, planner 2026-11-04 (I8a slice 2a, step c), REND-034, LOOK-013, REND-056

#### Scenario: Six octaves
- **WHEN** a look file gives the `m64` and `m8` tables, a bad number and an unknown octave, a build that knows version 8 reads the version 9 fixture, and the version 8 fixture is read; and the ground is drawn with the Earth default, with each new octave given albedo coefficients and given tilts, and with the strength 0 and an octave given; and the goldens of the lit ground are drawn
- **THEN** the tables read and write back equal, the bad ones are refused naming the key, the older build refuses the file as a newer schema, the version 8 file reads with both octaves at 0, each given octave changes the picture, the strength 0 picture is the off picture, and the goldens need no candidate

### Requirement: REND-055 The patch break-up of the material boundaries
With the ground detail on (REND-034) and the plan's patch above 0 (LOOK-012), the lit terrain shader SHALL shift the slope cosine that feeds the material weights by up to that share of it with two world-anchored gradient-noise octaves of 32 m and 8 m cells (weights 0.65, 0.35), fading out between 0.12 and 0.5 of a cell a pixel; roughness and albedo follow the shifted weights. With the patch 0 the picture SHALL be what it was, with the strength 0 the off picture. The stills and `shadow-cost` SHALL take `--look FILE`, and the cost log (REND-044) SHALL carry the share of the patch and of the octaves of REND-057.

Verify: C
Status: active
Source: SPIKE-100 (D1 patch break-up), owner 2026-11-04, planner 2026-11-04 (slice 1 of I8a), REND-034

#### Scenario: Off and on
- **WHEN** a ground-level scene with a slope-dependent material table is drawn with the patch 0, with 0.25, twice, and with 0.25 and the detail strength 0; and the goldens of the lit ground at natural strength are drawn
- **THEN** the patch 0 picture equals the plain detail picture and the goldens need no candidate, the patch picture differs by over 20 % on at least 100 pixels, is equal on a second render and keeps its mean brightness within a factor of 1.4, and the strength 0 picture is the off picture

#### Scenario: A look file in the stills and the cost path
- **WHEN** a pose is drawn without and with a look file whose `ground` table gives the detail strength, a crack depth and an 8 m octave, a look file that does not load is named, and the cost row of a plan with the patch and the two octaves given is read
- **THEN** the pictures differ, the unreadable file is refused naming its path, a run without a look file draws what it drew, and the row has the patch's and the octaves' share as the full draw minus the draw with it at 0 (absent when the plan has it at 0)

### Requirement: REND-059 The river coverage of a tile is a signed distance to the river edge
The plan SHALL give each tile with rivers a coverage of its cell centres: the signed distance in cells to the nearest river edge, coded `128 + 32 d` clamped to 0..255, and the renderer SHALL draw river water where the interpolated code is at or under 128.
- The river is the stored channels' polylines at width `max(min(w, 32 cells), 1 cell)` (`trench_width_cells`).
- The distance depends on the channels alone (CON-30).
- A node carries coverage at its own samples only while a river is drawn wider than `min_samples` 0.5 of its samples, at full strength from `full_samples` 1.0, linear between (architect, 2026-11-12).
- A texel beyond 4 cells from every edge has code 255.

Verify: A, C
Status: active
Source: Architect 2026-11-11 (item 15 PR 8), GEN-165, GEN-168

#### Scenario: Smooth banks
- **WHEN** a 45-degree river is coded
- **THEN** the distance changes by cos 45 degrees a cell along a row, with no staircase, and a river under a cell is one cell wide

#### Scenario: A widening river
- **WHEN** a segment widens from one cell to 32 cells and is burnt and coded
- **THEN** every burnt cell is within 0.75 cell of the coded edge and every cell half a cell inside the edge is burnt (the edge is the envelope of the burn's discs)

### Requirement: REND-061 The plan chooses which nodes get a river slot
The terrain plan SHALL carry the river coverage as an optional part (`rivers`; `None` keeps the plan's text and hash). The renderer SHALL hold coverages in one 2D atlas of `RIVER_SLOTS` 8-bit slots; when more nodes have a river, the nearest keep theirs (ties by node index) and the dropped count is in the plan's text and the frame's stats.
- The scale of a code is cells, not metres (CON-11).
- Across a level boundary the largest in-between difference is reported.
- A slot is its samples inside a one-texel border repeating its edges: no read takes another slot's texel.
- A G-RT flight asserts no river was dropped.
- With no river node every lit golden is bit-identical.
Verify: A, C
Status: active
Source: Architect 2026-11-12 (REND-059 part C), REND-059, CON-03, CON-11

#### Scenario: Layer overflow
- **WHEN** six nodes have a river and the array holds three layers
- **THEN** the three nearest keep theirs, the text says three were dropped, and the same plan results from any input order

### Requirement: REND-060 River water is the ground at the burned bed
River water SHALL have no geometry of its own: where the coverage is wet the terrain's own ground is drawn as water, and that ground is the trench K7 burned to the segment's profile, so the water level is the burned bed (GEN-165). A frame with rivers SHALL submit the same draws, triangles and node records as the frame without. A visible depth (a surface above the bed) is a look value, decided later (architect, 2026-11-12).
- The cells the coverage calls water are cells the burn lowered, to within the line's rasterisation.

Verify: A, C
Status: active
Source: Architect 2026-11-12 (REND-059 part C), GEN-165, REND-059

#### Scenario: No geometry
- **WHEN** a frame is drawn with and without a river plan
- **THEN** the draws, triangles, vertex bytes and node records are equal

### Requirement: REND-062 The viewer plans the rivers of every lit frame from its river source
When the stored world holds a river source (STRM-086), the viewer SHALL set the lit plan's `rivers` each frame from `plan_rivers` over the terrain plan's nodes, with the river law of the bake (`WidthLaw::STANDARD`), the minimum and full samples `MIN_RIVER_SAMPLES` and `FULL_RIVER_SAMPLES`, the layer count `RIVER_LAYERS` and the node's distance from the camera; a world without a river source SHALL leave `rivers` empty.
- A plan error ends the frame with the error's text (never a silent drop).
- Rivers are drawn only over the commit's L tiles and end at a lake's wet mask (REND-065): such samples are far from every river.

Verify: A
Status: active
Source: Architect 2026-11-12 (item 15 PR 8), REND-059, STRM-086

#### Scenario: A world with a graph
- **WHEN** the viewer plans a lit frame over a world whose commit holds a channel graph
- **THEN** the plan's rivers hold the nodes with a river in range

### Requirement: REND-064 The river coverage of a node is cached by its tile
The coverage of a terrain node SHALL be a function of its tile, the river request and the channels alone, kept in a byte-bounded least-recently-used cache, so that a frame's river plan is a lookup and equals the fresh plan bit for bit.
- Negative results are cached; a tile over the bound is not kept.
- The cache is cleared when the source, grid, width law, limits or node size change.
- A lookup-only plan lists the tiles not built yet and counts the nodes not ready; such a node draws no river until it is built, and the builds run off the frame path as prefetch jobs of the terrain share.

Verify: A
Status: active
Source: Architect 2026-11-12 (river-flight smoke), REND-059, CON-30

#### Scenario: A flight
- **WHEN** a flight's nodes are planned through the cache, again after evictions, and by lookup then fill
- **THEN** every plan equals the fresh plan, the second pass builds nothing and the byte bound holds

### Requirement: REND-058 The water field answers a commit's lakes
When the viewer draws a commit (`--erosion`), its water field SHALL list a lake producer after the sea: at a direction whose local cell the commit's lake mask has wet, W is that lake's level from the commit's basin table. The masks and the tables SHALL be read under the commit the layer and the rivers are read under. A lake's body id SHALL be `(1 << 60) | (face << 32) | index`, the face and index of its basin table entry: never the sea's id, never with bit 63 (the bake's labels). The liquid is the sea's.

Verify: A
Status: active
Source: Architect 2026-11-11 (item 15 PR 4 decisions), lead 2026-11-12 (E1), CON-22

#### Scenario: A fixture commit with one lake
- **WHEN** every core cell of the commit's tiles is read
- **THEN** a wet cell of the mask answers the lake's face, index and level, every other cell, a tile the commit does not hold and a cell outside the face are dry

#### Scenario: Body ids
- **WHEN** a lake body is formed for any face and index
- **THEN** it differs from the sea's, has bit 63 clear and gives back its face and index

### Requirement: REND-065 The water pass draws a lake node only where the lake source holds the water
The water plan SHALL give each lake node (REND-058) a mask of its samples, each read over its footprint (REND-069) of the lake source: the commit's baked water, the cells its live flood added (GEN-204) and the commit's bowl whole (GEN-167). A node none of whose samples is in the source, dilated by REND-072, SHALL carry no water, and, when the plan has the height field, a tile whose samples are in the source (read undilated: only a node's mask is dilated, REND-072) SHALL carry the lake though none is baked wet.

Verify: A, C
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B), REND-072; architect 2026-11-11 (item 15 PR 4 decisions), lead 2026-11-13 (E1), lead 2026-12-02 (S-Erosion-6 E5: live-editable lake shores), lead 2026-12-03 (E5 follow-up: the live flood over edits, option A2), lead 2026-12-05 (the regression of #1818: the bowl is served again; owner's frames 55698, 7317, 19035), REND-058, REND-061, GEN-167, GEN-204
Detail:
- The water pass SHALL discard a lake node's fragment where the interpolated mask is under one half; the sea has no mask.
- The live terrain decides where water stands: it is drawn where the level is above it.
- the masks share the river coverage atlas (REND-061 layout), in the slots after the rivers'; a mask with no slot left is drawn without it and counted in the frame stats; the masks are part of the plan's text form
- the lake source of the viewer is `LiveLakes`: the commit's baked wet mask, the flood of the items in the definition (`WorldTerrain::refresh_flood`, called after `set_definition` and when the viewer starts) and the commit's bowl (codec 4, GEN-167) whole in `bowl_at`; the baked wet mask is dry where the basin lies above the level on the bake's own surface, and the live surface `B + L` can lie under the level there, so the mask covers the bowl and the per-fragment test (`W - h > 0`) decides where water shows; a mask of the baked water and the flood alone cut the water and the tint along the cells of the mask (frames 55698, 7317, 19035, the regression of #1818)
- an item edit (STRM-026) makes the water plan forget what it holds of the tiles it changed (the lowest bound of the height cut, the water answer, the masks), so the next plan asks again: a dug bay is planned and floods, a raised island is cut and dries; when the flood changed, grew or shrank, the answers and masks of every tile are asked again (`forget_answers`: a cell that dried may lie in a tile no edit changed), the other tiles keep their geometry and bounds
- `WorldTerrain::set_definition` grows the lakes over the touched ground itself, so an edit, an undo and a world that opens with items in its definition give the same lakes (CON-29); `LiveLakes::revision` moves when the flooded cells change
- an edit also drops every memoised lowest height bound (`forget_heights`): a tile the edit changed may no longer be resident to be named
- rivers end at the baked wet mask: a river is drawn up to the water
- the CPU water field is the water the pass draws (CON-28), up to the dilation of REND-072 (the pass can draw water up to 2 cells beyond the source where the ground is under the level, the field answers the source): the lake producer, given the live surface `B + L` (the viewer's plan gives it the frame's field, edits included), answers wet where the source holds the cell and the surface is under the lake's level, so a dug bay is wet and a raised island dry on the CPU too; without a surface it answers the source's cells. The tiles' water books, filled by the tile jobs, hold the source's cells at the time of the job
- a tile planned from a cell the source holds but no baked sample holds the source's liquid (`LakeMaskSource::liquid`, the sea's `body.<n>.sea.liquid`, WDEF-006; the water of the Earth table for a source that gives none), so a world whose table has no id 0 plans

#### Scenario: A mask
- **WHEN** a node of 8 cells, one cell a sample, over the cells 24 to 32 of a 64-cell face is masked for a lake whose source holds the first half
- **THEN** every sample is in the mask, the last column through the dilation of REND-072 (its nearest cell lies in the other half, 2 cells from the lake)

#### Scenario: The plan
- **WHEN** a lake everywhere is planned with a source set everywhere, with one set nowhere, and the sea with either
- **THEN** every lake node has a mask, the empty source leaves no node, and the sea's nodes have none

#### Scenario: A flooded bay
- **WHEN** the baked water is dry where a bay was dug, and the live flood holds the bay's cells
- **THEN** a tile over the bay carries the lake though no sample of it is baked wet, and its mask is the flooded cells and the 2 cells round them (REND-072)

#### Scenario: The bowl
- **WHEN** a lake's bowl holds basin cells above its baked water and a node lies over them
- **THEN** the node carries the lake and every sample over the bowl is in its mask, up to the bowl's rim and the 2 cells of REND-072 beyond it, and not farther

### Requirement: REND-069 A lake node's mask covers the footprint of each sample
A lake node's mask sample SHALL be wet where the nearest probe of its footprint that finds any lake finds this lake, and its own nearest cell is not another lake's: the footprint is the square of one sample spacing round it widened by `LAKE_MASK_DILATE_CELLS` (REND-072) cells on every side, probed at up to 12 x 12 cells spaced by a twelfth of it (a cell where the footprint is 12 cells or less), each read at its nearest cell clamped to the face. A lake narrower than the probe spacing can still be missed.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-1 side track; owner's E3 run A, frame 32364), REND-058, REND-065; owner 2026-12-06 (S-Erosion-8 E4, option B), REND-072
Detail:
- The nearest probe is the one with the least squared offset from the sample, counted in probe steps (an exact integer, so probes mirrored about the sample tie exactly), then the lower face and index.
- At a coarse node a sample whose own nearest cell is this lake's is its own, with no probe compared.
- A node whose samples are at most one cell apart SHALL probe the cells within `LAKE_MASK_DILATE_CELLS` of the sample's nearest cell, one cell apart.
- A wet sample only widens the area the water pass may draw: it still draws water where the lake's level stands above the terrain (REND-065).

#### Scenario: A narrow lake at a coarse node
- **WHEN** a lake 10 cells wide lies between two samples that are 32 cells apart, and again with samples one cell apart
- **THEN** the two samples whose footprints hold it are wet (when another lake's probe is nearer to a sample, that lake owns it) and no sample farther than half a spacing plus the dilation from it is, and the fine node reads each sample at its nearest cell and the 2 cells round it

### Requirement: REND-070 The terrain tint is the height above the sea's level
The terrain pass SHALL tint the ground of both lit fragments by its height above the sea's level, whatever the water pass records. The tint SHALL read neither the water pass's node records nor the lake mask, so no node edge, mask edge or record boundary cuts the tint; only the surface material's liquid term (REND-092) reads them, gated by the water pass's own draw predicate. The water pass alone draws a lake's water over ground the live terrain puts under the lake's level (REND-065).

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option D; owner's frames 4604 and 11912), lead 2026-12-11 (S3, owner's I1/I2; a downstream fix by the fix-at-source rule's reason: lakes are live (GEN-204 flood, LiveLakes), so the baked fill channel cannot hold them, and the water pass's mask is the live answer, REND-065), lead 2026-12-05 (the regression of #1818: the lake-level tint cut green land and sand along node edges; owner's frames 55698, 7317, 19035), REND-030, REND-065, CON-07, CON-28
Detail:
- the terrain shader takes `in.height - g.extra.x` (the sea's level) for the shading and the detail of both lighting paths; the water pass's per-node record, the lake mask function and the draw predicate (`water_drawn`) are declared once in the terrain shader's head; the tint reads none of them (the lit tail and the atmosphere path name none), the surface material's lake term reads the record under the predicate
- the tint of ground under a lake's level that the water pass covers shallowly, or not at all, is the sea-level tint (green land stays green where the lake is shallower than the water's transparency); a tint against the lake's own level, continuous at a mask edge, is a separate decision of the owner
- history: #1818 tinted a lake node's ground against the lake's own level where its mask was wet and gave ground under the sea's level the sea-level height where the mask was dry or the node had no record; that cut the tint along the cells of the mask and the nodes of the plan

#### Scenario: Ground between the stripes
- **WHEN** a lake's mask is wet on diagonal stripes over ground under the level, with the surface material off
- **THEN** every pixel the water pass draws no water on is the pixel of the same frame without the water plan: no cut along the stripes

### Requirement: REND-071 The frustum cut keeps the water of a lake above a bed the view does not see
The frustum cut of the node selection SHALL keep the water of a lake that stands above a bed the view does not see. A field names the water level the cut keeps per tile (`HeightField::water_cull_level_at`, by default its one level, ATMO-016): the volume of a tile whose terrain lies below it reaches up to it, for the frustum test only. The viewer's world names the highest of the sea's level and the levels of the lakes that have water within the tile's cap, the live flood (GEN-204) included; a cap of 0.01 rad or more names the highest level of any lake, so the level nests with the cap (LOD-012). A field with no lake keeps the sea's level.

Verify: A, C
Status: active
Source: Lead 2026-12-04 (the design, four points); owner 2026-12-04 (`decision: E3 = water over masked ground`; frame-25415, "culling too aggressively"); ADR 0134, ADR 0053 point 3, REND-065, GEN-204, LOD-012
Detail:
- a water node exists only for a terrain-plan node, so a node the cut drops has no water; a lake stands at its level up to hundreds of metres over its bed, and a camera over it sees that water in rows whose bed lies outside the view (frame-25415: 313 m over the bed, the level 142 m over it: whole nodes without water, the ground below the level showing along node-aligned edges)
- `LakeMaskSource::highest_level_in(face, i0, j0, i1, j1)` gives the highest level of a lake with water in a box of cells; `LakeCull` asks a face only when the cap can meet it (the centre lies within the cap's radius of each of the face's four bounding planes, so the faces of an inner cap are faces of an outer one and a cap across a face edge is covered on both faces) for the box of cells round the centre in that face's plane (clamped to the face), as wide as the cap's radius in cells where a cell spans half the nominal angle, and a cell; a box of an inner cap lies inside that of an outer one; the default `highest_level_in` and `highest_level` sample (a stub's may miss a narrow lake), every source of the viewer reads exactly
- the commit's lakes (`CommitLakes`) answer per mask tile from a level read once; `MultiLakes` by the region that owns the tile; `LiveLakes` adds the box of the flood's cells of each lake (`FloodOverlay::highest_level_in`), so a node over a channel dug far from the baked water is kept; the highest level of the source (basin tables) bounds a cap too wide to look up
- the selection cache is keyed by the lakes' identity (`HeightField::water_cull_key`: the commit's id); the live flood's revision (`water_cull_revision`) drops only the cached tile volumes, so origin heights and footprint hashes stay (STRM-034); a read error keeps more, never less (the field names water up to its greatest height for that cap, finite, and the error is printed once), and so is the one exception to nesting: a cap whose read fails may name a higher level than an enclosing cap whose read succeeds
- the threshold of 0.01 rad is a calibration of cost, not of correctness: the box a narrower cap asks for is as wide as the cap in cells (about a hundred cells at the bake's 16384 cells per face), and the level nests for any threshold, so it is set where the box scan stops paying against the source's one highest level and is expressed in cells where the bake's cells per face change
- the level is only for the frustum test: heights, bounds, distances and morph intervals are unchanged, and a field with no lake plans exactly as before

#### Scenario: A deep lake under a camera looking down
- **WHEN** a camera 170 m over a lake whose bed lies 140 m under its level looks 12 degrees down, with and without the lake's level named to the cut
- **THEN** with it every pixel of the lowest rows whose ray meets the water is in a selected tile and is drawn as water, and without it some are not

#### Scenario: A dug channel far from the baked water
- **WHEN** a channel dug from a lake's edge floods 12 cells out
- **THEN** a cap at the channel's far end names the lake's level, before the edit and after the edit is undone it names none, and ground beside the channel names none

#### Scenario: Nesting
- **WHEN** random caps and random caps inside them are asked for the cut level of a field with lakes
- **THEN** the level of the inner cap is at most that of the outer cap

### Requirement: REND-072 The lake mask is dilated for the render, so shores and islands are cut by the surface
A lake node's mask (REND-065) SHALL hold a sample when a cell within `LAKE_MASK_DILATE_CELLS` cells (Chebyshev) of the sample's nearest cell is a cell of the lake's source (the baked wet cells, the live flood's cells and the commit's bowl), whatever the cell's height, for the lake masks of the plan only; a sample whose own nearest cell is another lake's is not this lake's, and at a node whose samples are at most a cell apart the lake of the nearest source cell within the dilation owns the sample.

Verify: A, C
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B with the render-mask dilation: render only, the halo's wet set unchanged), lead 2026-12-06 (the shore-edge test: the dry rectangles inside B's lakes are cut along the cell mask's edge), REND-065, REND-069, GEN-205
Detail:
- The water pass keeps its test: it draws the lake where the level stands above the terrain (`W - h > 0`), so the shore and an island are cut by the surface at sub-cell precision and not by the cell edge of the mask.
- The halo of GEN-205 and the CPU water field read the undilated source: the dilation SHALL add nothing to the halo's wet set, which equals the bed-aware wet set (GEN-214) with and without the dilation.
- The halo does differ from main's where the bed adds water: bed cells are real water and the halo reads them as wet, like any lake cell.
- the evidence: B's islands (ground 0.05 to 29 m above the level) draw as dry rectangles because the mask holds only the cells under the level and the cells round an island are not lake; a mask dilated by 2 cells (render only) turns them into round islands with foam rings, with no shader change; one cell with no height limit (+17,108 cells at piedmont) leaves an angular peninsula whose outline is in the ground surface, not in the mask
- `LAKE_MASK_DILATE_CELLS` is a constant of the render, 2 (the peninsula test of 2026-12-06 named it: 2 cells turn the rectangles into round islands, 1 cell with no height limit leaves the peninsula; sheets `lanes/digest/sprints/S-Erosion-8-e4e/lc-sheets/b-preview/`); it is a whole number of cells of the lake grid (L cells), not metres, since the mask's sample is a cell of the commit's grid
- the dilation widens only the area the pass may draw (REND-069): a dilated cell with the ground above the level draws nothing; a dilated cell next to the level's edge draws the level plane where the surface is under it
- the dilation is made in `node_lake_mask`, the one place the plan builds a node's mask samples; the source itself is not changed, and the CPU water field and the halo read the source as it is, so the flags the halo reads are bit for bit those of the baked wet cells (bed cells included) and the bowl, with and without the dilation (GEN-205, TEST-189); against main the halo's wet set grows by the bed, which is water
- a node whose samples are at most one cell apart reads the cells within the dilation of the sample's nearest cell, one cell apart (exact): the lake of the nearest source cell (Chebyshev distance, then the lower face and index) owns the sample, so a dilation never draws one lake's level plane over another lake's ground; a coarser node probes its widened footprint and the lake of the nearest probe that finds any lake (the least squared offset in probe steps, an exact integer, then the lower face and index) owns the sample, except that a sample whose own nearest cell is this lake's is its own (the spacing square plus the dilation on every side, at most 12 x 12 probes, `MASK_PROBES`, so a footprint of up to 12 cells, a spacing of up to 8, is read cell by cell as one of up to 8 cells was before): exact up to a spacing of 8 cells, approximate beyond (probes more than a cell apart), and a sample whose own nearest cell is another lake's is not this lake's
- the CPU water field (CON-28, REND-065) reads the undilated source: where the ground is under the level within 2 cells of the source and not in it, the pass can draw water the field calls dry; the difference is at most 2 cells wide at a shore, presentation only (no other reader takes the node masks: the halo, the field and the editor's flood read the source), accepted by the owner's decision (render only)

#### Scenario: An island in a lake
- **WHEN** a lake node's mask is read over a lake with an island 3 cells across whose ground stands above the level
- **THEN** the cells round the island are in the mask, the water pass draws the level plane there, and the island's shore is where the terrain meets the level

#### Scenario: The halo
- **WHEN** a lake source with an island is read as the halo and the CPU water field read it (`window_flags`), and a lake node's mask is made from the same source dilated
- **THEN** the source's flags are unchanged by the dilation (the island's cells are dry in them); a bed's cells are wet in the baked flags the halo reads, like any lake cell

### Requirement: REND-068 The lit paths shade with the cell's bilinear texel normal
The compact renderer's lit fragment stages (the lit and the lit-with-atmosphere views) SHALL shade a fragment with the bilinear interpolation, at the fragment's tile coordinates, of the stored normals of the 4 texels of its cell, normalised (`tile_normal`), blended with the parent's normal by the morph factor (REND-078), so that the shading of the ground does not depend on the direction of the cell's triangulation (the `a-c` split of `grid_indices`).

Verify: C
Status: active
Source: Lead 2026-11-24 (#200; the viewer mesh split note, option c1; G3-9), spikes #184g, REND-016, REND-009, ADR 0062, REND-078
Detail:
- the fragment's cell is `(floor(u CELLS), floor(v CELLS))` of its tile coordinates `aux` clamped to the tile, the last row and column taking the cell of the highest index; the weights are the fractional parts; the normals are the slot's texel normals as the vertex stage decodes them (GEN-025);
- a previewed node (REND-033) keeps the vertex normal, which carries the preview's slope;
- the debug stage (`fs_view`: modes 1 to 8 and relief) keeps the interpolated vertex normal, so its pictures stay bit-identical; the lit-stage overlays (VIEW-014 tiles and mesh, VIEW-044 stale, the region tint) tint the lit colour and change with it;
- the reference renderer (ADR 0062, REND-031) has no lit path: its `tile_normal` returns the interpolated vertex normal only so that the shared shader tail compiles, and a lit plan never reaches it;
- unchanged: the triangulation, the mesh and its keys, the pools and the morph (REND-009, REND-014); the slot layout grew by the parent block (GEN-025); no planet radius enters the shader (CON-11).

#### Scenario: A scarp across the diagonal
- **WHEN** a smooth scarp through the centre of a face is lit by a low sun across it, once at 45 and once at 135 degrees to the tile grid, and the 135-degree picture is turned back by a quarter turn
- **THEN** the two pictures agree within TEST-153's bounds on the lit stage, and the lit-with-atmosphere stage's mean difference is within its bound

### Requirement: REND-046 The frame's height clipmap plan
`planet_frame::clipmap` SHALL decide, GPU-free, the height clipmap of a frame: the five parts of the Detail table.

Verify: A
Status: active
Source: ADR 0085 points 2 and 3, SPIKE-56 finding 2 and P2, CON-03, CON-11, STRM-015; owner 2026-12-27 (stalls when the shadow map updates)
Detail:

| Part | What the plan holds |
|---|---|
| levels | `CLIPMAP_LEVELS` nested square levels of `CLIPMAP_TEXELS`^2 texels around the anchor (the camera's ground point in its tangent frame, kept in f64), each level's texel twice the last's, each centre snapped to its own texel grid and addressed toroidally |
| tiles | per level the resident tiles of R that cover it, the finest available per region |
| blocks | per tile one or more blocks (a tile whose footprint is too curved or too large for one map is split), each with an affine map from clipmap texels to the tile's `(u, v)` and the coefficients `c0 + c1 x + c2 y + c3 (x^2 + y^2)` of the sphere's drop in the anchor frame, both fitted in f64 and handed over tile-local f32 (CON-11) |
| covers | per block the box of its texels that can lie in its tile: it holds every texel the gather's f32 map puts inside the tile (within a quarter texel of its edge) |
| dirty rectangles | the dirty rectangles of the frame (tiles landed, evicted to an ancestor or refreshed, strips uncovered by a scroll, the reach of each preview stamp) |

- the anchor's reach is the farthest the camera may be from the anchor, along an axis of the plane; beyond it, and when the finest texel changes, the clipmap re-anchors, which rebuilds every level in one frame:

| Bound | Value |
|---|---|
| reach | the larger of a quarter of level 0's extent and the smaller of the next two |
| `REANCHOR_EXTENTS` | 4 extents of level 0 |
| `REANCHOR_RADIUS_SHARE` | 1/1536 of the body's radius (4.1 km on a body of 6,371 km: the camera's vertical leans 0.04 degrees against the anchor's) |

#### Scenario: Mapping and drop
- **WHEN** the plan is made for a camera over a face corner and over a face centre
- **THEN** every block's affine map lands within 1/8 texel of the f64 projection at its corners and centre, and its drop coefficients reproduce the f64 sphere's drop within the larger of 1 mm and a 1024th of the level's texel, plus the f32 rounding of `c0`, and every texel of every window where R holds a tile is covered by a block of the finest resident tile no finer than the level's texel

#### Scenario: Scroll
- **WHEN** the camera moves by three texels of level 0, by half of level 0's extent, and beyond the anchor's reach
- **THEN** the first two keep the anchor, the first dirties only the uncovered strips of the levels whose snapped centre moved, and the third re-anchors and dirties every level

#### Scenario: Same input, same plan
- **WHEN** the plan is made twice from the same R, camera and preview list
- **THEN** both plans are equal, and a tile finer than a level's texel is replaced in that level by its resident ancestor

#### Scenario: Covers
- **WHEN** plans are made over a face centre, a face edge, a cube corner and a common place
- **THEN** no block has a texel inside its tile and outside its cover, and the covers hold less than 1.5 times the texels inside the tiles

#### Scenario: A distant anchor
- **WHEN** the camera reaches the end of the anchor's reach in one step and in several
- **THEN** the blocks are the same, their maps and drops hold the tolerances of the first scenario, and every window is covered

### Requirement: REND-047 The clipmap gather applies the frame's preview stamps
A compute pass SHALL write each dirty rectangle of each level from the tile slots (the compact heights over the biquadratic base, as the vertex stage reads them), bilinear in `(u, v)`, minus the tile's drop, into an `R32Float` array texture, and SHALL apply the frame's preview stamps exactly where the vertex stage applies them (REND-033, REND-045), with the same WGSL stamp function.

Verify: C
Status: active
Source: ADR 0085 point 2, SPIKE-56 finding 2 and P5, REND-016, REND-033, REND-045
Detail:
- It SHALL then rebuild the max-height mips of the touched region, each texel the maximum over the 3x3-dilated footprint of its parent's texels.
- Where blocks overlap, the finest block (the last in the plan's order) SHALL win whichever order the adapter runs the dispatches in, and a texel within a quarter texel of a tile's edge MAY be taken from either tile.
- The stamps are applied at plane positions around the clipmap's anchor (distances in that plane, which differ from the vertex stage's tangent-plane distances by a term of the order of the reach squared over the planet radius).
- An incremental update SHALL write the same bytes as a full rebuild of the same plan.
- A block SHALL run over the part of its cover inside a dirty rectangle, not over its whole rectangle.
- A dirty texel no block writes SHALL hold no ground, also in an update without any block.

#### Scenario: Readback
- **WHEN** a plan of 256^2-texel levels is gathered on the software adapter
- **THEN** sample texels read the tile height minus the drop within 1 mm (0.1 m on a seam texel) plus the f32 rounding of the value, and each mip texel equals the maximum of its dilated footprint

#### Scenario: Incremental equals full
- **WHEN** one tile is refreshed and its rectangle is gathered, and the same plan is gathered from scratch
- **THEN** the two textures are byte-identical

#### Scenario: Preview
- **WHEN** a preview stamp is dragged over a flagged and an unflagged stale node
- **THEN** the clipmap carries the stamp's delta over the flagged node only, as the drawn ground does

#### Scenario: Cover equals block
- **WHEN** a plan is gathered over the covers and again over the whole blocks
- **THEN** the two textures are byte-identical

#### Scenario: Ground that left
- **WHEN** every block leaves the plan and a strip of level 0 is dirty
- **THEN** the strip holds no ground and every other texel keeps its height

### Requirement: REND-048 The coarse max-height cube
A cube of 6 x 512^2 `R32Float` texels with max mips SHALL hold, per texel, the maximum height of the floor tiles (levels 3 and 4, LOD-011) over it, rebuilt only when a floor tile changes; a ray that leaves the outermost clipmap level SHALL continue in it.

Verify: C
Status: active
Source: ADR 0085 point 4, SPIKE-56 finding 4 and P3

#### Scenario: Max, not mean
- **WHEN** a floor tile holds one peak 2 km above its surroundings
- **THEN** the cube texel over it reads the peak's height, and a ray beyond the clipmap grazing that height is shadowed

### Requirement: REND-049 The shadow march
A compute pass SHALL compute, at half resolution, for every pixel with a depth, a sun visibility in [0, 1] by marching from the receiver toward the sun over the clipmap and the coarse cube: a texel walk (DDA) with max-mip skipping, on the finest level whose window holds the point with a margin of two texels, positions camera-relative f32 in the anchor frame; the march is at most 1,000 km long: there an f32 anchor-frame position has a step of 0.0625 m, the drop term `c rho^2` (78 km) is exact to 4 mm, and the straight ray is first-order accurate (a slope error of about 0.08 at 500 km under a 45 degree sun, which grows beyond).

Verify: A, C
Status: active
Source: ADR 0085 points 1, 3 and 5, SPIKE-56 findings 1 and 3 and P1, CON-11, ADR 0090 (the drop coefficient `1 / (2 R)` as an f32 uniform for the horizon test and beyond the clipmap); owner 2026-12-27 (the march's work; findings of the CPU model)
Detail:
- A sun below the receiver's geometric horizon SHALL give 0 without a march.
- The visibility SHALL take a penumbra from the smallest `(ray height - terrain height) / distance` along the march, mapped across the sun's disc (0.267 degrees radius), searched to 2 km.
- The sphere's drop SHALL arrive as one precomputed f32 coefficient `1 / (2 R)` applied to anchor-relative distances, and the WGSL SHALL hold no planet-radius value (CON-11).
- A receiver SHALL not shadow itself: the ground box is lowered by half a texel over the first four texels.
- A coarse cell that reaches past its level's window SHALL be walked in its parts.
- Beyond the outermost level the march SHALL continue in the cube with strides of 3 % of the distance (at least the outermost texel), sampled at mips whose dilated texels span the stride, and at mip 0 in quarters within one texel of a face edge.
- Beyond the 2 km search only the sign of the clearance counts.
- A march that reaches its step limit (2,048 clipmap steps, 256 cube strides) keeps the penumbra found so far (a known light leak at relief beyond the budget; the step count is reported).
- A ray that climbs above the highest ground it can meet ends its march, inside the penumbra search not before its clearance over that height reaches the sun disc's; the coarse cube continues the march up to that point.
- The highest ground a ray can meet is the largest of these, and at most the world's highest terrain of the frame (the field's maximum plus the bounds of the frame's preview stamps):
  - the highest ground in the clipmap in this frame and the two before it (the top mips): a ray still meets a cell whose ground came down, whose history is rejected in the frame of the change and the next one (REND-050);
  - the world's highest terrain less the sphere's drop at the nearest edge of the outermost window;
  - the camera's height, or the sphere's surface for a camera under it, and, where the camera is farther from the anchor than from its horizon, the lean of its plane by the difference over the clipmap's farthest corner (the ground the horizon cut left out of the clipmap lies below it).
- A limit: a tile the gather found not resident leaves a hole in the clipmap until it lands; ground there that is higher than all of these casts no shadow in those frames.
- After a step the ray SHALL be in the cell past the border it crossed, also where its f32 position still lies before that border (a ray that hardly moves along an axis, far from the anchor), and at any texel size, also where the quotient of border and cell rounds.
- The height is raised by the sun disc's tangent over 0.75 of the outermost level's texel: a step judges its clearance half a texel's diagonal further on.
- Below a 5 degree sun (back above it from 5.5 degrees) the march SHALL run at quarter resolution, a ray per 4x4 pixels (owner, 2026-11-02: reduced quality to meet the speed), upsampled by the pass of REND-050.
- A pixel without a receiver and a sun straight overhead give 1.
- The ground the ray tests is lowered, as a receiver relief against self-shadowing, by half a texel of the walk's level over the first four texels and by one texel of the receiver's own level, falling to nothing over 16 texels of that level: the rendered surface is the tile mesh and the clipmap holds the lattice as boxes a texel wide, so on a flank a ray that skims the slope otherwise shadows its own receiver in contour bands (shadow acne), the more the coarser the receiver's level; a feature lower than a texel is ignored near the receiver, and a shadow ends up to one texel / tan(sun elevation) early.
- A level whose window holds a point but whose texel no tile wrote is passed over for the next level that has ground there.

#### Scenario: A wall
- **WHEN** a synthetic clipmap holds a 100 m wall and the sun stands 10 degrees above it
- **THEN** the receivers within 567 m behind the wall are 0 to within one texel, those beyond are 1, and the penumbra widens with distance from the wall

#### Scenario: Low sun
- **WHEN** the sun is at 4.9, 5.2 (coming from below and from above) and 5.6 degrees, and the same frame is marched at half and at quarter resolution
- **THEN** the resolution is quarter, the previous one, and half; the quarter-resolution march has a ray per 4x4 pixels and draws the shadow of the half-resolution one within 0.05 away from the depth edges; and at 2 and 45 degrees layer 1 takes 1.5 ms (measured 1.50 to 1.54 and 1.23 on the 11-level probe); and far grazing ground (a 2 m camera, rows a third nearer than the last) stays in a wall's shadow at quarter resolution on the cut frame and after

#### Scenario: Below the horizon
- **WHEN** the sun is 1 degree below a receiver's geometric horizon
- **THEN** its visibility is 0 and the march's step count for it is 0

#### Scenario: Receivers
- **WHEN** receivers lie on flat ground (also a few millimetres under its texel sample) and on a slope facing a sun 10 degrees above it
- **THEN** every one is lit

#### Scenario: Window edge
- **WHEN** a level's window is not aligned to the mips and a wall stands in the next level just beyond it
- **THEN** a ray across the window edge is blocked by that wall

#### Scenario: Cube
- **WHEN** a ridge stands in the cube across a face edge or at a corner of three faces, in line with the sun
- **THEN** the receiver is 0, and 1 without the ridge; a low sun (0.2 degrees) over flat ground ends within 600 steps

#### Scenario: No planet radius
- **WHEN** spec-lint's shader check reads the shadow WGSL
- **THEN** it finds no planet-scale constant

#### Scenario: The end of a ray
- **WHEN** steep ground below 2,000 m lies in a clipmap 524 km wide to each side, the world's highest terrain is 11,245 m, and the sun is at 60, 25, 6 and 2 degrees
- **THEN** every receiver has the visibility of the walk to 11,245 m, bit for bit, in no more steps

#### Scenario: The edge of the highest ground
- **WHEN** receivers lie at 0.9 to 1.1 times the shadow length of the highest ground of the clipmap (a wall 5 m high at 15 degrees, flat hills of 10 m at 25 and 100 m at 60 degrees)
- **THEN** each has the visibility of the longer walk, bit for bit

#### Scenario: Ground that came down
- **WHEN** the wall that is the clipmap's highest ground and shades every pixel is removed
- **THEN** every ray is flagged as changed in that frame and the next one, and every pixel is lit at once

#### Scenario: Along an axis, far from the anchor
- **WHEN** a camera 4,096 m from the anchor on both axes sees ground behind a wall 100 m high, the sun stands at 15 degrees within 0.06 degrees of a grid axis, and receivers lie within 2 cm of a texel's border; the same at a texel of 1.193 m, 1,024 to 4,096 m from the anchor
- **THEN** every receiver is in shadow and no ray takes more than 200 steps

### Requirement: REND-050 Upsample and temporal accumulation of the shadow
A pass SHALL reconstruct the half-resolution receivers from the depth buffer (the nearest of each 2x2 pixels, camera-relative f32 in the anchor's tangent frame), the march SHALL run over them, and a pass SHALL bring the half-resolution visibility to full resolution by a depth-aware 4-tap upsample (a tap on another surface counts for little: its weight falls with the relative depth difference) and accumulate it over frames: reprojection with the previous camera, a clamp to the 3x3 neighbourhood, a history weight of at most 0.8, history rejected where the march crossed a clipmap cell that changed this frame or the last and after a camera cut.

Verify: C
Status: active
Source: ADR 0085 point 5, SPIKE-56 finding 6 and P1
Detail:
- The changes are kept in a per-level generation texture of 8x8-texel cells with a max mip chain, so a march step of any mip reads the one generation cell that holds it.
- Below 5 degrees of sun, half of the half-resolution rays SHALL be marched each frame in a checkerboard and the other half taken from history; the first frame and a camera cut march every ray.
- A limit: the reprojection sums positions from the anchor in f32. At 4 to 5.8 km from the anchor (REND-046) a point 1.7 m from the camera is looked up to 0.18 pixels aside, against 0.011 at 256 m (a calculation).

#### Scenario: Receivers and edges
- **WHEN** a frame of flat ground with a sky band and a ledge over its right half stands in the shadow of a wall the ledge clears
- **THEN** the receivers lie where the depth puts them (within 0.05 m), a sky pixel has none, and the upsample keeps the ground at 0 and the ledge at 1 on both sides of the depth edge (within 0.02)

#### Scenario: Changed cells
- **WHEN** a generation cell on every ray's path is marked changed, and then one that no ray crosses
- **THEN** the first flags every march and the second none

#### Scenario: A dragged stamp leaves no ghost
- **WHEN** a plateau stamp is dragged 1.5 km a frame for 3 frames with temporal accumulation on and off
- **THEN** the shadow of the last frame is the same in both runs within 1/255 outside the upsample's edge pixels

#### Scenario: The spread fills
- **WHEN** the sun is at 2 degrees and the camera is still
- **THEN** every half-resolution pixel is marched within 2 frames, a still scene's shadow does not move while it fills (within 1/255), and a camera cut marches all of them in the next frame

#### Scenario: A cut voids history
- **WHEN** the scene changes and the frame is a camera cut
- **THEN** the shadow equals the first frame of a fresh resolve of that scene

### Requirement: REND-051 The shadow is applied before the aerial perspective
The lit terrain pass SHALL write its direct-sun radiance, unshadowed, to its own target (`sun-direct`) and the rest to the scene target; a `shadow-apply` pass SHALL add `shadow x sun-direct` to the scene target directly after the terrain pass, before the water pass copies the scene and before the aerial perspective; the water pass SHALL take the same visibility for its sun terms. Views without a sun term (debug views, tints, overlays) SHALL write the scene target only. J's shadow view SHALL draw the visibility as grey. The debug path SHALL be unchanged.

Verify: C
Status: active
Source: ADR 0085 point 6, SPIKE-56 finding 3, VIEW-054

#### Scenario: Lit and unlit
- **WHEN** a lit frame is drawn with the visibility forced to 1 and to 0
- **THEN** the first equals the frame without shadows and the second carries no direct sun on terrain and water, and the debug views' goldens do not change

### Requirement: REND-052 Layer 1 costs at most 1.5 ms of GPU at 1440p
At 1440p on the reference machine, the clipmap upkeep, march, upsample and temporal pass together SHALL cost at most 1.5 ms of GPU time per frame (median) at each pose of `perf stream shadow-layer1` (hills and flat-lowland (m9r2) at 300 m and 30 m, midday, sunset and a 2-degree sun; poses files in `docs/tools/poses/shadow-layer1/`), measured by GPU timestamps around the five resolve passes at a settled pose (the upkeep of a settled pose is nil; the one-texel scroll is its own item), median of 41 waited frames after 8 warm-up frames, under the clock floor (ADR 0036).

Verify: C
Status: planned
Source: ADR 0085 Consequences, ADR 0083, BUDG-002, SPIKE-56 P1, ADR 0087

#### Scenario: The verdict
- **WHEN** a pose's layer 1 passes take 1.6 ms and another's 1.4 ms
- **THEN** the first fails and the second passes; a pass within 5 % of the budget measured under load is not a verdict (ADR 0087)

### Requirement: REND-053 The shadow is the same on every run of an adapter
The clipmap gather, the coarse cube, the march, the upsample and the temporal pass SHALL use no order-dependent reduction, so that one adapter draws the same shadow bytes on every run of the same frame sequence. The march, the upsample and the temporal pass SHALL use no atomics. The gather's only atomic is the integer `atomicMax` of its owner pass (REND-047): the owner of a texel is the maximum block index that covers it, and a maximum over integers does not depend on the order in which the dispatches run. Goldens are kept per adapter (ADR 0061).

Verify: A, C
Status: active
Source: ADR 0085 point 9, CON-14, ADR 0061, ADR 0090 (the gather's integer `atomicMax` owner pass)

#### Scenario: Twice
- **WHEN** the same three-frame sequence is drawn twice on the software adapter
- **THEN** the shadow targets of both runs are byte-identical, and the march, upsample and temporal WGSL contain no atomic operation

### Requirement: REND-073 The material bench draws synthetic terrain through the production ground path
`test-render --scene material-bench --poses FILE --out-dir DIR` SHALL draw a synthetic field through the production tile, lit and atmosphere path over the seed-only world, with no store, bake or world file. The field SHALL be a pure function of the direction with five features at fixed places (`pad`, `cone`, `cube-edge`, `lod-step`, and `lod-step-rough`, the ramp with relief down to 16 m), a climate block at sea level (GEN-220) and driver and channel blocks that vary across the features; `lod-step` SHALL span the snowline; the height bounds SHALL be sound and monotone (LOD-008, LOD-012). Each `[[pose]]` names its `feature`. The run SHALL write one PNG per pose, `bench.txt`, `nodes-<pose>.txt` and, when the poses file asks, `<pose>-levels.png` (the plan's level colours).

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1, order and the `lod-step` span), epic ground-textures O1 (`docs/epics/ground-textures.md`), TEST-050, REND-016, GEN-021
Detail:
- features (`materialbench::FEATURES`, latitude and longitude in degrees): `pad` (20, 10) a flat disc of 2 km radius, 220 m above the plain, skirt 400 m; `cone` (20, 14) 3 km radius, 1,500 m, constant slope, rounded apex of 150 m; `cube-edge` (0, 45) a ridge of 500 m and 700 m width along the plane x = y, across the edge of faces 0 and 1; `lod-step` (35, 100) a ramp of 4,800 m over 40 km to the north, 30 km across; `lod-step-rough` (35, 130) the same ramp plus 8 directional waves of 2,000 m wavelength halving to 16 m, amplitude 1.2 % of the wavelength, under the ramp's windows (SPIKE-157); the plain is 80 m;
- the field is a `HeightField` with its own implementation id, `VERSION` and channel identity (a change of its output raises `VERSION`); its climate is `height_climate` (the block at sea level, GEN-021, GEN-220), and the fragment's lapse with the field's heights makes the ramp cross the snowline; its channels (soil, drainage area, fill, erosion) are periodic in the east and north distance, with whole periods round the circumference (no seam at the antimeridian), every sample present;
- the field is the plain, exactly, farther than 100 km from every feature (the ramp's plateau fades out between 50 and 70 km of its anchor);
- the height bounds are the sum of each feature's bounds from the distances of the cap to the feature (every term is monotone in the distance it reads);
- the plan of every committed pose reaches level 13 or finer: a cell of the finest tile near the eye is under the 6 px tolerance at 1440p for an eye from 1.8 m to 9 km;
- every committed pose's plan has level steps;
- the top-level key `level_mask = true` of the poses file writes `<pose>-levels.png` for each pose: the same plan drawn on the debug path with the colour of each node's level, for the seam statistic of SPIKE-157; and `<pose>-tiles.png`: the colour of the level plus 30 times the parity of the node's tile (`x & 1`, `y & 1`), which tells a tile edge of one level from the inside of a tile;
- the poses file is `capture-stills` (TEST-050) with the key `feature`, which anchors the pose in place of `[place]`; a pose without it, an unknown feature or a repeated pose name is refused with the list of valid names; `[look]` of the file is the look override of the run (ground detail is off unless the file turns it on);
- `bench.txt` per pose: feature, size, eye latitude and longitude, eye height, heading, pitch, sun hour, node count, minimum and maximum level, number of level steps (a fine tile with a coarser neighbour across an edge);
- the world is `WorldTerrain::of_options`: it names the sea and the body and holds no bake; the plan's field is the bench; ground detail (LOOK-009) is the production shader's;
- not a measurement: the run says so and has no gate, no timestamps and no log; out of scope: the editor's look reload, the compute-entry oracles (REND-074).

#### Scenario: A pose on the lod-step
- **WHEN** the scene runs with a poses file whose pose names `lod-step`
- **THEN** one PNG of the pose's size, a `bench.txt` row and a `nodes-<pose>.txt` of the plan's nodes are written, and the field's heights along the ramp pass the snowline

#### Scenario: A pose with no feature
- **WHEN** a `[[pose]]` has no `feature` or an unknown one
- **THEN** the run refuses the file and names the features that exist

### Requirement: REND-074 The ground shading's functions run from compute entries and agree with their f64 twins
The terrain shader's `material_weights` and the compact tile's driver and channel reads (`tile_drivers`, `tile_channels`) SHALL be callable from a compute entry of the product module and, on the software adapter and the discrete GPU, SHALL agree with their f64 twins within these bounds, declared before the oracle: the six material weights within 1e-5 absolute of `MaterialParams::weights` over the same f32 words, their sum 1 within 1e-5 or all 0; a driver or channel value within 1e-6 of its full scale (soil 8 m, moisture and insolation 1, fill and erosion 64 m) of `tile_drivers_at` and the channel decode, at every code from 0 to 255 and at bilinear positions.

Verify: B
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 order: driver decode exact to GEN-074's codes, material weights within a tolerance the spec delta sets before the test), owner 2026-12-07 (individually testable, P1 to P3), REND-025, GEN-074, GEN-126, LOOK-008; lead 2026-12-08 (S-GroundTex-2 E4: the fine-channel atlas), STRM-090; lead 2026-12-09 (S-GroundTex-3 E1), REND-079
Detail:
- bound for the weights: a response is `s s (3 - 2 s)` of an f32 quotient, each factor within 4e-7 of the f64 value; at most 10 factors multiply (about 4e-6) and the sum divides (up to about 8e-6 in all): 1e-5 absolute covers that worst case; the twin reads the f32 words of the table (`MaterialParams::as_f32`) and the inputs as f32, so only the arithmetic differs;
- bound for the reads: a code decodes as `f32(code) / 255` (soil: squared and times 8; the channels: squared and times 64), then a bilinear mix of four texels and a blend with the neutral value: a few f32 ulps of the full scale, which 1e-6 of it covers; one step of a linear code is 4e-3 of the full scale and of a square-root code at least 1.5e-5 (code 0), so a wrong code or a missed bit is over 15 times the bound;
- no case is excluded from the comparison of the weights: a product that underflows in f32 where the twin's does not is a fault of the shader;
- the probe layout: the module of `compact_terrain_shader(32)` plus compute entries, the Globals uniform (binding 0) for the table, one block slot and one tile reference (groups 1 and 2) for the reads; the entries call the shader's own functions, never a copy (the frozen first form of the atlas read, `atlas_cells_e4`, is the reference of REND-079, not a function under test);
- cases: the weights over random inputs of every input's range, over inputs on a curve's `lo` and `hi`, and, for a table with no interval (every pair equal), every weight exactly 0; the drivers over all 256 codes of each channel at a texel's centre and over bilinear positions of a 9 x 9 block whose words the test draws;
- not tested here: `ground_detail` (it needs a pixel footprint; its function oracle is a later requirement), the endpoint views, any picture.
- the atlas read (STRM-090, `probe_atlas`): `atlas_cells` (the plane's bilinear read of a node's slot, each texel decoded to metres before the mix, and the blend of the fine read and the parent's block quadrant by the morph factor) and `tile_channels` over it agree with the f64 twin within 1e-5 of the full scales (deposit 451.6 m, fill 256 m, erosion depth 1,024 m), at every code, at cell centres and between them, at morph factors 0, 0.25, 0.5 and 1 (at 1 the twin is the quadrant's read, REND-079); `tile_drivers` and `tile_channels` take the fragment's one atlas read (REND-079); `tile_channels` is the read's fill and erosion depth capped at 64 m (GEN-126);
- the atlas bound's derivation, declared before the cases: the codes decode exactly in f32, the mix adds a few roundings (6e-8 relative each), and the cell position `uv n - 0.5` of a node of up to 48 cells is f32, exact to about 4e-6 cells, which with a neighbouring cell a full scale away is 4e-6 of the full scale;
- the probe's group 0 also binds the atlas texture (binding 7) and the rain map (binding 16, REND-097; one zero node a face unless a case gives a map), and the tile references carry a slot word and a rain word per record.

#### Scenario: The weights
- **WHEN** a compute entry calls `material_weights` over random inputs and the f64 twin is evaluated over the same f32 words
- **THEN** every weight differs by at most 1e-5 and the weights sum to 1 within 1e-5, or are all 0

#### Scenario: The driver decode
- **WHEN** a compute entry reads a 9 x 9 block of driver words at every code and at bilinear positions
- **THEN** the values are within 1e-6 of their full scale of `tile_drivers_at`, and the channel values of a bilinear mix of `decode_depth` (the mix is the test's own twin)

### Requirement: REND-076 One octave of the ground detail has an f64 twin and a compute-entry oracle
The terrain shader's `gd_octave` (one octave of the ground detail: the noise and its footprint fade) SHALL agree with its f64 twin `look::detail::octave` when run from a compute entry, the value and the gradient within the bounds of the offset's domain (Detail). The octave SHALL be anchored to the world (one value for every split of a world point into an origin cell and an offset). Its gradient, in lattice units and scaled by 1 / sqrt 2 on the even salts, SHALL be the derivative of its value. It SHALL fade out between a footprint of 0.06 and 0.25 of its cell (over sqrt 2 on even salts) and be exactly 0 beyond.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-1 E1 PR 2: the ground-detail oracle), owner 2026-12-07 (P2, P3), LOOK-009, REND-074, SPIKE-157
Detail:
| domain | tile-local offset | value | gradient |
|---|---|---|---|
| near | up to 32 lattice units | 1e-4 | 5e-4 |
| far | up to 256 lattice units (8 m at shift 0) | 5e-4 | 3e-3 |

- a lattice unit is a cell of the octave, `2^shift` of 1/32 m; the offset in lattice units is `|local| 32 / 2^shift`;
- the shader's position is an f32 sum, so each lattice coordinate is off by at most half an ulp of its magnitude;
- the turned lattice of the even salts forms `q.x - q.y` in f32, one more half ulp of up to twice the magnitude: per coordinate at most `2 ulp(d) / 2 + ulp(2 d) / 2` for an offset of `d` lattice units;
- near, `d <= 32`: 7.6e-6 per coordinate; the value, whose slope is at most 3 per coordinate, is off by at most 4.6e-5 (bound 1e-4) and the gradient, whose slope is at most 12 and 9, by at most 2.3e-4 (bound 5e-4);
- far, `d <= 256` (8 m at shift 0): 6e-5 per coordinate; the value is off by at most 3.6e-4 (bound 5e-4) and the gradient by at most 1.8e-3 (bound 3e-3);
- the hash is integer arithmetic and agrees exactly;
- the cases do not compare a fade within 1e-4 of the skip threshold, where the two precisions decide differently;
- an octave past the skip threshold is exactly 0 on both;
- an octave is visible only where a pixel covers under a quarter of its cell, and at the production tolerance (6 px at 1440p) a node is about 0.15 of its distance across, so the offset of a visible octave is under about 25 lattice units: inside the near domain;
- the probe layout: the module of `compact_terrain_shader(32)` plus the entry `probe_octave`, which calls the shader's own `gd_octave` on a record of the integer cell (an exact f32 number, `|cell| < 2^24`), the fraction, the offset, the plane weights, the footprint, the shift and the salt;
- not tested here: the wrapper `ground_detail` (the node record's anchor, the `fwidth` footprint, the material sums), offsets over 256 lattice units, and any picture.

#### Scenario: One octave
- **WHEN** a compute entry calls `gd_octave` over random cells, fractions, offsets, plane weights, footprints, shifts and salts and the twin is evaluated over the same f32 words
- **THEN** the values and gradients differ by at most the bounds of the offset's domain, and an octave past its footprint threshold is exactly 0

### Requirement: REND-077 The ground baseline times every named pass at the bench's poses
`test-render --perf --scene ground-baseline --poses FILE --out-dir DIR --regions FILE` (the four regions of the bench world) and `test-render --perf --scene material-bench --poses FILE` (the synthetic bench, no store) SHALL, after the readiness gate, time each settled pose at 1440p with the clipmap shadow on, in three interleaved rounds of the product shader and the `NoMaterial` build (REND-044), 41 waited frames a round after the warm-up. For every named time they SHALL log the median of the round medians, the p95 over all timed frames and the spread of the round medians over the median, and flag a spread of 10 % or more that is also 0.05 ms or more. They SHALL print `TEXTURE_COMPRESSION_BC` of the adapter.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E2; the gate numbers on the real bench, the material bench as the second run), REND-044, REND-052, REND-028, ADR 0020, epic ground-textures O1; owner 2026-12-08 (the gate is spread under 10 % or under 0.05 ms absolute: a tone-map pass of 0.05 ms moves by microseconds; layer 1 at low sun and `scene_copy` are tracked outside the sprint), lead 2026-12-08 (D2: the software adapter's BC fact in the CI log)
Detail:
- the named times, in the log's order: `terrain` (the milestone's "raster": the one GPU pass that draws the terrain), `terrain_no_material` (the build with the material map compiled out, `MeasureVariant::NoMaterial`), `material_map`, `layer1`, `water`, `sky_view`, `aerial_perspective`, `sky_composite`, `exposure_histogram`, `exposure_adapt`, `tonemap`, `scene_copy`, `span` (the frame's GPU span);
- `material_map` is REND-044's share: its median is the median of the per-round differences (the round median of the product draw minus that of the build without the map), its p95 the p95 of the product draw's frames minus that of the build's, its spread the largest minus the smallest per-round difference over the absolute median; its frames are those of the product draw;
- `layer1` is REND-052's total: the sum of the five resolve passes of a frame;
- the spread of every time is over its absolute median, so a share near zero or negative under noise is flagged, not passed; the p95 is the nearest rank, the `ceil(0.95 n)`-th smallest;
- the flag needs both: the spread is 10 % or more of the median and 0.05 ms or more in milliseconds (the log carries `flag_spread` and `flag_floor_ms`); a spread under the floor is timer jitter on a pass of hundredths of a millisecond;
- a time the frames did not run (no water in view) is logged as absent (`null`), never as 0;
- the log holds the scene, the adapter, `texture_compression_bc`, the size, `frames_per_round`, the rounds and, for every pose, every named time with `median_ms`, `p95_ms`, `spread`, `spread_ms`, `flag` and `frames` (all its timed frames); its default file is `perf/logs/ground-baseline.json` (`ground-baseline-material-bench.json` for the bench's run), or `--out`; the run's table is printed;
- `--regions FILE` (the ready regions of the file, as the viewer opens them: VIEW-079) and `--channels on` apply to `ground-baseline`, one poses file for each region (`docs/tools/poses/ground-baseline/`, run by `run-commands.txt`); the material bench takes its poses file (`docs/tools/poses/material-bench.toml`) and needs no `--out-dir`;
- ground detail is at full strength in both runs (REND-044);
- the adapter's facts (`TEXTURE_COMPRESSION_BC`, `TIMESTAMP_QUERY`, indirect draws) are one line, `adapter facts: ...` (`GpuContext::adapter_facts_line`): a window run prints it, and the tier C hello-triangle test prints it for the software adapter with its output kept when it passes, so the CI log of WARP and of lavapipe names the fact;
- a run on a software adapter, or on any adapter but the reference GPU, is refused (ADR 0020): the baseline is a measurement, never a smoke run;
- a window run reports the machine's readiness gate, and a refusal ends it.

#### Scenario: The statistics
- **WHEN** three round medians of 2.0, 2.1 and 2.0 ms with frames up to 2.6 ms are summarised
- **THEN** the median is 2.0 ms, the p95 is the 95th percentile of all the frames, the spread is 0.1 ms over 2.0, and the time is not flagged

#### Scenario: The floor
- **WHEN** a pass of 0.05 ms has round medians 0.050, 0.057 and 0.050 ms, and a pass of 0.35 ms has round medians 0.35 and 0.41 ms
- **THEN** the first has a spread of 14 % and 0.007 ms and is not flagged, and the second has 16 % and 0.06 ms and is flagged

### Requirement: REND-075 The lit ground has endpoint views of its shading: material, shading normal and footprint
The lit terrain SHALL offer three endpoint views of the ground shading on both lit paths, appended to `ShadeView` after the existing views (indices 11 to 13; the others keep theirs): `material`, the flat colour of the dominant material of the weights (the first of equal weights; black where none is on); `normal`, the shading normal of the ground (the tile's normal with the ground detail's tilt) as `n / 2 + 1 / 2`; and `footprint`, the footprint of a pixel on the ground, 1 mm to 1 km on a logarithmic scale from dark blue to yellow. No other view SHALL change; `material` and `normal` SHALL not need the ground detail's strength.

Verify: A, B, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 PR 2: views for dominant material, shading normal, footprint), epic ground-textures O1, REND-074, REND-076, CON-18
Detail:
- the colours of the materials, in the order of the weights: rock (0.50, 0.50, 0.55), sand (0.90, 0.80, 0.40), grass (0.20, 0.70, 0.20), soil (0.50, 0.30, 0.15), scree (0.80, 0.55, 0.45), wet ground (0.10, 0.30, 0.80);
- the footprint colour is `mix(dark blue (0.05, 0.10, 0.45), yellow (0.95, 0.90, 0.20), t)` with `t` the log10 of the footprint over 1 mm, divided by 6 decades, clamped to [0, 1];
- the weights are those of the ground detail: `material_weights` over the slope cosine with the patch break-up, the height, the climate, the driver and the channel slots;
- the footprint is `max |fwidth(local)|` in metres;
- the normal is the one `ground_detail` returns, the tile's normal tilted by the detail's octaves in proportion to its strength;
- the views are written as the radiance of a surface facing the sun (`/ pi`) like the other false-colour views;
- the pure colour function exists twice: `look::shading::endpoint_view_colour` (f64) and the shader's `endpoint_colour`;
- the CPU reference `terrain_radiance` shows no material and a footprint of 1 mm for them, since the weights and the footprint are the ground detail's;
- `ground_detail` returns the weights and the footprint;
- its early return for a strength of 0 is unchanged for every other view and skipped for these three, so no other view's code path changes;
- the water pass is not changed: under these views it draws as under the views 4 to 10;
- not changed: the viewer's J cycle (five views) and the look file's view names beyond the three new names.

#### Scenario: The material view
- **WHEN** the material view is drawn over the bench's flat pad
- **THEN** the pad shows the one flat colour of its dominant material

#### Scenario: The footprint view
- **WHEN** the footprint view is drawn from 1.8 m over flat ground
- **THEN** the red channel is lower at the bottom of the frame than just under the horizon (bluer at the bottom, yellower under the horizon)

### Requirement: REND-078 The lit ground's normal is blended with its parent's by the morph factor
The lit fragment stages SHALL shade a fragment of a compact node with morph factor `m` (the interpolated vertex morph of REND-009) with the normal `normalize(mix(own, parent, m))`: `own` the bilinear texel normal of REND-068 and `parent` the bilinear interpolation, at the fragment's tile coordinates scaled to `cells / 2`, of the node's parent block (GEN-025), each texel decoded as the stored words are (GEN-019). At `m = 1` a node with a compact parent SHALL show the normal its parent tile shows at the same point. The ground detail's slope and the material weights (REND-034) SHALL read this normal.

Verify: A, B, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E2, order #218), owner 2026-12-08 (D1: option 1b at 15 bits), SPIKE-157, SPIKE-158, REND-068, REND-009
Detail:
- reads: the parent block is read only where `m > 0`, and the own texels are not read where `m >= 1`;
- the debug stage (`fs_view`) keeps the interpolated vertex normal, the vertex stage and the previews keep the stored normal, a previewed node (REND-033) keeps the vertex normal;
- the reference renderer has no lit path and keeps its `tile_normal`;
- twin: `look::shading::slot_normal` (f64) is the same function over the stored words: `normalize(mix(decode(own bilinear), decode(parent bilinear), m))`;
- bound B (compute entry): the shader's blend equals the twin within 4e-6 per component, over slots of real tiles at cells 16 and 32 and crafted slots, at `m` of 0, 0.5, 1 and others, at random positions and at the tile's edges and the cell edges of both grids; the derivation is in the header of the oracle;
- bound A, the twin on the bench's ramps (`lod-step-rough` and `lod-step`): at every level pair from 9-10 to 18-19 the lit measure (TEST-213) of the fine tile at `m = 1` and of its coarse neighbour at the same point, with one climate, differ by under 1/255 at every point read;
- bound C, the bench on the software adapter, pose `rough-mid` in the lighting view at 960 x 540: the boundary pixel pairs over 2/255 (the statistic of SPIKE-157: the jump across a level boundary of the level mask, minus the mean of the two same-side jumps, maximum over the channels) are at most 1 point more than the pairs inside a tile of the coarser level of the pair (the tile mask of REND-073 tells the inside of a tile from a tile edge), at every level pair of 30 pairs or more (the bench asserts it at 13-14 and 14-15; 11-12 and 12-13 are reported and quarantined, TEST-219);
- the control is matched by direction: the pairs along a row of the picture and the pairs along a column are counted apart and the control share is the share of the inside-tile pairs of each direction, weighted by the number of boundary pairs of that direction; a level boundary runs across the view, so almost all its pairs are pairs along a column, which jump 22 % inside a tile where the pairs along a row jump 1 % (an unmatched control is 3 to 4 times too low);
- a tile of the compact floor has no compact parent: its block holds its own even texels, so at `m = 1` it shows its own coarser-sampled normal;
- not covered: the four regions and the alpine window of SPIKE-158: their fields exist only as region stores that the stills path opens, and that path has no level mask; the owner's look judges them;
- cost: the slot grows by 1,156 B at cells 32 (GEN-025, 11.8 %), a tile above the floor asks for 68 more heights at cells 32 (+5.6 %), a fragment reads 4 more words and decodes 4 more normals where `m > 0` and 4 fewer where `m >= 1`; the cost is reported in one window against the baseline of S-GroundTex-1 E2 (`terrain`, `terrain_no_material`, `material_map`), not gated.

#### Scenario: A child at the end of its morph
- **WHEN** a node's fragment has `m = 1`
- **THEN** its normal equals its parent's bilinear normal at the same point

#### Scenario: The near disc
- **WHEN** a fragment has `m = 0`
- **THEN** its normal is its own bilinear texel normal as REND-068 states, and no parent word is read

### Requirement: REND-079 A fragment reads the fine-channel atlas once, and the quadrant only inside the morph band
Each lit fragment entry of the product terrain module SHALL make one atlas read (`atlas_cells`) and give it to the driver and the channel reads. Counted statically in the module, each call site once, a fragment SHALL reach at most 8 atlas texel loads for a node that blends its own cells with its parent's quadrant and 4 for every other node. A blending node SHALL read only its own cells at morph 0 and only the quadrant at morph 1. Everywhere else the read SHALL give bit for bit the values of the read of STRM-090 as first merged.

Verify: A, B
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E1, order #226), S-GroundTex-2 close (atlas hygiene), STRM-090, REND-074
Detail:
- the count: every `textureLoad(atlas, ...)` site a fragment entry reaches, through each call site of the module's functions once; the own cells are four texels (`atlas_read`), the quadrant four (`atlas_quadrant`); the count without the quadrant's calls is the count of every node that does not blend; before this requirement the lit entries read the atlas twice (16 loads in the band, 8 elsewhere);
- "morph 1" is a factor from `MORPH_ONE` (1 - 2^-20) up: the interpolation of a varying that is 1 at every vertex may come out a rounding step less, and a threshold at exactly 1 would speckle a node between two branches; the presence of the read is the same over that range;
- at morph 1 a blending node shows the quadrant alone: where the read of STRM-090 as first merged read both, the value is the quadrant itself, which that read's `mix(fine, quadrant, m)` gives within `(1 - m)` of the channel's full scale plus one f32 step at it (WGSL's `mix` is `f (1 - t) + q t`, exact at 1, but an implementation may evaluate `f + t (q - f)`, which rounds `q - f`: WARP does); where the own cells had no value the node now shows the quadrant (the first form read the blocks); where the quadrant has no value with weight the node reads its blocks (the first form showed its own cells); both happen only at the commit's edge, where a texel has no value, and step there by the difference between the block and the plane;
- the reference of the bit-equality is the first form frozen in the probe module (`atlas_cells_e4`), run on the same adapter as the new read;
- the reference renderer has no atlas: its `atlas_cells` gives no read.

#### Scenario: The load count
- **WHEN** the product terrain module's fragment entries are counted
- **THEN** each that reads the atlas reaches 8 loads, and 4 without the quadrant's calls

#### Scenario: The values
- **WHEN** the new read and the frozen first form run from compute entries over the same atlas, at morph factors 0 to 1 and at texels without a value
- **THEN** every lane is bit-equal except at morph 1 of a blending node, where the value is the quadrant's read within the bound

### Requirement: REND-080 The terrain shader evaluates the surface material function as presentation
When the lit plan turns it on (by default, LOOK-015), the terrain shader SHALL evaluate the surface material function of GEN-221 per fragment as presentation data (ADR 0138 points 10, 11 and 14): over the driver vector of the fragment's own reads, the break-up of GEN-222 from the node's integer anchor, and the body's table and the node's surface-type rule carried by the plan (CON-03). On identical inputs its hash words and octave cells SHALL be the CPU's bit for bit, its break-up within 2e-6 and its weights within 1e-4 (on a table of the ramp width of the Detail). Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3, order #226; the readings of the gate), ADR 0138 points 8, 10, 11, 13 and 14, ADR 0137, GEN-221, GEN-222, WDEF-021, REND-044, REND-079, LOOK-015, CON-03, CON-11; Lead 2026-12-10 (S-GroundTex-5 E1: with the pack bound, REND-091 replaces the detail); the owner's D2 of S-GroundTex-5 (on by default)
Detail:
- the driver vector (WDEF-021's channels) from the fragment's reads: `slope_cos` the dot of the normalised `tile_normal(in)` (the morph-blended normal of ADR 0137, never the look's detail normal) with up; `height_m` the fragment's height less the water level; `liquid_depth_m` the fragment's own (REND-092); `temperature_c` and `precipitation_mm` from `tile_climate`; `soil_depth_m`, `moisture` and `insolation` from `tile_drivers`; `fill_depth_m` and `erosion_depth_m` from `tile_channels` (the fragment's one atlas read, REND-079); `breakup` the GPU's own GEN-222;
- the break-up's anchor: per node the cell `floor(32 R d0)` of each axis as an i32 and its fraction, `d0` the direction of the node's origin, from f64 on the CPU, and `rho = R / |origin|`; the fragment's offset in 1/32 m is `32 R (u - u0)`, `u = normalize(up0 + l k)`, formed without a planet-scale value as `R (u - u0) = up0 R (1/|v| - 1) + l rho / |v|` with `R delta = 2 rho (l . up0) + rho k |l|^2` and `R (1/|v| - 1) = -R delta / (s (1 + s))`, `s = sqrt(1 + delta)` (CON-11); the cells and the hash are the CPU's for the same anchor and offset; the offset of a fragment is presentation;
- the break-up bound, declared before the oracle: an octave's position is an integer under `2^s` plus a fraction, one f32 rounding at a magnitude under 1,024 (at most 6.1e-5) before the exact division by `2^s >= 256` (2.4e-7); the weight `3t^2 - 2t^3` has a slope of at most 1.5 (3.6e-7, plus three roundings of values under 1, 1.8e-7); a corner value `hash / 2^32` rounds once (6e-8); the bilinear blend adds four roundings and the corners' and weights' errors (about 1.1e-6 an octave); the octaves' amplitudes sum to 1 and the plane weights round relatively (2e-7 after the division): about 1.4e-6 in all, 2e-6 with margin;
- the weights' bound: the responses' corners and the driver vector are f32, the products and the overlays' remainders f32: 1e-4 absolute covers 16 responses of an entry and the normalisation; the weights sum to 1 within 1e-4;
- the bound's table: every ramp at least 2^-6 of its larger corner's magnitude wide (`b - a >= max(|a|, |b|) / 64`; a response's f32 error is then under about 1.5e-5; the Earth preset's narrowest is 0.067); a narrower ramp's error grows as the f32 step at its corners over its width, and a step (`a == b`) at a corner that is not an f32 number moves by one f32 step (presentation; the world table is not refused for it);
- the table on the GPU: a uniform of its own (group 0, binding 10) with room for 32 entries (substrates, overlays), 128 responses, 64 materials' appearance, 16 surface-type rules and the frame's 256 sea levels; a table beyond that is a plan error naming the count, never drawn wrong;
- the sea's levels: the frame's distinct sea levels take the uniform's slots, a slot per sea node in its word; a sea node past the slots draws no sea and is counted in the plan's part (`levels_dropped`, the text line `smatd`) and in the stills' and the bench's log;
- the surface-type rule of a node: chosen on the CPU, the rule of the region that holds the node's origin direction (WDEF-012's application order), carried in lane w of the node's tile reference (the word's map: REND-092); it acts as a bias on a driver and a scale on a suitability (ADR 0138 point 9), never as an override; near a region's edge the weights are presentation;
- the node record grows by one `vec4` (the anchor's fractions and `rho`; the cells in the fourth lanes of `phase[6..8]`): 224 bytes (REND-027);
- turned on, the lit ground's albedo and roughness are the weights' mean of the materials' appearance (LOOK-015) in place of the climate albedo and the ground detail's tone; without the material texture pack the detail's octaves and normal are unchanged; with the pack bound, REND-091 replaces the detail (its octaves, normal and tone) and this multiplier;
- two views, appended to the shade views after REND-075's (indices 14 and 15): `surface-material` (the dominant material's appearance colour; the lower id on a tie) and `surface-weights` (the three largest weights as red, green and blue in the order of their size), drawn with the function whether or not the lit plan turns it on; the plan carries the part when the look turns the function on or the view is one of the two, else none;
- the pipelines: the function is compiled in only by a pipeline-overridable constant (`SURFACE_MATERIAL`) of the material pipelines, made on the first frame whose plan carries the part; the product pipelines leave it out (compiled in but unexecuted, it cost 0.9 to 1.5 ms of the terrain pass at the alpine poses, 2026-12-09); a measurement variant (REND-044's `NoMaterial`) never draws the material pipelines, so its share holds the function;
- cost: the terrain pass with the function on against off at the ground baseline's poses on the discrete GPU (`cargo xtask perf stream ground-baseline` with and without a `--look` file that turns it on), against REND-044's share, reported (a window on the reference machine), not gated here.

#### Scenario: Off
- **WHEN** every golden view is drawn with the lit plan's material function off (a look file that writes `on = false`)
- **THEN** no golden changes

#### Scenario: The function against the CPU
- **WHEN** compute entries run the shader's hash, octave, break-up and weights over the inputs the CPU function is given
- **THEN** the hash words and the octave cells are the CPU's bit for bit, the break-up is within 2e-6 and every weight within 1e-4

### Requirement: REND-081 The ground's rock and grass pattern keeps its proportions
The largest stretch of any projection the ground's rock and grass method uses with a weight over 0.05 (`1 / |n . e|` for a planar map; the ratio of the singular values of the map's Jacobian on the tangent plane in general) SHALL be at most the bar at every place on the planet: (a) at most 1.25 on slopes of 0 to 30 degrees; (b) on slopes of 0 to 90 degrees, at most 1.75 for the worst active plane and at most 1.50 for the weight-averaged mean.

Verify: A, B
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: REND-081 split into (a) and (b)); SPIKE-159 (the metric and its control); SPIKE-160 (M2's projection); the lead's IDs (2026-12-09)
Detail:
- the metric: the white-box plane stretch, p99 over 72 azimuths (TEST-227); a black-box structure tensor of the summed pattern does not see a blend's stretch (SPIKE-159's revision) and is a second column only;
- tiers: A the method's twin (TEST-227), B the WGSL map against the twin;
- results:

  | Method | (a) 0-30 deg | (b) worst / mean | Source |
  |---|---|---|---|
  | before the ground textures | 1.04 to 1.92; 1.73 flat at a cube diagonal | 1.92 | SPIKE-159 |
  | M2 (the product's) | 1.00 to 1.155 | 1.574 / 1.448 | SPIKE-160; S-GroundTex-4 E3 no worse |

#### Scenario: A cube diagonal
- **WHEN** the pattern is measured on flat ground at a cube diagonal, where three face planes meet
- **THEN** the largest active stretch is at most 1.25

### Requirement: REND-082 The ground's pattern does not repeat
No secondary autocorrelation peak of the ground pattern's luminance on flat ground SHALL exceed 0.15, at near range (64 m, 12.5 cm pitch) and at aerial range (2 km, 4 m pitch).

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- the metric: the highest autocorrelation outside the central lobe (FFT); the controls, a set tiled at 4 m and at 32 m, read 0.87 to 0.997;
- tiers: A the twin, C the bench's top-down pose (REND-073), the same statistic on the picture;
- results:

  | Method | Near | Aerial | Source |
  |---|---|---|---|
  | before the ground textures | 0.060 to 0.104 | 0.045 | SPIKE-159 |
  | M2 (the product's) | 0.009 to 0.020 | 0.008 to 0.009 | SPIKE-160 |
  | M2 after the cost ladder | 0.009 to 0.018 | - | S-GroundTex-4 E3 |
  | M1 (dropped) | 0.22 to 0.47 | 0.33 to 0.62 | SPIKE-160 |

#### Scenario: A tiled control
- **WHEN** the metric runs on a set tiled at 4 m
- **THEN** it reads over 0.15, so the metric separates (TEST-227)

### Requirement: REND-083 The rock/grass edge is a narrow, ragged band
Where the rock weight crosses 0.5 with the slope, the boundary SHALL (a) lie within a slope band of 3 to 8 degrees from 10 % to 90 % rock, (b) wander laterally by at least 2 m at correlation lengths of 4 to 40 m, and (c) change luminance within at most 1 m.

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: (b) with islands of 1 to 2 m reported, (c) measured in O5); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tiers: A the material function's point query, C the bench's cone pose (REND-073);
- islands under 1 m and under 2 m across are counted and reported with (b), not gated (D2);
- (c) is measured in ground-textures O5 (S-GroundTex-5 E4's ramp, parked 2026-12-11);
- results:

  | Part | Before the ground textures | M2 | Note |
  |---|---|---|---|
  | (a) | 12.6 deg at patch 0, 5.9 deg at 0.5 | 12.6 deg | the material table's band, not the method's |
  | (b) | 0 m at patch 0 (a straight contour) | 14.3 m excursion, 11.8 m correlation; islands: 0 under 1 m, 2 of 4 under 2 m | the shared break-up (GEN-222) |
  | (c) | 75 m | not measured | O5 |

#### Scenario: The slope band
- **WHEN** the rock weight is read along a slope ramp
- **THEN** its rise from 10 % to 90 % spans 3 to 8 degrees

### Requirement: REND-084 A crest shows no frame flip
Across a crest of flanks of 30 to 80 degrees, the lit pattern's boundary pairs at a 2 mm pitch SHALL stay within the flanks' own statistic: the crest zone's maximum at most 1.2 times the flanks' maximum and its share at most the flanks' share plus 1 point; the contrast at the crest SHALL be at least 0.85 of the flanks'.

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); SPIKE-159 (the 2 mm pitch after the control); SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tiers: A the twin, C the bench's ridge pose;
- the control: a hard frame switch reads a maximum of 47 to 103 where the dominant plane changes;
- results:

  | Method | Maximum over 1.2 x the flanks | Contrast under 0.85 | Source |
  |---|---|---|---|
  | before the ground textures | none | none | SPIKE-159 |
  | M2 | 7 of 36 cases | 4 of 36 | SPIKE-160 |
  | M2 after the cost ladder | 5 of 24 (3 before) | - | S-GroundTex-4 E3; the lead accepted it 2026-12-10 |

#### Scenario: A 45-degree crest
- **WHEN** the pattern is lit across a crest of 45-degree flanks
- **THEN** the zone's maximum is at most 1.2 times the flanks' and its contrast at least 0.85 of theirs

### Requirement: REND-085 A bedded rock keeps its layers level
A material declared bedded SHALL keep its layers level on faces of 45 to 90 degrees at every azimuth: a coherence of at least 0.4 and an angle of the dominant gradient to the dip of at most 5 degrees at p95.

Verify: A
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tier A, the twin, 12 azimuths; a material not declared bedded is exempt;
- the control: a bedded synthetic set reads a coherence of 0.48 to 0.82 and an angle p95 of 0.7 to 5.1 degrees;
- results:

  | Set | Coherence | Angle | Verdict |
  |---|---|---|---|
  | Rock030 (the library's rock) | 0.07 to 0.49 | random | not bedded: the bar is not testable on the library |

#### Scenario: A bedded set on a cliff
- **WHEN** a material declared bedded is drawn on a 70-degree face at 12 azimuths
- **THEN** its coherence is at least 0.4 and its angle p95 at most 5 degrees

### Requirement: REND-086 The ground's pattern is continuous across faces and levels
The ground pattern at a world point SHALL be the same from the tiles of the two faces at a cube edge and from the tiles of neighbouring levels: the twin within 1e-9 of its range, the WGSL within its compute-entry bound (REND-076).

Verify: A, B
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); SPIKE-159; SPIKE-160 (E5-O5); the lead's IDs (2026-12-09)
Detail:
- the metric: `|P_A - P_B|` from the tiles of two faces and of two levels (13/14, 16/17); the f32 part is TEST-217's;
- results:

  | Method | Twin | Pairs over 2/255 at a cube edge | Inside | Source |
  |---|---|---|---|---|
  | before the ground textures | 0 | - | - | SPIKE-159 |
  | M2, after the edge cross-fade | - | 1.2 to 3.0 % | 0.8 to 2.5 % | SPIKE-160; E5-O5 passes on WARP and RTX |

#### Scenario: A cube edge
- **WHEN** a world point on a cube edge is read from the tiles of both faces
- **THEN** the twin's two values agree within 1e-9 of its range

### Requirement: REND-087 The ground's mean luminance does not drift with distance
The mean lit luminance of a ground patch per material SHALL drift by at most 2 % as the footprint grows from 2 mm to 100 m, at a 1 km patch (40 cells of the 24 m octave).

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); the lead 2026-12-09 (the 1 km patch); owner 2026-12-11 (AO out of g: REND-090); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tiers: A the twin (slope 30 degrees, 30,000 points, noise about 0.3 %), C the bench's altitude series;
- results:

  | Set | Before the ground textures | M2 (SPIKE-160) | M2, normal maps' mean tilt removed (S-GroundTex-4 E3) | The decoded pack (REND-090) |
  |---|---|---|---|---|
  | rock | -6.6 % (the cracks) | +2.01 % | +1.94 % | passes every set (AO out of g) |
  | grass, scree, soil | +0.7 to +1.4 % | within 1 % | - | passes |

#### Scenario: Rock at 1 km
- **WHEN** the rock's mean lit luminance is measured from a 2 mm to a 100 m footprint over the 1 km patch
- **THEN** it drifts by at most 2 %

### Requirement: REND-088 The ground's rock and grass sampling has a sample and time budget
The rock and grass sampling SHALL take (a) at most 24 texture samples on its worst path and (b) at most 1.0 ms of the method's share, within REND-044's ground shading, at every pose of the ground baseline (REND-077).

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); owner with Carbon 2026-12-10 (D1 of S-GroundTex-4: M2 promoted with (b) not met); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tiers: A a WGSL count test for (a); C `cargo xtask perf stream ground-baseline` in a perf window for (b);
- results:

  | Part | M2 | Source |
  |---|---|---|
  | (a) | 24 on the worst path; 48 in the cube-edge band (about 1e-6 of the surface) | SPIKE-160 |
  | (b) | 2.52 to 5.98 ms over the function-off frame at the 13 baseline poses (RTX, 1440p) | S-GroundTex-4 E3, 2026-12-10 |
- D1 (owner, 2026-12-10) promoted M2 with (b) not met; the ground shading's whole cost is bounded by REND-044 (2.5 ms).

#### Scenario: The worst path
- **WHEN** the WGSL of the method is counted on its worst path outside the cube-edge band
- **THEN** it takes at most 24 texture samples

### Requirement: REND-094 Per-tile one-material flag skips the shader material function
The CPU frame plan SHALL conservatively bound all eleven surface-material drivers (GEN-221) over every drawn tile and evaluate the body's surface-material table (WDEF-021) in interval arithmetic. Whenever a single material slot's lower weight bound is at least `1 - 0.005` (`ONE_MATERIAL_EPS = 0.005`), the plan SHALL set bit 29 (`NODE_ONE_MATERIAL_BIT`) and write the 6-bit material slot index in bits 16..21 of `tile_refs[node].w` (`SurfaceMaterialPart::node_words`). Lake nodes (from `plan.water` or `NODE_LAKE_BIT` in `part.node_words`), previewed nodes (`node.preview` or `TileState::Previewed`), and fine-channel atlas nodes with unseen texels SHALL remain unflagged. When bit 29 is set, `material_lit` in the terrain fragment shader SHALL bypass `sm_drivers` and `sm_mean` and read that material slot's appearance and texture layer directly.

Verify: A, C
Status: active
Source: S-GroundTex-7 E1 (promoted from S-GroundTex-6 E1, `docs/archive/S-GroundTex-6/E1-record.md`, `tag spike/sgt6-e12-look` a1b0fa63d), REND-080, REND-091, REND-092, GEN-221, CON-03, CON-14
Detail:
- `TileDriverRanges::from_compact_tile` summarizes each `CompactTile` once on upload (cached per resident tile in `TerrainRenderer` for O(1) live-viewer lookup without rebuilding tiles on the frame thread, CON-22):
  - `slope_cos`: spherical-cone bound enclosing all fine and parent unit normals (`phi = max_i acos(n_i . mean_n)`), tile sample directions (`alpha = max_ij acos(d_ij . up_center)`), and a `1e-4` rad rounding margin (`libm` in f64, CON-14), falling back to `[-1, 1]` if `cos(phi) <= 0`; because a cone around `mean_n` is convex and scale-invariant, every bilinear interpolation, normalization, and fine/parent morph stays inside the bound;
  - `height_m`: `[min, max]` of fine heights;
  - climate: `[min, max]` of 9x9 `climate_words`, with lapse applied conservatively (`[temp_min - lapse(h_max), temp_max - lapse(h_min)]`); the precipitation of a tile that REND-097 covers unioned with the rain map's range over it (GEN-243);
  - drivers and channels: `[min, max]` of 9x9 `driver_words` (`soil`, `moisture`, `insolation`) and `channel_words` (`fill`, `erosion`), unioned with decoded fine-channel atlas texels (`AtlasCellRanges::from_atlas_texels`) when a node uses `plan.channel_atlas`;
  - `sea`: decoded directly from `part.node_words[k]` (`NODE_SEA_BIT` and bits 8..15 indexing `part.table` at `LEVELS_VEC4`, matching `node_liquid` and `material.rs`), so `liquid_depth_m` is `[max(sea_lo, fill_lo), max(sea_hi, fill_hi)]`;
  - `breakup`: always `[0, 1]`.
- `trap_range` computes the exact min/max of each unimodal trapezoid response over an interval (with break-up widening `[-k/2, +k/2]`); `weight_bounds` propagates exact monotonic bounds through overlays, substrates (`p_lo / max(p_lo + sum_{j != i} p_j_hi, 1)`), and fallback.
- Flagging condition: `lo[slot] >= 1.0 - 0.005` and `slot < 64`.
- On a flagged node, `material_lit` skips `sm_drivers` and `sm_mean`, sets `ms.acc = mtab.appearance[slot]`, and sets `ms.l0 = sm_mask(layer, 0.0)` and `ms.l1 = sm_mask(layer, 4.0)` from `layer = mtab.slot_aux[slot].z` (with `NO_LAYER = 255.0` producing zero masks for materials without a set), feeding `ground_sets` identically to a weight-1.0 unflagged fragment.

#### Scenario: Flagged tile has zero violations under CPU fuzzing
- **WHEN** `one_material_bits` flags a tile across Earth v5 rules and sea levels
- **THEN** no sampled point on that tile (including interior bilinear positions, parent morphs, and break-up extremes) weighs any second material at `>= 0.005`

#### Scenario: Flagged renders match unflagged renders
- **WHEN** terrain poses are rendered with `NODE_ONE_MATERIAL_BIT` enabled versus cleared
- **THEN** `0` pixels differ by more than `2/255` across all 13 tested poses

### Requirement: REND-092 The surface material's liquid depth is the fragment's own
The surface material function (REND-080) SHALL read a fragment's liquid depth as `max(sea, fill, lake)` (terms in the Detail): the sea's depth on a sea node, the fragment's fill depth, and the lake's depth on a node with the lake mark where the water pass draws its water. A lake node SHALL carry no level in its material word; the renderer SHALL set its lake mark only in a frame that writes its water record. The CPU functions `liquid_depth` and `lake_liquid` are the authority; the shader SHALL compute them bit-exact, the lake term from the cover it samples. Known limit: a dry basin below the sea inside a sea node is drawn wet (ADR 0051 point 6).

Verify: A, B, C
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; the sea term gated by the node's sea mark; S3, the lake's level under its mask, frame 65416; the word's free bits for E5), S-GroundTex-7 E1 (REND-094 bit 29 + bits 16..21), owner's F9 frame 27989 (2026-12-10), REND-080, REND-079, REND-065, REND-094, ADR 0051 point 6
Detail:
- `sea` = `max(W_sea - h, 0)` on a sea node (a water node of the plan whose body is not a lake, `WaterNode.lake` false), W_sea that node's level, h the fragment's height; else 0;
- `fill` = the fragment's fill depth (`tile_channels`, REND-079; 0 where the tile has no bake);
- `lake` = `W_lake - h` on a node whose material word carries the lake mark, where REND-065's predicate holds (below the level, the lake mask wet), W_lake the level of its water pass record; else 0;
- the known limit's fix: a per-texel ocean mask (ADR 0051 point 6, the tile-local mask);
- why: REND-080 read `max(W - h, 0)` over every node the water plan marks as wet, W that node's level, so a lake node took shore or seabed materials over all its ground below the lake's level and its neighbour did not: node-shaped blocks along the hills region's coast (F9 27989);
- the sea term stays per node because the fragment has no ocean signal: ungated it would draw every dry depression under the sea as seabed (the owner's canon, 2026-12-06, frame 11912; GEN-210 lifts only cells whose base is above the sea);
- across a node edge the liquid depth of one ground point is then a function of the point's `h` and `fill` alone, except between a sea node and one that is not where `h < W_sea` (the known limit), and at a lake node's edge where the water pass draws its water there (the water's own edge);
- the node material word (lane w of the node's tile reference):

  | Bits | Field | Written by |
  |---|---|---|
  | 0 to 7 | the rule word (REND-080) | the material plan |
  | 8 to 15 | a sea node's level slot in the table's uniform (REND-080's slots) | the material plan |
  | 16 to 21 | one-material slot index `0..63` (REND-094, valid when bit 29 is set) | the material plan |
  | 22 to 28 | free | none |
  | 29 | the one-material mark (REND-094; never set on a lake or previewed node) | the material plan |
  | 30 | the lake mark | the renderer, on every lake node in a frame that writes the water records |
  | 31 | the sea mark | the material plan |
- why the lake term (S3): the baked fill (GEN-120's pit depth) does not hold the lake stage's lakes, so under the piedmont lake of frame 65416 the fill alone drew grass under the water;
- the lake term reads the node's water pass record: its level and its mask word (group 0 binding 2);
- it gates by the water pass's own draw predicate, one WGSL function: `water_wet`, `W - h > 0` and the cover wet from 0.5;
- the cover is the lake mask's read, 1 on a lake node whose mask has no atlas slot (the water pass draws such a node wherever it is below its level);
- the rim: the term changes pixels the water pass leaves dry, and leaves dry ground under drawn water, only in a one-pixel band at the drawn water's edge;
- the rim's cause: one predicate at two sample points, where the view ray meets the water's surface (the water pass) and where it meets the ground (the lake term), apart by the parallax over `W - h` and the surface's displacement; at a shoreline `W - h` is near 0 and so is the rim (the lead, 2026-12-11: bounded, no exact form now);
- the renderer marks every lake node in a frame with a water pass; a lake node without the mark (no water pass in the frame) reads the fill alone;
- GEN-221's CPU liquid (the body's connected sea by its ocean mask, and lakes where the source holds them) stays the authority; REND-092's presentation stands the lake's mask in for a lake's extent and the sea node's mark in for the ocean mask;
- the fill is read per node (its channel block or its atlas level, REND-079), so across an edge of two levels the two reads of one ground point can differ by their bilinear difference: a step there predates REND-092 (the `fill_depth_m` driver reads the same);
- the water plan's text form writes ` lake` on a lake node's `wnode` line; a line without it reads as a lake when it names a mask (plans written before REND-092);
- cost before the lake term (E2), RTX, `material-bench --perf`, 12 poses at 2560 x 1440, the function on (2026-12-11): after minus before -0.046 ms on the mean (bar 0.05 ms), -0.195 to +0.144 ms a pose, within the before runs' own spread of -0.189 to +0.247 ms;
- cost of the lake term (S3), RTX, `ground-baseline --perf` at frame 65416's pose (a lake in view), 2560 x 1369, the function on, three rounds of main (fb1816ffd) and S3 interleaved (2026-12-11): the terrain pass +0.007 ms on the mean (bar 0.05 ms; rounds -0.014, +0.048, -0.013 ms), the material map +0.030 ms;
- the F9 pose (2026-12-11): main's 91 nodes with a level were all lake nodes; with REND-092 no lake node carries a level; the dominant-material view changes 6.6 % of its pixels.

#### Scenario: A lake edge across nodes
- **WHEN** a lake's shore runs across the edge of two nodes, one of them a lake node of the water plan whose mask is dry at the edge
- **THEN** each ground point of the edge has the same liquid depth from either node, the fill depth there

#### Scenario: A lake node under its mask
- **WHEN** a marked lake node's mask is wet at a fragment below the lake's level
- **THEN** its liquid depth is at least `W_lake - h` (the seabed under the water), and where the water pass draws no water it is the same as without the lake term, but for the rim

#### Scenario: A dry basin below the sea
- **WHEN** a node that is not sea holds ground below the sea level and no fill
- **THEN** its liquid depth is 0 (dry ground, not seabed)

#### Scenario: The CPU and the GPU
- **WHEN** the shader's liquid read runs on the draw's node words, heights and fill depths
- **THEN** it equals `liquid_depth` bit for bit

#### Scenario: One-material bit coexists with sea and lake marks
- **WHEN** a sea node carries a level slot in bits 8..15 and `NODE_ONE_MATERIAL_BIT` (bit 29) with a slot in bits 16..21
- **THEN** the sea mark (bit 31), level slot (bits 8..15), rule word (bits 0..7), and one-material slot (bits 16..21, bit 29) do not overlap, and a lake node never sets bit 29

### Requirement: REND-091 The ground's material textures follow the function's sets
When the lit plan turns the surface material function on (REND-080) and the material texture pack is bound (REND-090), the terrain shader SHALL replace today's ground detail with M2's hex sampling of the two largest texture sets of the function's weights summed per set (Detail), height-blended at S1's cut using `albedo_height.a` and normalized on direct light by each set's far normal length `far_g` from the material uniform. The sets' weights SHALL be continuous in the function's weights everywhere. The albedo and roughness levels SHALL be the function's mean, and the sets their variation. Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241); the owner's D2 of S-GroundTex-5 and the lead, 2026-12-12 (the viewer discovers the pack); owner 2026-12-11 (AO out of g: REND-090, #2000); owner with Carbon 2026-12-10 (D1 of S-GroundTex-4: E1 and M2 promoted into O5); S-GroundTex-7 E1 (promoted from S-GroundTex-6 E1 spill fix, E2 height blend at S1's cut, E3 `far_g` direct-light normaliser: `docs/archive/S-GroundTex-6/{E1,E2,E3}-record.md`, `tag spike/sgt6-e12-look` a1b0fa63d, `origin/spike/e3-tone` 53a39535b; owner 2026-12-12, 2026-12-13, and 2026-12-15); `spikes/sgt4-e4/results/` (E4; F9 31857's hard edge from the cut by slot); SPIKE-161, SPIKE-160, REND-080, REND-044, REND-089, REND-090, REND-094, BUILD-092, BUILD-093, LOOK-015, LOOK-016, GEN-221, ADR 0142; owner 2026-12-11 via the lead (#244: the pack's source, E3's task 4.3)
Detail:
- depends on REND-090 (E3's layout, the pack and its manifest), LOOK-016 (E3's per-material set, f0 and metallic), REND-089 (#1982's draw order) and REND-044 at 2.5 ms (the change `ground-share-2p5`); archived only after they are on main;
- the pack's source:
  - the folder named by `--ground-pack DIR` (`planet editor`, the viewer, `planet test-render`, `cargo xtask perf`), loaded by the app (REND-090's loader) before any device opens and passed to the terrain renderer when it is made, fixed for the renderer's life;
  - without the option the viewer window (`planet editor` with a window: not `--offscreen`, `--no-window`, `--smoke` or `--repro`) binds the folder `ground-<N>` of the largest `N` under the first `SeriousPlanetData/library/packs/` among the ancestors of the working directory, then of the executable (ADR 0121's data root); it logs the pack bound, each `ground-<N>` skipped and each other entry ignored; none when there is no data root or no such folder (owner's D2, S-GroundTex-5; the lead, 2026-12-12: a deterministic pick, not a refused start);
  - without the option every other app run (`planet test-render`, the editor's offscreen, no-window, smoke and repro runs) binds none, so a scene's pixels never depend on the data a machine holds; tests and goldens that draw a pack name the committed CI pack (`tests/assets/ground-pack`);
  - a `cargo xtask perf` run that judges REND-044 or BUDG-002 (the cost, layer-1, baseline and bench scenes, `perf lit`, and the streaming scenes with `--lit`) passes the pack by the viewer's rule explicitly as `--ground-pack` and logs it, so its timings measure what the owner sees; with none found it is refused, naming the option; a smoke run and a run that names its pack are unchanged (the lead, 2026-12-12);
  - no look key and no environment variable name a pack (CON-04);
  - a folder that holds no loadable pack refuses the run, naming the folder and the cause; `planet generate` refuses the option (the pack never changes a tile);
  - the unlit debug paths (the edit and envelope perf scenes, the pipelined script) draw no lit plan and bind none;
- the textures (REND-090): group 0 binding 8 `albedo_height` (rgb the albedo in sRGB, a the height), 9 `normal` (the direction's stereographic projection, decoded after the filter), 12 `rough_ao` (r the roughness, g = the mip's mean normal length; AO out of g, owner 2026-12-11), 11 the sampler (trilinear, repeat), one layer per set in all three; binding 10 stays REND-080's table;
- the weights: GEN-221's on REND-080's drivers in SPIKE-161's generated form (`sm_mean` built from the body's table when the pipeline is made); each material slot names its set by its LOOK-016 entry's name, carried in the plan's material part and resolved by the renderer against its bound pack (a name the pack lacks refused, naming it and the pack's sets); a material without a set (LOOK-016's shore and seabed) adds to no layer;
- the sets: the slots' weights summed per layer in two vec4 accumulators, added by a component mask, never an indexed local array; at most 8 layers, a pack or table naming more refused at plan time naming the count; the largest sum `s1`, the second `s2` and the third `s3` by comparisons (the lower layer first on a tie);
- the blend, with `D = s1 + s2 - 2 s3` and `e = 0.02`: `w1 = (s1 - s3) / (D + e)` and `w2 = (s2 - s3) / (D + e)`; the rest `w0` is the flat share (a ratio of 1, the geometric normal, a diffuse factor of 1);
- the scale: `w1` and the faded `w2` are multiplied by `T`, the layers' total (the weight of the materials with a set, at most 1), so the textured share never exceeds it; `w0 = 1 - T (w1 + f w2)`, at least `e / (D + e)`;
- continuity: the denominator is at least `e`, so every weight is continuous in the sums; where two sets swap rank the formula is symmetric; where the second and third swap, the departing set's weight is 0; a three-way tie gives `w1 = w2 = 0`;
- the second set's fade on its ratio to the first: `r = (s2 - s3) / max(s1 - s3, 1e-30)`, `f = smoothstep(0.44, 0.54, r)`; the second set is sampled only where `f > 0`; its weight becomes `f w2`, and `(1 - f) w2` moves to the flat share, so the weights still sum to 1; where the first and second swap `r = 1` (both full), so the blend stays continuous; the floor 1e-30 only guards 0 / 0 (at `s1 = s3`, `w2 = 0`) and keeps `r` within [0, 1], so `r = 1` at every swap;
- why the ratio over [0.44, 0.54] (S-GroundTex-6 S1, formerly S-GroundTex-5 S5; the owner's "cost b" and the lead's pick of the range, 2026-12-12; formerly the share `w2` over [0.03, 0.06]): WDEF-021's version-4 ramps (250 to 900 mm) mix sand and grass over wide areas, so two sets were sampled almost everywhere there; ground shading at hills-30m-midday rose from 1.95 ms (main) to 2.55 ms; with this fade it is 2.24 ms, the 300 m hills poses 2.14 to 2.23 ms (medians of three runs, RTX); a fade on the share alone (2.10 ms) jumps by up to 0.32 where the first and second swap near the third (numerics review); the look change at hills-30m against that share fade is at most 4/255;
- a set's sample: M2 at E3's level 11 of S-GroundTex-3 (the hex fetch with its cube-edge cross-fade, the two-stage fade over the set's lod 4 to 6 and 6.5 to 8, the distance fade to the set's far value); each set's period from the pack's manifest;
- spill fix (S-GroundTex-6 E1): `E5Frag` stores tangent-projected `pu = up - nrm * dot(up, nrm)` instead of `tvx[4]`/`tvy[4]`, and vertical taps rebuild their plane axes via `e5_vaxes(f, cs)`; in `ground_sets`, the first set's sample is collapsed to scalar luminance, roughness, height-blend elevation `ea`, and normal before calling `e5_sample_f(b.second, ...)` to avoid local-memory spills (example measurement on `NVIDIA GeForce RTX 3080 Ti Laptop GPU`, driver `621.01`, naga `30.0.1`, `fs_lit_atmo`, `SURFACE_MATERIAL=1`: `168 regs, 0 B local, 0 B stack, 181,632 B`, ADR 0142);
- uniform per-set constants (`set_aux2`, BUILD-092 v2): `MaterialTable` carries `set_aux2: array<vec4<f32>, 8>` (`MATERIAL_TABLE_BYTES = 14,880`) holding `(mean_height, far_g, 0, 0)` per set; `e5_far` uses `far_g` directly with zero texture fetches;
- height blend at S1's cut (S-GroundTex-6 E2): each set's height (`albedo_height.a`) rides M2's taps, planes, variance-preserving blend, and distance fades (`E5Sample.h`, faded to manifest `mean_height` at far). When both `wa0 > 0` and `wb0 > 0` (at S1's `[0.44, 0.54]` cut), `ea = wa0 + 0.5 * (ha - mean_h[first])`, `eb = wb0 + 0.5 * (hb - mean_h[second])`, `em = max(ea, eb)`, `ba = wa0 * max(ea - em + 0.05, 0)`, `bb = wb0 * max(eb - em + 0.05, 0)`, `t = (wa0 + wb0) / max(ba + bb, 1e-30)`, `wa = ba * t`, `wb = bb * t`; at far LOD (`ha == mean_h`, `hb == mean_h`) the blend collapses smoothly with M2's distance fade;
- the composite and `far_g` direct-light normaliser (S-GroundTex-6 E3):

  | Output | Formula |
  |---|---|
  | albedo | the function's mean albedo (`acc.xyz`) times `w0 + wa l1 / m1 + wb l2 / m2`; `l` a set's texel luminance (Rec. 709, linear), `m` its mean luminance from the manifest (at least 0.01; a pack below is refused) |
  | roughness | the function's mean roughness (`acc.w`) times the same blend of each set's texel roughness over its mean roughness (at least 0.02; a pack below is refused), clamped to 0.02 to 1 |
  | diffuse factor | `w0 + wa g1 + wb g2`, `g` the length of a set's sampled tangent normal (its direction times `rough_ao.g`) |
  | far normal length (`gnorm`) | `w0 + wa far_g[first] + wb far_g[second]`, `far_g` the set's 1 x 1 last-mip normal length from `set_aux2` (at least 0.01) |
  | direct-light diffuse ratio | `diffuse / max(gnorm, 1e-3)` on direct sun light only (`parts.dir * (dm * ml.diffuse)` in `fs_lit_atmo_view`; `select(ml.mul, ml.mul * ml.diffuse, g.mode.x == 0u)` in `fs_lit_view`), equal to `1.0` past the distance fade; ambient light and the albedo debug view take `1.0` (no diffuse factor) |
  | shading normal | the normalised `w0 n_geo + wa n1 + wb n2` |

  f0 and metallic come from LOOK-016. With the pack bound, REND-080's lit multiplier and today's detail octaves, normal and tone are not applied. Both lit entries (with and without the atmosphere) light the fragment with the shading normal; they form the climate albedo from it, and the multiplier divides by that albedo, so it cancels;
- off: the function off, the pack not bound, or a debug view other than the albedo view (which shows the lit albedo, as under REND-080): today's ground detail and REND-080's multiplier as before;
- cost: all ground shading (REND-044's share) at most 2.5 ms, the median at each of the 10 non-alpine poses of the ground baseline (REND-077), RTX, with REND-089's order. Measured on S-GroundTex-7 E1+E2 (`NVIDIA GeForce RTX 3080 Ti Laptop GPU`, 1440p, 3 rounds x 41 frames, Earth v5, `ground-1024` v2): all 10 non-alpine poses 1.766-2.208 ms and `alpine-300m-midday` 2.450 ms (11/13 <= 2.5 ms); `alpine-300m-sunset` 2.589 ms and `alpine-30m-midday` 2.991 ms (Earth v5 alpine named limits accepted by owner 2026-12-15; Earth v4/v5 flags 0/2,959 alpine nodes vs v3's 429/2,959; -0.389 ms faster than v4 `base-hb` 3.380 ms).

#### Scenario: A set leaves where the second and third tie
- **WHEN** a fragment's set sums are 0.5, 0.25 and 0.25
- **THEN** `w2` is 0, the second set is not sampled, and `w1` is 0.25 / 0.27

#### Scenario: Three equal sets
- **WHEN** a fragment's three largest set sums are equal
- **THEN** `w1` and `w2` are 0, and the fragment takes the function's mean with no texture variation

#### Scenario: Off without the function or the pack
- **WHEN** the look writes `on = false`, or the function is on and no pack is bound
- **THEN** the draw is today's ground detail with the function off and REND-080's with it on and no pack, and the product pipelines hold none of REND-091's code

#### Scenario: The pack comes from the command line
- **WHEN** `planet test-render` runs the material bench with `--ground-pack` naming the CI pack, and again without the option with `PLANET_GROUND_PACK` set
- **THEN** the first run binds the pack and draws the sets; the second binds none and draws as with the function's pack unbound

#### Scenario: The viewer discovers the pack
- **WHEN** the viewer window starts without `--ground-pack` below a data root whose `library/packs/` holds `ground-512`, `ground-2048` and a folder `experiments`
- **THEN** it binds `ground-2048` and logs `ground-512` as skipped and `experiments` as ignored

#### Scenario: A bad pack folder is refused
- **WHEN** `--ground-pack` names a folder with no `pack.toml`
- **THEN** the run is refused before a device opens, naming the folder and the missing manifest

#### Scenario: Height blend preserves weights and collapses at far LOD
- **WHEN** two sets are active at S1's cut with heights `(h_a, h_b)` near and `(mean_h_a, mean_h_b)` past M2's distance fade
- **THEN** `wa + wb == wa0 + wb0` at every fragment (even near `r = 0.44` via the `1e-30` normalisation floor), direct-light diffuse ratio approaches `1.0` past the distance fade, and ambient light / albedo view take no diffuse factor

### Requirement: REND-090 The ground textures are three block-compressed arrays in one bind-group layout
The terrain renderer SHALL bind the ground's texture sets from one pack (BUILD-092) as three `texture_2d_array<f32>` in terrain bind group 0, one layer per set in the pack's layer order, each with the full mip chain, at bindings 8, 9 and 12 with their sampler at 11 (Detail). The shader SHALL decode the normal's direction from its stereographic projection and take the tangent vector as the direction times g, so the length of the blended vectors scales the diffuse as SPIKE-160's level 11 did (REND-087). An adapter without `TEXTURE_COMPRESSION_BC` SHALL bind the same pack decoded at load, with the same bindings and the same shader.

Verify: A, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), the layout agreed by spikes and sonnet-crusader (2026-12-10, the change `texture-pack`, archived 2026-12-11), SPIKE-160 (L11, T0, (F)), REND-080, REND-087, REND-088, ADR 0139, ADR 0140
Detail:
- the arrays:

  | Binding | Name | Format (BC) | Fallback | Content |
  |---|---|---|---|---|
  | 8 | `albedo_height` | `Bc7RgbaUnormSrgb` | `Rgba8UnormSrgb` | rgb the albedo, a the height (linear) |
  | 9 | `normal` | `Bc5RgUnorm` | `Rg8Unorm` | the tangent normal's direction as its stereographic projection c |
  | 12 | `rough_ao` | `Bc5RgUnorm` | `Rg8Unorm` | r the roughness, g = L (AO out of g, owner 2026-12-11) |
  | 11 | the sampler | - | - | filtering, repeat in u and v, trilinear, no anisotropy |

- the decode: p = 2c - 1, n = (2p, 1 - |p|^2) / (1 + |p|^2) (stereographic, lead 2026-12-10 after TEST-231's measurement of three encodings: Rock030's p99 16.4 deg with x, y and z rebuilt, 9.3 deg stereographic);
- L is the length of the box mean of the unnormalised tangent normals of the texel (at mip 0 the source map's length after T0, at most 1), so a mip's g carries the shortening that the averaging of the directions gives;
- AO is not in the pack (owner, 2026-12-11: AO out of g; a linear BC7 `rough_ao` with AO in b doubled the roughness and L errors; g = AO_mip x L had failed REND-087 on the decoded pack, rock +2.76 % and scree +5.33 % at 1 km, against +1.78 and +1.05 % with g = L; #2000); it stays in the library's sources, which the pack command reads and checks (BUILD-092); the lighting epic's ambient x AO takes it by a re-pack of the same sources (a fourth array of one channel, BC4, 0.5 B a texel, beside the three), with no new source asset format;
- the pack's layer order, each set's period (in 1/32 m, `period_u`), bedded flag, mean roughness and mean luminance reach the shader through the material uniform (E1's change, REND-091), never from a position;
- the decoded fallback equals the hardware's BC7 decode texel for texel (BC7's decode is integer-exact) and its BC5 decode within 1/255 (BC4 and BC5 may be interpolated above 8 bits; challenge-adr F1, 2026-12-10);
- the bindings stay at their numbers when the material function is off (the arrays bound, unread); without a pack (a clone without the library, a missing pack path) they hold one-layer 1 x 1 arrays of the same formats and the function stays off.

#### Scenario: The layout on both paths
- **WHEN** the CI pack is bound on an adapter with BC and on the fallback path (lavapipe or WARP with the feature off)
- **THEN** both bind group layouts are the four entries at 8, 9, 11 and 12 with the stated types, the arrays hold the pack's layers and levels, and a compute entry reads equal BC7 texels from both and BC5 texels within 1/255

#### Scenario: The normal length
- **WHEN** a set's tangent normals are averaged over a mip and stored as direction and g
- **THEN** the direction times g equals the averaged unnormalised normal within TEST-231's references

### Requirement: REND-095 Instancing bench and GPU-driven instance draw path
The renderer SHALL provide an off-by-default GPU-driven instance draw path and headless `instancing-bench` (`planet test-render --scene instancing-bench`, `--perf --scene instancing-bench`, and `cargo xtask perf stream instancing-bench`, not part of `all`) behind a clean `MeshLibrary` interface so that scatter placement (O1) and real-GPU cost measurements can plug in without modifying existing terrain paths or moving any golden image.

Verify: A, B, C
Status: active
Source: S-Instancing-1 X1 (`docs/epics/instancing.md` O2, `docs/design/instancing-testability.md` IC3, IC4, IC5, IC8, Q3, Q4), CON-03, CON-11, CON-14, CON-18, REND-008, REND-011, REND-053
Detail:
- procedural mesh library (`MeshLibrary`, `ProceduralMeshLibrary`, zero external assets): two procedural rock kinds (`RockAngular`, `RockCobble`) and two procedural grass-clump kinds (`GrassTuftShort`, `GrassTuftTall`), with grass renderable both as curved-blade geometry (`GrassRenderMode::Geometry`) and as an alpha-tested crossed-card pass (`GrassRenderMode::AlphaCards`, deterministic 64 x 64 procedural alpha mask, Q3); no shrubs and no trees;
- cell-local f32 positions relative to an f64 cell origin converted to camera-relative f32 once per cell on the CPU (`CON-11`, `REND-005`), reversed-Z `Depth32Float` depth buffer (`CON-12`);
- deterministic three-pass GPU compute cull and prefix-sum compaction (`cull_mark` -> `scan_groups` -> `scatter`, zero atomics, `REND-053`) writing `DrawIndexedIndirectArgs` (`first_instance = 0`) and compacted visible instance indices per kind in ascending input order;
- indirect draw (`InstanceDrawMode::Indirect`) produces pixels bit-identical (`max |diff| == 0`) to explicit per-draw submission (`InstanceDrawMode::PerDraw`);
- optional depth prepass (`GreaterEqual` depth write followed by `Equal` lit pass) and exact `R16Float` additive overdraw counter reporting covered pixels, shaded and rasterized depth complexity (mean, p95, max), M triangles, M fragments and GPU timestamps (`ms per M triangles`, `ms per M fragments` when `TIMESTAMP_QUERY` is supported) for both geometry and alpha-card grass, with and without depth prepass;
- deterministic per-kind false-colour instance debug view (`InstanceView::DebugKind`, `CON-18`);
- backlit 2-degree grass lighting harness (`IC8`): toggleable backlit transmission term (`transmission_on`) and layer-1 half/quarter-resolution depth-aware shadow upsample (`resolve::upsample_shader`) edge-flicker check across consecutive jittered frames;
- separate `InstancePathCounters` struct (all zeros when instancing is off; never alters `TEST-252` terrain counters);
- off by default on every existing scene and viewer frame (zero golden moves).

#### Scenario: Indirect matches per-draw and prepass reduces overdraw
- **WHEN** `instancing-bench` renders dense rocks and grass (geometry and alpha-card modes) via indirect draw and per-draw, with and without depth prepass, and in `DebugKind` view
- **THEN** indirect and per-draw frames are bit-identical (`max |diff| == 0`), two independent runs are bit-identical, depth prepass lowers shaded overdraw on overlapping grass/rocks, and `DebugKind` displays distinct kind colours

#### Scenario: Backlit grass and shadow upsample (IC8)
- **WHEN** dense grass is rendered at a 2-degree backlit sun with transmission on vs off, and its depth is passed through the layer-1 half- and quarter-resolution depth-aware shadow upsample across consecutive jittered frames
- **THEN** transmission increases mean backlit grass-blade luminance while leaving rocks unchanged, and upsampled visibility stays finite in `[0, 1]` with reported silhouette-edge flicker statistics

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

### Requirement: REND-097 Far tiles read the planet's rain map
The fragment stage SHALL take the precipitation of a tile of levels 0 to 5 from the planet's rain map (GEN-243) and that of a finer tile from the tile's climate block (REND-027). The plan of a lit frame SHALL name the map by its key and list the nodes whose tile was built from other rain; such a node SHALL read its own climate block. The renderer SHALL write the map to its texture whenever a plan names another key than the texture holds, and SHALL refuse a plan that names a map it neither carries nor finds resident.

Verify: A, B, C
Status: active
Source: owner 2026-12-31 (built and on by default; the check on Rasierklinge is open, `docs/parking.md`), ADR 0148 (proposed), GEN-243, STRM-091, REND-027, REND-094, CON-03, CON-11
Detail:
- the part: `planet_frame::rain_map::RainMapPart`; its text is one line `rain <key> <stale nodes>`; a plan without it has the text and the hash it had before;
- the texture: R16Float, 513 x 513, one layer a cube face, 3.2 MB, binding 16 of the terrain group, made once at its largest; read with four `textureLoad` and mixed in the shader, no sampler;
- the rain word in lane z of the node's tile reference (REND-016), 0 for a node that reads its own climate block:

  | Bits | Field |
  |---|---|
  | 0 to 4 | column of the tile |
  | 5 to 9 | row of the tile |
  | 10 to 12 | level |
  | 13 to 15 | face |
  | 16 | the fragment reads the map |
  | 17 to 25 | cells of the map less one |

- the position is the tile's column and row plus the fragment's tile coordinates, so no planet-radius value enters (CON-11);
- the check runs once a plan over its far nodes against the tiles' fingerprints; a plan with stale nodes after one without is reported with their number and the first tile;
- a debug frame, a world without a bake, a bake without a map and a frame under the coupled lens (GEN-043) carry no part;
- the switch is `--rain-map on|off`, on by default; it stays until the check on Rasierklinge, then it goes.

#### Scenario: The shader against the CPU
- **WHEN** the product module's `tile_climate` runs over maps of 512 and 64 cells for tiles of levels 0 to 5 on all faces
- **THEN** it equals `RainMap::sample` within 0.05 mm, exactly at the tile's own points, and with the word 0 it reads the climate block

#### Scenario: Other rain is found
- **WHEN** a plan is made with the world's map, with a map that differs at one point of one tile, with the switch off and for a debug frame
- **THEN** no node is stale, exactly that tile's node is stale and its word is 0, and the last two carry no part

#### Scenario: The texture follows the plan
- **WHEN** the renderer draws plans that name no map, map A, map B, A again, A with every node stale, A without its data, and B without its data
- **THEN** each picture is that of the map its plan names, the stale plan draws as the one without a map bit for bit, A without data draws while A is resident, and B is refused with its key
