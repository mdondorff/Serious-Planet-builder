## ADDED Requirements

### Requirement: REND-072 The lake mask is dilated for the render, so shores and islands are cut by the surface
A lake node's mask (REND-065) SHALL hold a sample when a cell within `LAKE_MASK_DILATE_CELLS` cells (Chebyshev) of the sample's nearest cell is a cell of the lake's source (the baked wet cells, the live flood's cells and the commit's bowl), whatever the cell's height, for the lake masks of the plan only; a sample whose own nearest cell is another lake's is not this lake's, and at a node whose samples are at most a cell apart the lake of the nearest source cell within the dilation owns the sample. The water pass keeps its test: it draws the lake where the level stands above the terrain (`W - h > 0`), so the shore and an island are cut by the surface at sub-cell precision and not by the cell edge of the mask. The halo of GEN-205 and the CPU water field read the undilated source: the dilation SHALL add nothing to the halo's wet set, which equals the bed-aware wet set (GEN-214) with and without the dilation. The halo does differ from main's where the bed adds water: bed cells are real water and the halo reads them as wet, like any lake cell.

Verify: A, C
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B with the render-mask dilation: render only, the halo's wet set unchanged), lead 2026-12-06 (the shore-edge test: the dry rectangles inside B's lakes are cut along the cell mask's edge), REND-065, REND-069, GEN-205
Detail:
- the evidence: B's islands (ground 0.05 to 29 m above the level) draw as dry rectangles because the mask holds only the cells under the level and the cells round an island are not lake; a mask dilated by 2 cells (render only) turns them into round islands with foam rings, with no shader change; one cell with no height limit (+17,108 cells at piedmont) leaves an angular peninsula whose outline is in the ground surface, not in the mask
- `LAKE_MASK_DILATE_CELLS` is a constant of the render, 2 (the peninsula test of 2026-12-06 named it: 2 cells turn the rectangles into round islands, 1 cell with no height limit leaves the peninsula; sheets `lanes/digest/sprints/S-Erosion-8-e4e/lc-sheets/b-preview/`); it is a whole number of cells of the lake grid (L cells), not metres, since the mask's sample is a cell of the commit's grid
- the dilation widens only the area the pass may draw (REND-069): a dilated cell with the ground above the level draws nothing; a dilated cell next to the level's edge draws the level plane where the surface is under it
- the dilation is made in `node_lake_mask`, the one place the plan builds a node's mask samples; the source itself is not changed, and the CPU water field and the halo read the source as it is, so the flags the halo reads are bit for bit those of the baked wet cells (bed cells included) and the bowl, with and without the dilation (GEN-205, TEST-189); against main the halo's wet set grows by the bed, which is water
- a node whose samples are at most one cell apart reads the cells within the dilation of the sample's nearest cell, one cell apart (exact): the lake of the nearest source cell (Chebyshev distance, then the lower face and index) owns the sample, so a dilation never draws one lake's level plane over another lake's ground; a coarser node probes its widened footprint and the lake of the nearest probe that finds any lake (the least squared offset in probe steps, an exact integer, then the lower face and index) owns the sample, except that a sample whose own nearest cell is this lake's is its own (the spacing square plus the dilation on every side, at most 12 x 12 probes, `MASK_PROBES`, so a footprint of up to 12 cells, a spacing of up to 8, is read cell by cell as one of up to 8 cells was before): exact up to a spacing of 8 cells, approximate beyond (probes more than a cell apart), and a sample whose own nearest cell is another lake's is not this lake's
- the CPU water field (CON-28, REND-065) reads the undilated source: where the ground is under the level within 2 cells of the source and not in it, the pass can draw water the field calls dry; the difference is at most 2 cells wide at a shore, presentation only (no other reader takes the node masks: the halo, the field and the editor's flood read the source), accepted by the owner's decision (render only)

#### Scenario: An island in a lake
- **WHEN** a lake node's mask is read over a lake with an island 3 cells across whose ground stands above the level
- **THEN** the cells round the island are in the mask, the water pass draws the level plane there, and the island's shore is where the terrain meets the level

#### Scenario: The halo
- **WHEN** a lake source with an island is read as the halo and the CPU water field read it (`window_flags`), and a lake node's mask is made from the same source dilated
- **THEN** the source's flags are unchanged by the dilation (the island's cells are dry in them); a bed's cells are wet in the baked flags the halo reads, like any lake cell

## MODIFIED Requirements

