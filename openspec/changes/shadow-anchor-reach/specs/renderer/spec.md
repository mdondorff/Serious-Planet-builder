## MODIFIED Requirements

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
- **WHEN** a camera 4,096 m from the anchor on both axes sees ground behind a wall 100 m high, the sun stands at 15 degrees within 0.06 degrees of a grid axis, and receivers lie within 2 cm of a texel's border
- **THEN** every receiver is in shadow and no ray takes more than 200 steps
