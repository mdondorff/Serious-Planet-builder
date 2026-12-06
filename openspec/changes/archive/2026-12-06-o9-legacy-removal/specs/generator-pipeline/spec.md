## MODIFIED Requirements

### Requirement: GEN-110 Pass 1 keeps the drainage area of its final route
Pass 1 SHALL return, with the face's change, the drainage area of the face's own cells from the last route of its carve (by multiple flow direction, GEN-100) as one byte a cell: `round(8 log2(area / cell area))`, so 0 is a cell's own area, one step is a ninth more area, and 255 is 2^31.9 cells; a larger area is stored as 255. The face's change SHALL be the same bytes with and without the area, and the codes the same bytes on any thread count (CON-14). The area serves the viewer's ground materials and detail; it is not an input of pass 2.

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox #58.3, M9 plan I5a(c)); GEN-100; legacy chain: retires with the one bake path (ADR 0135, proposed), whose channels are GEN-208's and STRM-088's; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): pass 1's area byte; the region bake's drainage plane is GEN-208's, the discharge Q

#### Scenario: The area codes
- **WHEN** pass 1 runs on a synthetic face on 1 and on 2 threads, with and without the area
- **THEN** the change is equal in both, the codes are equal on both thread counts, a cell with nothing above it has code 0, and some cell has at least 8 (an area of two cells)

### Requirement: GEN-111 Pass 2 keeps the deposited depth of its core
Pass 2 SHALL return, with the core's change, one byte plane over the core: the depth deposited as a square-root code, `round(12 sqrt(m))` of the depth in metres (0 to 451.6 m; the step is 0.10 m at 0.3 m, 0.12 m at 0.5 m, 0.17 m at 1 m and 0.53 m at 10 m, so the material thresholds of 0.3, 0.5 and 1 m are resolved; from 449.8 m on it is stored as 255, which decodes to 451.56 m; owner 2026-11-05, after the linear 1 m form of 2026-11-04):

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox #58.3, M9 plan I5a(c); the one-plane, 1 m form chosen on the sizes); GEN-101; legacy chain: retires with the one bake path (ADR 0135, proposed), whose channels are GEN-208's and STRM-088's; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): pass 2's deposit plane; the region bake's is GEN-208's, K7's deposited depth

Detail: - deposited is the deposition sweep's rise plus thermal's gain, `max(0, z_final - z_thermal) + max(0, z_thermal - ref)`, `ref` the base plus the pass-1 change where it is positive (a raise by uplift or a filled pit is not a deposit);
- the depth removed is not stored: a reader derives it as `max(0, deposited - change)` with the layer's change at the cell (`removed_depth_m`); it is exact where pass 1 did not raise the cell, short by the raise where it did (15 % of mountain land and 35 % of hills in seed 14's samples), and clipped where the deposited depth is at the code's end (451.6 m); on a cell that only gained material the derived removal is at most half a step of the code plus half a step of the change (0.21 m at 1 m of deposit; the change is stored in steps of 0.25 m), so a rock or scree mask must threshold above that, not at `> 0`;
- the plane SHALL be the same bytes on any thread count.
It serves the viewer's ground materials (soil and scree where deposited, rock where the change is deep and little is deposited).

#### Scenario: The deposited depth and what is removed
- **WHEN** one synthetic tile is run with a face change of -30 m, of +10 m and with none
- **THEN** the plane holds deposits in places and none elsewhere, the codes are 0 for 0 m, 12 for 1 m, 255 from 449.8 m (decoding to 451.56 m), strictly increasing with a step of at most 0.11 m at 0.3 m, 0.12 m at 0.5 m, 0.18 m at 1 m and 0.56 m at 10 m, the round trip is within half a step in the square root, and the depth removed that is derived from a cell's deposited depth and change is never negative and is at most the pass-1 raise (zero where pass 1 did not raise) away from deposited minus change, within the code's step

### Requirement: GEN-120 The bake keeps its pits and records how deep each lies below its spill level
The bake's carves SHALL keep the pits of the carved surface in the layer's change and SHALL record each pit's depth, so that the runtime shows the filled look until lake water and a pit-tolerance rule exist:

Verify: A
Status: deprecated
Source: Owner 2026-11-05 (SPIKE-102 D1: keep every pit that survives the breach, store the fill depth, the runtime adds it back); SPIKE-102 section 4.1 row 2 and section 6; planner inbox #67 (the post-pass); GEN-100, GEN-101, GEN-121; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): the pit depth recorded by the legacy pass-2 chain; the fill plane is GEN-213's, from the stored surface

