## ADDED Requirements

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
