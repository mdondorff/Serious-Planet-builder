## ADDED Requirements

### Requirement: GEN-213 The region bake writes the fill plane of the stored surface, a lake's cells unfilled
The region bake SHALL write for each L tile it bakes a fill plane: how far each cell of the stored surface `B + L` lies below the spill level of its basin, as 16-bit codes of 0.25 m (`fill_code`), 0 on every cell a lake holds (water or bowl).

Verify: A
Status: active
Source: Owner 2026-12-06 (ADR 0135 accepted: fill option b, with three guards), lead 2026-12-06 (S-Erosion-8 E2 fill: order K7, mask, fill; the region border is no final rule), GEN-120, GEN-121, ADR 0101 points 2 and 3 (amended)
Detail:
- the level of a cell is its minimax spill level over the run, in GEN-121's three stages held in memory: a flood of every tile's core, a graph over the territory edges and the pairs of neighbouring border cells of two tiles (a tile edge, a cube edge, a corner), the final level per tile; the outlets are the cells at or below the spec's sea level (GEN-212) and the run's edge; a basin that crosses a tile edge or a cube edge is filled to one level;
- the run's edge: a tile that is not in the run is sea (the region's edge, and an interior tile without land), so a border cell beside it drains there at its own height. That is true only where a region ends (on the bench its edge), and it is not the final rule: at the planet's scale the regions stitch through GEN-121's stage 2 (O8), which takes the neighbouring region's tiles in place of the sea. Removing an outlet can only raise a level, so every depth of the run is a lower bound of its stitched depth, and the cells whose spill goes through the region border are the ones that can rise. Measured (a scratch probe, 2026-12-06, `lanes/digest/o9-probe/fill-border-count.txt`; not tested) on the four bench regions as one run each, the land cells filled by more than 0.125 m before the lake exclusion: alpine 39,415 of 241,449 (16.3 %), hills 7,869 of 65,044 (12.1 %), piedmont 81,273 of 334,154 (24.3 %), coast 1,166 of 60,202 (1.9 %);
- the depth is `level - z` on the surface as the records store it (`B` plus the stored core, f64), 0 where it is not above 0; a code is `round(4 m)` and a filled flat is level to within 0.125 m (`B` is not on the 0.25 m grid); a depth beyond 16,383.75 m (65,535 steps) is refused naming the tile, and so is a tile whose core plus fill leaves the layer's range of 8,191.75 m (STRM-083), at the bake and not at the first read;
- guard 1 (owner 2026-12-06): a cell the tile's mask holds as water or as bowl (the mask stage's output, GEN-209, including the dry shore of the bowl) is left at 0 and still counts in the flood with its height, so an underwater bed is never raised to the spill level and the other cells of the basin keep the level; the cells beside the bowl are filled like any cell of the basin, so a basin whose local spill level lies above its lake's level (a rim floor, GEN-206) raises its dry cells beyond the bowl to that level;
- the stages run in this order: K7 for every tile, the mask for every tile, the fill over the stored surfaces of all the tiles, then the channel records (STRM-088, STRM-089); the plane is a function of the stored surfaces and the masks of the run's tiles, the same bytes on any thread count and any order of the tiles (CON-14, CON-28 to CON-30);
- the legacy three-stage chain (`layer_fillpass`, kinds 17 and 18, GEN-120's channel) retires with the one bake path (ADR 0135); the plane is 0.011 to 0.048 B a land cell on the four bench regions by the probe (0.16 to 0.68 GB at Earth's land); the pairs of border cells that `border_neighbours` maps across a cube edge to a cell off the other tile's border are dropped, as the legacy chain dropped them, and the report of the run does not leave the bake.

#### Scenario: A closed pit
- **WHEN** a pit of 90 m lies inside a wall of 110 m on a plain that rises from 100 m
- **THEN** its cells carry 20 m (80 steps) and the wall and the plain carry 0

#### Scenario: A lake in a pit
- **WHEN** some cells of a filled basin are marked as a lake's
- **THEN** they carry 0 and the other cells of the basin carry what they carried without the lake

## MODIFIED Requirements

### Requirement: GEN-208 The region bake produces the tile's driver channels at fixed scales
K7 SHALL return the depth deposited on its core cells, and the region bake SHALL write for each L tile it bakes the deposited depth, the drainage area and the moisture as 8-bit codes at scales fixed by the format (STRM-088).

Verify: A
Status: active
Source: Owner 2026-12-05 (S-Erosion-8 D2: deposit, drainage_area, moisture; curvature none; lithology analytic at tile pack), ADR 0135 (accepted, owner 2026-12-06), GEN-110, GEN-111, GEN-129, GEN-177
Detail:
- the deposited depth of a core cell is the surface after thermal and the deposition sweep minus the surface the incising carve left, clamped at 0, f32 metres; it is read before the pit spreading, the final channel pass and the rim floors, so those stages are not deposit, and a cell they move afterwards keeps a deposit it no longer holds (the erosion depth overstates there); K7 keeps one more f64 window per tile in flight and returns `tile x tile` f32; its heights and stored change do not depend on it (the GEN-160 digests hold); GEN-111's definition stays the legacy chain's;
- the deposit code is GEN-111's `round(12 sqrt(m))`, 0 to 451.56 m, on the local grid;
- the drainage area code is `round(6 (log2(area in m2) - 10))` clamped to 0..255, of the area of the regional routing on the filled surface as the one weighted route returns it, the discharge `Q` in m2 of reference runoff that the channels and the lakes were made from (GEN-129; readers read discharge), one byte a regional cell; 0 is 1,024 m2 or less, a step is a sixth of an octave, and the floor is a format constant for any body (Earth's smallest regional cell is about 2^19 m2, code 56); it replaces GEN-110's code for the new chain;
- the moisture code is `round(255 runoff / 3,000 mm a year)` clamped, of the runoff the region's hydrology ran with (the climate's m/s times `generators::runoff::SECONDS_PER_YEAR`), one byte a regional cell; 3,000 mm lies above the runoff at which the hydrology's weight saturates (`WEIGHT_MAX` x `RUNOFF_REF_MM`, 2,400 mm), and a wetter cell reads 255;
- the codes are constants of the format (`TILE_CHANNELS_VERSION`) and use `libm`; the planes are the same bytes on any thread count and tile baking order (CON-14, CON-30); the deposit shares K7's tile grid as part of its definition (GEN-182), while the area and moisture planes are functions of the region's window alone and do not depend on the L tiling;
- the erosion depth is not stored: it is STRM-075's `max(0, deposited - (change + pit))` from the deposit plane and the tile's decoded change (kind 13, before the coast fade and before overrides), with the pit the fill plane gives where the commit has one (GEN-213) and none where it has not (`erosion_depth_m`); curvature is not stored; lithology is analytic at tile pack.

#### Scenario: The codes
- **WHEN** an area, a runoff or a depth is coded and decoded
- **THEN** the codes are monotone, an octave of area is six steps, 3,000 mm a year is 255, a not finite value is 0, and the round trip is within half a step
