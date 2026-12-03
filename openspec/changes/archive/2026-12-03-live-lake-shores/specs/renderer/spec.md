## MODIFIED Requirements

### Requirement: REND-065 The water pass draws a lake node only where the commit's lake bowl is set
The water plan SHALL give each lake node (REND-058) a mask of its samples, each read over its footprint of the commit's lake bowl (REND-069): the lake's water and its basin above it, up to the spill rim (GEN-167). A node none of whose samples is in the bowl SHALL carry no water, and, when the plan has the height field, a tile whose samples are in the bowl SHALL carry the lake though none is wet in the bake. The water pass SHALL discard a lake node's fragment where the interpolated mask is under one half; the sea has no mask. The live terrain decides where water stands: it is drawn where the level is above it.

Verify: A, C
Status: active
Source: Architect 2026-11-11 (item 15 PR 4 decisions), lead 2026-11-13 (E1), lead 2026-12-02 (S-Erosion-6 E5: live-editable lake shores), REND-058, REND-061, GEN-167
Detail:
- the masks share the river coverage atlas (REND-061 layout), in the slots after the rivers'; a mask with no slot left is drawn without it and counted in the frame stats; the masks are part of the plan's text form
- an item edit (STRM-026) makes the water plan forget what it holds of the tiles it changed (the lowest bound of the height cut, the water answer, the masks), so the next plan asks again: a dug bay is planned and floods, a raised island is cut and dries; the other tiles keep their answers
- an edit also drops every memoised lowest height bound (`forget_heights`): a tile the edit changed may no longer be resident to be named
- rivers end at the wet mask, not at the bowl: a river is drawn up to the water
- the CPU water field is the water the pass draws (CON-28): the lake producer, given the live surface `B + L` (the viewer's plan gives it the frame's field, edits included), answers wet where the lake's bowl holds and the surface is under the lake's level, so a dug bay is wet and a raised island dry on the CPU too; without a surface it answers the baked wet mask. The tiles' water books, filled by the tile jobs, keep the baked answers
- a source with no bowl of its own (a mask made before the bowl) gives the water for the bowl
- a tile planned from the bowl holds the source's liquid (`LakeMaskSource::liquid`, the sea's `body.<n>.sea.liquid`, WDEF-006; the water of the Earth table for a source that gives none), so a world whose table has no id 0 plans

#### Scenario: A mask
- **WHEN** a node of 8 cells, one cell a sample, over the cells 24 to 32 of a 64-cell face is masked for a lake whose bowl holds the first half
- **THEN** every sample is in the mask but the last column, whose nearest cell lies in the other half

#### Scenario: The plan
- **WHEN** a lake everywhere is planned with a bowl set everywhere, with one set nowhere, and the sea with either
- **THEN** every lake node has a mask, the empty bowl leaves no node, and the sea's nodes have none

#### Scenario: A bay in the bowl
- **WHEN** the baked water is dry where the basin lies above the level, and the lake's bowl covers the basin
- **THEN** a tile over the bowl carries the lake though no sample of it is wet, and its mask is the bowl
