## MODIFIED Requirements

### Requirement: REND-065 The water pass draws a lake node only where the lake source holds the water
The water plan SHALL give each lake node (REND-058) a mask of its samples, each read over its footprint (REND-069) of the lake source: the baked water, the cells its live flood added over edited ground (GEN-204) and the cells of its baked bowl that join the water under the live surface (GEN-207). A node none of whose samples is in the source SHALL carry no water, and, when the plan has the height field, a tile whose samples are in the source SHALL carry the lake though none is baked wet. The water pass SHALL discard a lake node's fragment where the interpolated mask is under one half; the sea has no mask.

Verify: A, C
Status: active
Source: Architect 2026-11-11 (item 15 PR 4 decisions), lead 2026-11-13 (E1), lead 2026-12-02 (S-Erosion-6 E5: live-editable lake shores), lead 2026-12-03 (E5 follow-up: the live flood, option A2), lead 2026-12-04 (the bowl returns where it joins the water: the regression of #1818), REND-058, REND-061, GEN-204, GEN-207
Detail:
- the live terrain decides where water stands: it is drawn where the level is above it
- the masks share the river coverage atlas (REND-061 layout), in the slots after the rivers'; a mask with no slot left is drawn without it and counted in the frame stats; the masks are part of the plan's text form
- the lake source of the viewer is `LiveLakes`: the commit's baked wet mask, the flood of the items in the definition (`WorldTerrain::refresh_flood`, called after `set_definition` and when the viewer starts) and, under the live surface of the frame's field, the cells of the baked bowl (codec 4) that join the water (GEN-207); an unedited bowl cell no cell under the level joins to the water, a pocket of the bowl, stays dry
- an item edit (STRM-026) makes the water plan forget what it holds of the tiles it changed (the lowest bound of the height cut, the water answer, the masks), so the next plan asks again: a dug bay is planned and floods, a raised island is cut and dries; when the flood changed, grew or shrank, or an edit whose reach holds a cell of a bowl moved (`LiveLakes::revision`), the answers and masks of every tile are asked again (`forget_answers`: a cell that dried may lie in a tile no edit changed), the other tiles keep their geometry and bounds
- `WorldTerrain::set_definition` grows the lakes over the touched ground itself, so an edit, an undo and a world that opens with items in its definition give the same lakes (CON-29); `LiveLakes::revision` moves when the flooded cells change or an edit holds a cell of a bowl
- an edit also drops every memoised lowest height bound (`forget_heights`): a tile the edit changed may no longer be resident to be named
- rivers end at the baked wet mask: a river is drawn up to the water
- the CPU water field is the water the pass draws (CON-28): the lake producer, given the live surface `B + L` and its token (the viewer's plan gives it the frame's field, edits included), answers wet where the source holds the cell under that surface (`LakeMaskSource::bowl_under`) and the surface is under the lake's level, so a dug bay is wet and a raised island dry on the CPU too; without a surface it answers the source's cells. The tiles' water books, filled by the tile jobs, hold the source's cells at the time of the job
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

#### Scenario: The bowl's own water
- **WHEN** the baked mask is dry in cells of the lake's bowl that lie under its level on the live surface and join the water, and in a pocket of the bowl that does not
- **THEN** the joined cells are in the mask and the pocket is not