### Requirement: REND-065 The water pass draws a lake node only where the lake source holds the water
The water plan SHALL give each lake node (REND-058) a mask of its samples, each read over its footprint (REND-069) of the lake source: the commit's baked water, the cells its live flood added (GEN-204) and the commit's bowl whole (GEN-167). A node none of whose samples is in the source, dilated by REND-072, SHALL carry no water, and, when the plan has the height field, a tile whose samples are in the source (read undilated: only a node's mask is dilated, REND-072) SHALL carry the lake though none is baked wet. The water pass SHALL discard a lake node's fragment where the interpolated mask is under one half; the sea has no mask. The live terrain decides where water stands: it is drawn where the level is above it.

Verify: A, C
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B), REND-072; architect 2026-11-11 (item 15 PR 4 decisions), lead 2026-11-13 (E1), lead 2026-12-02 (S-Erosion-6 E5: live-editable lake shores), lead 2026-12-03 (E5 follow-up: the live flood over edits, option A2), lead 2026-12-05 (the regression of #1818: the bowl is served again; owner's frames 55698, 7317, 19035), REND-058, REND-061, GEN-167, GEN-204
Detail:
- the masks share the river coverage atlas (REND-061 layout), in the slots after the rivers'; a mask with no slot left is drawn without it and counted in the frame stats; the masks are part of the plan's text form
- the lake source of the viewer is `LiveLakes`: the commit's baked wet mask, the flood of the items in the definition (`WorldTerrain::refresh_flood`, called after `set_definition` and when the viewer starts) and the commit's bowl (codec 4, GEN-167) whole in `bowl_at`; the baked wet mask is dry where the basin lies above the level on the bake's own surface, and the live surface `B + L` can lie under the level there, so the mask covers the bowl and the per-fragment test (`W - h > 0`) decides where water shows; a mask of the baked water and the flood alone cut the water and the tint along the cells of the mask (frames 55698, 7317, 19035, the regression of #1818)
- an item edit (STRM-026) makes the water plan forget what it holds of the tiles it changed (the lowest bound of the height cut, the water answer, the masks), so the next plan asks again: a dug bay is planned and floods, a raised island is cut and dries; when the flood changed, grew or shrank, the answers and masks of every tile are asked again (`forget_answers`: a cell that dried may lie in a tile no edit changed), the other tiles keep their geometry and bounds
- `WorldTerrain::set_definition` grows the lakes over the touched ground itself, so an edit, an undo and a world that opens with items in its definition give the same lakes (CON-29); `LiveLakes::revision` moves when the flooded cells change
- an edit also drops every memoised lowest height bound (`forget_heights`): a tile the edit changed may no longer be resident to be named
- rivers end at the baked wet mask: a river is drawn up to the water
- the CPU water field is the water the pass draws (CON-28), up to the dilation of REND-072 (the pass can draw water up to 2 cells beyond the source where the ground is under the level, the field answers the source): the lake producer, given the live surface `B + L` (the viewer's plan gives it the frame's field, edits included), answers wet where the source holds the cell and the surface is under the lake's level, so a dug bay is wet and a raised island dry on the CPU too; without a surface it answers the source's cells. The tiles' water books, filled by the tile jobs, hold the source's cells at the time of the job
- a tile planned from a cell the source holds but no baked sample holds the source's liquid (`LakeMaskSource::liquid`, the sea's `body.<n>.sea.liquid`, WDEF-006; the water of the Earth table for a source that gives none), so a world whose table has no id 0 plans

#### Scenario: A mask
- **WHEN** a node of 8 cells, one cell a sample, over the cells 24 to 32 of a 64-cell face is masked for a lake whose source holds the first half
- **THEN** every sample is in the mask, the last column through the dilation of REND-072 (its nearest cell lies in the other half, 2 cells from the lake)

#### Scenario: The plan
- **WHEN** a lake everywhere is planned with a source set everywhere, with one set nowhere, and the sea with either
- **THEN** every lake node has a mask, the empty source leaves no node, and the sea's nodes have none

#### Scenario: A flooded bay
- **WHEN** the baked water is dry where a bay was dug, and the live flood holds the bay's cells
- **THEN** a tile over the bay carries the lake though no sample of it is baked wet, and its mask is the flooded cells and the 2 cells round them (REND-072)

#### Scenario: The bowl
- **WHEN** a lake's bowl holds basin cells above its baked water and a node lies over them
- **THEN** the node carries the lake and every sample over the bowl is in its mask, up to the bowl's rim and the 2 cells of REND-072 beyond it, and not farther

### Requirement: REND-069 A lake node's mask covers the footprint of each sample
A lake node's mask sample SHALL be wet where the nearest probe of its footprint that finds any lake finds this lake, and its own nearest cell is not another lake's: the footprint is the square of one sample spacing round it widened by `LAKE_MASK_DILATE_CELLS` (REND-072) cells on every side, probed at up to 12 x 12 cells spaced by a twelfth of it (a cell where the footprint is 12 cells or less), each read at its nearest cell clamped to the face. A lake narrower than the probe spacing can still be missed. The nearest probe is the one with the least squared offset from the sample, counted in probe steps (an exact integer, so probes mirrored about the sample tie exactly), then the lower face and index. At a coarse node a sample whose own nearest cell is this lake's is its own, with no probe compared.
A node whose samples are at most one cell apart SHALL probe the cells within `LAKE_MASK_DILATE_CELLS` of the sample's nearest cell, one cell apart.
A wet sample only widens the area the water pass may draw: it still draws water where the lake's level stands above the terrain (REND-065).

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-1 side track; owner's E3 run A, frame 32364), REND-058, REND-065; owner 2026-12-06 (S-Erosion-8 E4, option B), REND-072

#### Scenario: A narrow lake at a coarse node
- **WHEN** a lake 10 cells wide lies between two samples that are 32 cells apart, and again with samples one cell apart
- **THEN** the two samples whose footprints hold it are wet (when another lake's probe is nearer to a sample, that lake owns it) and no sample farther than half a spacing plus the dilation from it is, and the fine node reads each sample at its nearest cell and the 2 cells round it
