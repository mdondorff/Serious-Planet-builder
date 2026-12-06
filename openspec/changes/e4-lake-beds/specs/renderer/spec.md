## ADDED Requirements

### Requirement: REND-072 The lake mask is dilated for the render, so shores and islands are cut by the surface
The lake source the water pass reads (REND-065) SHALL answer a cell as in the source when the cell lies within `LAKE_MASK_DILATE_CELLS` cells (Chebyshev) of a cell of the source (the baked wet cells, the live flood's cells and the commit's bowl), whatever the cell's height and the lake of the nearest such cell, for the lake masks of the plan only. The water pass keeps its test: it draws the lake where the level stands above the terrain (`W - h > 0`), so the shore and an island are cut by the surface at sub-cell precision and not by the cell edge of the mask. The halo of GEN-205 and the CPU water field read the undilated source: the dilation SHALL add nothing to the halo's wet set, which equals the bed-aware wet set (GEN-214) with and without the dilation. The halo does differ from main's where the bed adds water: bed cells are real water and the halo reads them as wet, like any lake cell.

Verify: A, C
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B with the render-mask dilation: render only, the halo's wet set unchanged), lead 2026-12-06 (the shore-edge test: the dry rectangles inside B's lakes are cut along the cell mask's edge), REND-065, REND-069, GEN-205
Detail:
- the evidence: B's islands (ground 0.05 to 29 m above the level) draw as dry rectangles because the mask holds only the cells under the level and the cells round an island are not lake; a mask dilated by 2 cells (render only) turns them into round islands with foam rings, with no shader change; one cell with no height limit (+17,108 cells at piedmont) leaves an angular peninsula whose outline is in the ground surface, not in the mask
- `LAKE_MASK_DILATE_CELLS` is a constant of the render, 2 unless the peninsula test names 1; it is sized in cells of the lake grid (L cells), not in metres, since the mask's sample is a cell of the commit's grid
- the dilation widens only the area the pass may draw (REND-069): a dilated cell with the ground above the level draws nothing; a dilated cell next to the level's edge draws the level plane where the surface is under it
- the dilation is a read of the source (`LakeMaskSource::window_flags`) by the water plan's mask samples; the source the CPU water field and the halo read is the same object without the dilation, so the flags the halo reads are bit for bit those of the baked wet cells (bed cells included) and the bowl, with and without the dilation (GEN-205, TEST-189); against main the halo's wet set grows by the bed, which is water
- a lake's dilation does not take a cell of another lake's source: the nearest source cell's lake wins, the lower id on a tie, and a cell in a source of its own keeps it

#### Scenario: An island in a lake
- **WHEN** a lake node's mask is read over a lake with an island 3 cells across whose ground stands above the level
- **THEN** the cells round the island are in the mask, the water pass draws the level plane there, and the island's shore is where the terrain meets the level

#### Scenario: The halo
- **WHEN** the water halo (GEN-205) reads the wet flags of a commit with a lake and a bed, and the render reads the same lake dilated
- **THEN** the halo's flags and weights are bit for bit those it reads with the render's source undilated, and they hold the bed's cells as wet

## MODIFIED Requirements

### Requirement: REND-069 A lake node's mask covers the footprint of each sample
A lake node's mask sample SHALL be wet where a probe of its footprint finds the lake: the footprint is the square of one sample spacing round it widened by `LAKE_MASK_DILATE_CELLS` (REND-072) cells on every side, probed at up to 8 x 8 cells spaced by an eighth of it, each read at its nearest cell clamped to the face. A lake narrower than the probe spacing can still be missed.
A node whose samples are at most one cell apart SHALL probe the cells within `LAKE_MASK_DILATE_CELLS` of the sample's nearest cell, one cell apart.
A wet sample only widens the area the water pass may draw: it still draws water where the lake's level stands above the terrain (REND-065).

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-1 side track; owner's E3 run A, frame 32364), REND-058, REND-065; owner 2026-12-06 (S-Erosion-8 E4, option B), REND-072

#### Scenario: A narrow lake at a coarse node
- **WHEN** a lake 10 cells wide lies between two samples that are 32 cells apart, and again with samples one cell apart
- **THEN** the two samples whose footprints hold it are wet and no sample farther than half a spacing plus the dilation from it is, and the fine node reads each sample at its nearest cell and the 2 cells round it
