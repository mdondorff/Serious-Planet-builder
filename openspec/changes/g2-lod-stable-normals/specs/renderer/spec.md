## ADDED Requirements

### Requirement: REND-078 The lit ground's normal is stable across level boundaries
The lit fragment stages SHALL shade a fragment of a compact node with morph factor `m` (the interpolated vertex morph of REND-009) with the normal `normalize(mix(own, parent, m))`: `own` the bilinear texel normal of REND-068 and `parent` the bilinear interpolation, at the fragment's tile coordinates scaled to `cells / 2`, of the node's parent block (GEN-025), each texel decoded as the stored words are (GEN-019). At `m = 1` the node SHALL show the normal its parent tile shows at the same point, so that the lit measure of TEST-213 does not change across the edge between a node and its coarser neighbour. The ground detail's slope and the material weights (REND-034) SHALL read this normal.

Verify: A, B, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E2, order #218), owner 2026-12-08 (D1: option 1b at 15 bits), SPIKE-157, SPIKE-158, REND-068, REND-009
Detail:
- reads: the parent block is read only where `m > 0`, and the own texels are not read where `m >= 1`, so a fragment of the near disc (`m = 0`) reads what it read before;
- the debug stage (`fs_view`) keeps the interpolated vertex normal, the vertex stage and the previews keep the stored normal, a previewed node (REND-033) keeps the vertex normal;
- the reference renderer has no lit path and keeps its `tile_normal`;
- twin: `look::shading::blend_normal` (f64) is the same function over the stored words: `normalize(mix(decode(own bilinear), decode(parent bilinear), m))`;
- bound B (compute entry): the shader's blend equals the twin within 2e-6 per component, for `m` of 0, 1 and between, at cells 16 and 32; the bound is the sum of the octahedral decode (3 f32 operations of 6e-8 relative on values up to 1: 3e-7), the bilinear and `mix` (6 operations: 4e-7) and the normalisation (an inverse square root of 2 ulp and one product: 6e-7) at 1.5e-6, rounded up;
- bound A, the twin on the bench's rough ramp (`lod-step-rough`): at every level pair from 10-11 to 16-17 the lit measure (TEST-213) of the fine tile at `m = 1` and of its coarse neighbour at the same point differ by under 1/255 at every point read, and the shares over 2/255 are 0;
- bound C, the bench on the software adapter, pose `rough-mid` in the lighting view at 960 x 540: the boundary pixel pairs over 2/255 (the statistic of SPIKE-157: the jump across a level boundary of the level mask, minus the mean of the two same-side jumps, maximum over the channels) are at most 3 points more than the interior pairs of the same axis within 8 rows of them (the far ground jumps more than the near ground), at every level pair with 30 pairs or more whose finer level is 14 or more, and at most 12 points more at the coarser pairs;
- the coarser pairs have a bar that the baseline also meets: the morph band (8 % of the distance) is narrower than a pixel's footprint on the grazing ground there, so a fragment near the edge still mixes its own tile's normal; measured: 7.5 and 5.4 points more with the fix at the pairs 11-12 and 12-13, 10.4 and 8.0 without it, and 1.3 and -2.1 with it against 7.9 and 11.5 without it at 13-14 and 14-15;
- cost: the slot grows by 1,156 B at cells 32 (GEN-025, 11.8 %), a fragment reads 4 more words and decodes 4 more normals where `m > 0` and 4 fewer where `m >= 1`; the cost is reported in one window against the baseline of S-GroundTex-1 E2 (`terrain`, `terrain_no_material`, `material_map`), not gated.

#### Scenario: A child at the end of its morph
- **WHEN** a node's fragment has `m = 1`
- **THEN** its normal equals its parent's bilinear normal at the same point, and across the edge to the coarser neighbour the lit measure changes by under 1/255

#### Scenario: The near disc
- **WHEN** a fragment has `m = 0`
- **THEN** its normal is its own bilinear texel normal as REND-068 states, and no parent word is read

## MODIFIED Requirements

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
