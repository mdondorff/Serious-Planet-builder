## ADDED Requirements

### Requirement: TEST-219 The level-stable normal is tested at tiers A, B and C
Tier-A tests SHALL cover the parent block of the compact slot (GEN-025) and the f64 twin of the blend (REND-078): the block equals the parent's words bit for bit on an interior tile, a cube-face edge and a cube corner, in every quadrant, and the fine tile at the end of its morph reads the parent's normal. A tier-B test SHALL run the shader's blend from a compute entry against the twin within the declared bound. A tier-C test SHALL read the boundary pixel pairs of the bench's rough pose. The bounds are declared in REND-078.

Verify: A, B, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E2, order #218), owner 2026-12-07 (P1 to P4), REND-078, GEN-025, TEST-213
Detail:
- tier A (`crates/generators/tests/compact.rs`): the parent block of a tile equals the parent tile's own texel normal words of its quadrant, word for word, for the four quadrants of an interior parent and of parents on the four edges of a face at cells 16 and 32, and of the parents at the 24 face corners (the eight cube corners three times) at cells 16; a tile of level 3 holds its own words at texels `(2 a, 2 b)`;
- tier A: the slot strides at cells 16, 32 and 64 are 3,736, 10,968 and 39,256 B, the slot round-trips through its bytes with the block, a block word with a reserved bit set and a slot of the old length are refused (the length error names the bytes), and the content hashes of four tiles are the same on 1, 2 and 4 threads;
- tier A (`crates/frame/tests/level_normal.rs`): `slot_normal` at `m = 0` is the own bilinear normal, at `m = 1` the parent block's, which equals the parent tile's own bilinear normal at the same point within 1e-9 at random positions and at the cell edges of both grids; every result is a unit vector;
- tier A (`materialbench.rs`): `tile_reads_morphed` and the pairs of REND-078's bound A on the ramps, and TEST-213's amended bars;
- tier B (`oracle_ground_shading.rs`, the software adapter and the discrete GPU): `probe_blend_normal` against `slot_normal` within 4e-6 per component, at cells 16 and 32, on four fixed tiles (an interior tile, a tile on a face edge, one at a cube corner, one of the render floor) at 200 random positions and 36 edge positions each at `m` of 0, 1 and six values between, and on crafted slots with own and parent normals about 110 degrees apart;
- tier C (`gpu_bench.rs`): the pose `rough-mid` with its level mask and tile mask at 960 x 540: the share of boundary pixel pairs over 2/255 is at most the direction-matched share of the pairs inside a tile of the coarser level plus 1 point (REND-078, bound C), at the level pairs 11-12, 12-13, 13-14 and 14-15, each required to have 30 boundary pairs and 30 inside-tile pairs or more; the bound is asserted at 13-14 and 14-15 (the same test fails without the morph blend at 13-14: 17.7 % against 13.0 %); 11-12 and 12-13 are reported and quarantined (CON-31, Tracked in `docs/status.md`);
- the lit goldens that move are named in the change's `Expected golden changes` and escalate as ADR 0096 says;
- the cost window (reported, not gated): `terrain`, `terrain_no_material` and `material_map` of REND-077 on the 13 bench poses against the baseline of S-GroundTex-1 E2.

#### Scenario: The block
- **WHEN** a tile is built at a cube corner and its parent too
- **THEN** the tile's parent block equals the parent's words of its quadrant bit for bit

#### Scenario: The blend
- **WHEN** the shader's blend runs from a compute entry at `m` of 0, 0.37 and 1
- **THEN** it agrees with the twin within 4e-6 per component

#### Scenario: The bench seam
- **WHEN** the bench's rough pose is drawn with its level mask
- **THEN** the boundary pairs over 2/255 are within the bars of this requirement at the level pairs read

## MODIFIED Requirements

