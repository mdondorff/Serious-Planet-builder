## MODIFIED Requirements

### Requirement: REND-065 The water pass draws a lake node only where the lake source holds the water
The water plan SHALL give each lake node (REND-058) a mask of its samples, each read over its footprint (REND-069) of the lake source: the commit's baked water, the cells its live flood added (GEN-204) and the commit's bowl whole (GEN-167). A node none of whose samples is in the source SHALL carry no water, and, when the plan has the height field, a tile whose samples are in the source SHALL carry the lake though none is baked wet. The water pass SHALL discard a lake node's fragment where the interpolated mask is under one half; the sea has no mask. The live terrain decides where water stands: it is drawn where the level is above it.

Verify: A, C
Status: active
Source: Architect 2026-11-11 (item 15 PR 4 decisions), lead 2026-11-13 (E1), lead 2026-12-02 (S-Erosion-6 E5: live-editable lake shores), lead 2026-12-03 (E5 follow-up: the live flood over edits, option A2), lead 2026-12-05 (the regression of #1818: the bowl is served again; owner's frames 55698, 7317, 19035), REND-058, REND-061, GEN-167, GEN-204
Detail:
- the masks share the river coverage atlas (REND-061 layout), in the slots after the rivers'; a mask with no slot left is drawn without it and counted in the frame stats; the masks are part of the plan's text form
- the lake source of the viewer is `LiveLakes`: the commit's baked wet mask, the flood of the items in the definition (`WorldTerrain::refresh_flood`, called after `set_definition` and when the viewer starts) and the commit's bowl (codec 4, GEN-167) whole in `bowl_at`; the baked wet mask is dry where the basin lies above the level on the bake's own surface, and the live surface `B + L` can lie under the level there, so the mask covers the bowl and the per-fragment test (`W - h > 0`) decides where water shows; a mask of the baked water and the flood alone cut the water and the tint along the cells of the mask (frames 55698, 7317, 19035, the regression of #1818)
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

#### Scenario: The bowl
- **WHEN** a lake's bowl holds basin cells above its baked water and a node lies over them
- **THEN** the node carries the lake and every sample over the bowl is in its mask, up to the bowl's rim and not beyond it

### Requirement: REND-070 The terrain tint is the height above the sea's level
The terrain pass SHALL tint the ground of both lit fragments by its height above the sea's level, whatever the water pass records. It SHALL read neither the water pass's node records nor the lake mask, so no node edge, mask edge or record boundary cuts the tint. The water pass alone draws a lake's water over ground the live terrain puts under the lake's level (REND-065).

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option D; owner's frames 4604 and 11912), lead 2026-12-05 (the regression of #1818: the lake-level tint cut green land and sand along node edges; owner's frames 55698, 7317, 19035), REND-030, REND-065, CON-07, CON-28
Detail:
- the terrain shader takes `in.height - g.extra.x` (the sea's level) for the shading and the detail of both lighting paths; the water pass's per-node record and the lake mask function are declared in the water module only
- the tint of ground under a lake's level that the water pass covers shallowly, or not at all, is the sea-level tint (green land stays green where the lake is shallower than the water's transparency); a tint against the lake's own level, continuous at a mask edge, is a separate decision of the owner
- history: #1818 tinted a lake node's ground against the lake's own level where its mask was wet and gave ground under the sea's level the sea-level height where the mask was dry or the node had no record; that cut the tint along the cells of the mask and the nodes of the plan

#### Scenario: Ground between the stripes
- **WHEN** a lake's mask is wet on diagonal stripes over ground under the level
- **THEN** every pixel the water pass draws no water on is the pixel of the same frame without the water plan: no cut along the stripes
