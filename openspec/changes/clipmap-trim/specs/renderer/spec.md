## MODIFIED Requirements

### Requirement: REND-046 The frame's height clipmap plan
`planet_frame::clipmap` SHALL decide, GPU-free, the height clipmap of a frame: the four parts of the Detail table.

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

#### Scenario: Mapping and drop
- **WHEN** the plan is made for a camera over a face corner and over a face centre
- **THEN** every block's affine map lands within 1/8 texel of the f64 projection at its corners and centre, and its drop coefficients reproduce the f64 sphere's drop within the larger of 1 mm and a 1024th of the level's texel, plus the f32 rounding of `c0`, and every texel of every window where R holds a tile is covered by a block of the finest resident tile no finer than the level's texel

#### Scenario: Scroll
- **WHEN** the camera moves by three texels of level 0 and by half of level 0's extent
- **THEN** the first dirties only the uncovered strips of the levels whose snapped centre moved, and the second re-anchors when more than a quarter of level 0's extent away and dirties every level

#### Scenario: Same input, same plan
- **WHEN** the plan is made twice from the same R, camera and preview list
- **THEN** both plans are equal, and a tile finer than a level's texel is replaced in that level by its resident ancestor

#### Scenario: Covers
- **WHEN** plans are made over a face centre, a face edge, a cube corner and a common place
- **THEN** no block has a texel inside its tile and outside its cover, and the covers hold less than 1.5 times the texels inside the tiles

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
