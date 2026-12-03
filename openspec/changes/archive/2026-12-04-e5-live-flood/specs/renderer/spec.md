## MODIFIED Requirements

### Requirement: REND-065 The water pass draws a lake node only where the lake source holds the water
The water plan SHALL give each lake node (REND-058) a mask of its samples, each read over its footprint (REND-069) of the lake source: the commit's baked water and the cells its live flood added over edited ground (GEN-204). A node none of whose samples is in the source SHALL carry no water, and, when the plan has the height field, a tile whose samples are in the source SHALL carry the lake though none is baked wet. The water pass SHALL discard a lake node's fragment where the interpolated mask is under one half; the sea has no mask. The live terrain decides where water stands: it is drawn where the level is above it.

Verify: A, C
Status: active
Source: Architect 2026-11-11 (item 15 PR 4 decisions), lead 2026-11-13 (E1), lead 2026-12-02 (S-Erosion-6 E5: live-editable lake shores), lead 2026-12-03 (E5 follow-up: the live flood replaces the bowl in the render, option A2), REND-058, REND-061, GEN-204
Detail:
- the masks share the river coverage atlas (REND-061 layout), in the slots after the rivers'; a mask with no slot left is drawn without it and counted in the frame stats; the masks are part of the plan's text form
- the lake source of the viewer is `LiveLakes`: the commit's baked wet mask and the flood of the items in the definition (`WorldTerrain::refresh_flood`, called after `set_definition` and when the viewer starts); the bowl rows of codec 4 are not read by the water pass, so unedited ground the bake left dry stays dry
- an item edit (STRM-026) makes the water plan forget what it holds of the tiles it changed (the lowest bound of the height cut, the water answer, the masks), so the next plan asks again: a dug bay is planned and floods, a raised island is cut and dries; when the flood changed, grew or shrank, the answers and masks of every tile are asked again (`forget_answers`: a cell that dried may lie in a tile no edit changed), the other tiles keep their geometry and bounds
- `WorldTerrain::set_definition` grows the lakes over the touched ground itself, so an edit, an undo and a world that opens with items in its definition give the same lakes (CON-29); `LiveLakes::revision` moves when the flooded cells change
- an edit also drops every memoised lowest height bound (`forget_heights`): a tile the edit changed may no longer be resident to be named
- rivers end at the baked wet mask: a river is drawn up to the water
- the CPU water field is the water the pass draws (CON-28): the lake producer, given the live surface `B + L` (the viewer's plan gives it the frame's field, edits included), answers wet where the source holds the cell and the surface is under the lake's level, so a dug bay is wet and a raised island dry on the CPU too; without a surface it answers the source's cells. The tiles' water books, filled by the tile jobs, hold the source's cells at the time of the job
- a tile planned from a cell the source holds but no baked sample holds the source's liquid (`LakeMaskSource::liquid`, the sea's `body.<n>.sea.liquid`, WDEF-006; the water of the Earth table for a source that gives none), so a world whose table has no id 0 plans

#### Scenario: A mask
- **WHEN** a node of 8 cells, one cell a sample, over the cells 24 to 32 of a 64-cell face is masked for a lake whose source holds the first half
- **THEN** every sample is in the mask but the last column, whose nearest cell lies in the other half

#### Scenario: The plan
- **WHEN** a lake everywhere is planned with a source set everywhere, with one set nowhere, and the sea with either
- **THEN** every lake node has a mask, the empty source leaves no node, and the sea's nodes have none

#### Scenario: A flooded bay
- **WHEN** the baked water is dry where a bay was dug, and the live flood holds the bay's cells
- **THEN** a tile over the bay carries the lake though no sample of it is baked wet, and its mask is the flooded cells

## ADDED Requirements

### Requirement: REND-070 The terrain tint follows the water pass
The terrain pass SHALL tint the ground of a lake node that has a mask by the lake's own level where the water pass draws the lake, the same record, mask and threshold of one half, and SHALL give the ground of a dry mask its height above the sea's level, never under it. A node with no water record in a frame with the water pass has no water over it and takes the same height; the sea's nodes, and every node of a frame without the water pass, keep the sea's level as the rule. Ground is never given the seabed's colour where no water is drawn over it.

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option D; owner's frames 4604 and 11912), REND-030, REND-065, CON-07, CON-28
Detail:
- the terrain shader reads the water pass's per-node record (binding 2, the level, the sample spacing and the mask word) and the lake mask atlas; one function, `tint_height`, gives the height both lit fragments (both lighting paths) shade with; a record of spacing 0 is no water node; `range.w` of the globals is 1 in a frame with the water pass
- a frame without the water pass clears the records, so a lake's tint of an earlier frame is not read
- unchanged: the sea's nodes and the nodes with no water keep the sea's level; a lake node with no mask slot keeps it too

#### Scenario: Ground between the stripes
- **WHEN** a lake's mask is wet on diagonal stripes over ground under the level
- **THEN** the ground the water pass draws no water on has no seabed tint, and the ground it draws water over is tinted against the lake's level
