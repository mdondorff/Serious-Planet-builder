## ADDED Requirements

### Requirement: GEN-213 The region bake writes the fill plane of the stored surface, a lake's cells unfilled
The region bake SHALL write for each L tile it bakes a fill plane: how far each cell of the stored surface `B + L` lies below the spill level of its basin, as 16-bit codes of 0.25 m (`fill_code`), 0 on every cell a lake holds (water or bowl).

Verify: A
Status: active
Source: Owner 2026-12-06 (ADR 0135 accepted: fill option b, with three guards), lead 2026-12-06 (S-Erosion-8 E2 fill: order K7, mask, fill; the region border is no final rule), GEN-120, GEN-121, ADR 0101 points 2 and 3 (amended)
Detail:
- the level of a cell is its minimax spill level over the run, in GEN-121's three stages held in memory: a flood of every tile's core, a graph over the territory edges and the pairs of neighbouring border cells of two tiles (a tile edge, a cube edge, a corner), the final level per tile; the outlets are the cells at or below the spec's sea level (GEN-212) and the run's edge; a basin that crosses a tile edge or a cube edge is filled to one level;
- the run's edge: a tile that is not in the run is sea, so a border cell beside it drains there at its own height. That is true only where a region ends (on the bench its edge), and it is not the final rule: at the planet's scale the regions stitch through GEN-121's stage 2 (O8), which takes the neighbouring region's tiles in place of the sea. Removing an outlet can only raise a level, so the bench's fill of the cells whose spill goes through the region border is a lower bound of the stitched fill. Measured on the four bench regions (the dumps of the probe, the region as one run): alpine 39,415 of 241,449 filled cells (16.3 %), hills 7,869 of 65,044 (12.1 %), piedmont 81,273 of 334,154 (24.3 %), coast 1,166 of 60,202 (1.9 %);
- the depth is `level - z` on the surface as the records store it (`B` plus the stored core, f64), 0 where it is not above 0 or the cell has no path to an outlet; a depth beyond 16,383.75 m is stored as 65,535 steps;
- guard 1 (owner 2026-12-06): a cell the tile's mask holds as water or as bowl (the mask stage's output, GEN-209, including the dry shore of the bowl) is left at 0 and still counts in the flood with its height, so an underwater bed is never raised to the spill level and the cells beside it keep the level;
- the stages run in this order: K7 for every tile, the mask for every tile, the fill over the stored surfaces of all the tiles, then the channel records (STRM-088, STRM-089); the plane is a function of the stored surfaces and the masks of the run's tiles, the same bytes on any thread count and any order of the tiles (CON-14, CON-28 to CON-30);
- the legacy three-stage chain (`layer_fillpass`, kinds 17 and 18, GEN-120's channel) retires with the one bake path (ADR 0135); the plane is 0.011 to 0.048 B a land cell on the four bench regions by the probe (0.16 to 0.68 GB at Earth's land), the real write is in the pull request.

#### Scenario: A closed pit
- **WHEN** a pit of 90 m lies inside a wall of 110 m on a plain of 100 m
- **THEN** its cells carry 20 m (80 steps), the wall and the plain carry 0, and a lake's cell inside the pit carries 0 while the other pit cells keep their level