### Requirement: TEST-213 The material bench is tested at tier A and tier C
Tier-A tests of `materialbench.rs` SHALL cover the bench's field (REND-073): purity, the bound of `max_abs_height_m`, flatness far from every feature, no channel seam at the antimeridian, the shapes of pad, cone, ridge, ramp and rough ramp, sound and monotone height bounds, the plan depth and level steps of every committed pose, and the poses file's parse and refusals. The twin of the shader's per-level reads SHALL be exact at tile texels, the smooth ramp SHALL show no level seam and the rough ramp SHALL show none either with the fine side fully morphed (REND-078; before it, the open seam of SPIKE-157). A tier-C test SHALL run the scene on the software adapter and read its outputs, the level masks included.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1), owner 2026-12-07 (P1, P4), REND-073, TEST-050, SPIKE-157
Detail:
- tier A, pure functions: `MaterialBench::height_m`, `channels_at`, `bounds_m` (the `HeightField` bounds), `read_poses`, `level_steps` and the CPU plan of a pose (`plan_of_pose`, the same function the scene draws); no GPU;
- the field is pure and deterministic, within `max_abs_height_m`, has every channel present, is exactly the plain farther than 100 km from every feature, and has no channel seam at the antimeridian;
- the pad is flat inside its radius, the cone has a constant slope within 1 % between 1.2 and 2.8 km, the ridge is symmetric across the face edge and spans two faces;
- the snowline check reads the climate formula of the field (`climate_from_elevation` over its own heights, GEN-021), not a constant: the foot is above the snow band's upper edge (-1 C of `AlbedoParams::EARTH`), the top below its lower edge (-8 C), at least 10 of 401 points of the ramp are inside the band, and the climate block of the ramp's tile spans more than 5 C;
- the rough ramp's waves are at most `ROUGH_MAX_M`, reach at least 0.4 of it and have a root mean square slope between 0.05 and 0.4, and `lod-step` has none (exactly half way up at its anchor);
- the bounds: 150 random caps on and beside each of the five features, 40 points of each inside its bounds, and an inner cap inside the bounds of the outer within `MONOTONE_SLACK_M`;
- the plan's depth of each committed pose is tested at tier A (owner's P4: a defect found in a picture first gets a lower-tier test);
- the committed poses file parses, names only features of the bench and each feature at least once; `level_mask` is read as true, false or absent and refused otherwise;
- the twin (`tile_reads`) is the normal and the climate the shader reads from the compact tile of one level at a world point (REND-068, GEN-021), in f64 over the stored words: at tile texels the normal is within 1e-5 of the stored texel's decode and the climate within 1e-3 C and 1e-2 mm of the stored word's f16 decode; its agreement with the picture is the business of the views of REND-075;
- the measure (`lit_8bit`) is the default albedo table (`AlbedoParams::EARTH`) times the cosine of the normal to a sun 30 degrees above the horizon in the east, as 8-bit sRGB, with no exposure, atmosphere or ambient: 2/255 of it measures the seam and is not the picture's value;
- the seam is read at 90 points along a ramp, 22 km either side of its anchor, alternately on its axis and 8 km east of it, as the change of the measure from level L to L+1;
- smooth ramp: under 2/255 at every pair from 9 to 19; 2/255 is the visibility threshold of SPIKE-157 and of the sprint's gate, and a smooth surface has one normal at every scale;
- rough ramp, before REND-078: over 2/255 at a tenth of the points or more at the pairs 12-13, 13-14 and 14-15 (76, 38 and 19 m), read from the stored normals of the two levels at the same point (`tile_reads`, no morph); this is the open seam of SPIKE-157, which counted boundary pixel pairs over 2/255 above the local gradient (20 to 39 % in its pictures), a different statistic of the same effect, and the numbers of the unmorphed read are kept as the seam a tile shows where it is not at the end of its morph;
- rough ramp, with REND-078: the fine tile read at `m = 1` (`tile_reads_morphed`) and the coarse tile read at the same point differ in the measure by under 1/255 at every point and over 2/255 at none, at every pair from 9-10 to 18-19;
- tier C (`gpu_bench.rs`, the software adapter, 160 x 90, no shadow march; the seam of REND-078 is TEST-219's): a PNG of the size per pose, a level mask of the same size per pose when the file asks (`level_mask`) that holds at least 3 colours on `ramp` and is not the lit picture, a `bench.txt` row per pose with its columns, a non-empty `nodes-<pose>.txt`, and the refusal of a pose with no `feature`; it needs no store;
- the mask is drawn after the lit frame is read, so the lit picture is the same with and without it;
- a defect of the bench found by a picture first gets a tier-A test of the field before its fix (owner's P4).

#### Scenario: The field
- **WHEN** the field is read at the same directions twice, and along the ramp
- **THEN** the values are equal bit for bit, and the ramp passes the snowline

#### Scenario: The level seam
- **WHEN** the lit measure of points along `lod-step` and `lod-step-rough` is read at neighbouring levels, each tile at its own normals, and the fine tile at the end of its morph against the coarse tile
- **THEN** with the own normals the smooth ramp changes by under 2/255 and the rough ramp by over 2/255 at a tenth of its points at levels 12 to 15, and with the fine tile at `m = 1` both ramps change by under 1/255 at every pair from 9-10 to 18-19

#### Scenario: The scene
- **WHEN** the scene runs on the software adapter with a poses file of one pose per feature
- **THEN** the files named in REND-073 exist and `bench.txt` has one row per pose