Detail: - pass 1 (GEN-100): the route runs over the filled copy (the flood's receivers and area), but a cell that stands below its receiver is not raised to it; it gains its uplift only, so the donors above it carve toward its floor and the basin does not eat the carve's relief (SPIKE-102 run (b): the high mountains' 3 km relief p50 0.85 of Everest's against 0.62, the mountains' 0.94 of the Alps' against 0.86, and 0.85 and 0.94 on the filled surface too). The option is `keep_pits` (on); an incise-only carve (pass 2) never raises, so it ignores it;
- pass 2 keeps its pits (its local carve only incises) and leaves the tile's final heights as bake scratch (STRM-077); it computes no depth of its own: a window's flood cannot know a basin wider than its halo (the keep-pits preview: 152 m of disagreement across a tile seam);
- the depth of a core cell is how far the surface the runtime shows (the exact base plus the stored change) lies below the planet-wide spill level of the pass-2 surface (GEN-121), clamped at 0, `round(depth * FILL_STEPS_PER_M)` in a 16-bit code; only the cells that are pits of the pass-2 surface (the level above their final height) are given a depth, and a cell whose exact surface stands at or above the level (an outcrop inside the basin) keeps its height with depth 0; so the filled floor of a basin is flat against the bake's exact base (`BakeInputs::base`) to the code's step, the interpolation ripple of the pass-2 base being taken out; the runtime shows the stored bake's lattice read plus the crease detail and fades the change near the coast, so a floor at runtime differs from the bake's by the lattice read's error (docs/learnings.md 2026-11-04: 3.4 m rms on mountains) and the detail, which the depth does not touch (4 steps a metre, 0.25 m, owner 2026-11-05; the step is a parameter of the channel's key); a cell at or below the sea level, and a cell on a flat at its spill level, hold 0;
- the planes SHALL be the same bytes on any thread count (CON-14);
- a reader that shows the filled look SHALL add the depth back to the stored change (`TileResult::with_fill_added`); a tile without a fill plane is read as it is.

#### Scenario: A kept pit
- **WHEN** a plateau with a 20 m bowl and a channel to its edge at 60 m is carved with `keep_pits` and without, and the fill depth of the kept surface is taken
- **THEN** the kept pit stays at or under its 20 m while the filling carve raises it to over 59 m, the depth of the pit is its spill level minus its floor to 1 m, no outlet holds a depth, no depth is under 0.5 m, the same input gives the same bits, and an incise-only carve is the same bits with either setting

#### Scenario: Pass 2 keeps heights, not a depth
- **WHEN** one synthetic tile is run on 1 and on 8 threads
- **THEN** the final heights are the same bits on both, finite, within the base's range of the base plus the change, and the tile holds no depth plane

#### Scenario: The depth below the planet-wide level
- **WHEN** the final heights of the 16 tiles of a face with basins across tile edges and across a four-tile corner are post-passed, and compared with a global flood of the assembled face
- **THEN** every cell's code is the oracle's, and the runtime layer reads each cell as the stored change plus the depth

#### Scenario: A flat floor against the exact base
- **WHEN** a layer is baked from a smooth bowl terrain with the exact base given to the post-pass, and the basins of 20 cells or more are read as the exact base plus the stored change plus the depth
- **THEN** the cells of one connected basin hold one surface to within the code's step (0.25 m) of their median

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
- the legacy three-stage chain (`layer_fillpass`, kinds 17 and 18, GEN-120's channel) is retired (ADR 0135, S-Erosion-8 E3); the plane is 0.011 to 0.048 B a land cell on the four bench regions by the probe (0.16 to 0.68 GB at Earth's land); the pairs of border cells that `border_neighbours` maps across a cube edge to a cell off the other tile's border are dropped, as the legacy chain dropped them, and the report of the run does not leave the bake.

#### Scenario: A closed pit
- **WHEN** a pit of 90 m lies inside a wall of 110 m on a plain that rises from 100 m
- **THEN** its cells carry 20 m (80 steps) and the wall and the plain carry 0

#### Scenario: A lake in a pit
- **WHEN** some cells of a filled basin are marked as a lake's
- **THEN** they carry 0 and the other cells of the basin carry what they carried without the lake
