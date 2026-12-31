## ADDED Requirements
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

## MODIFIED Requirements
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
