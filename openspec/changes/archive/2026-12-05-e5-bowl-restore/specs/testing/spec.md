## ADDED Requirements

### Requirement: TEST-194 The bowl of a lake joins its water under the live surface
Tests SHALL cover GEN-207 and the bowl's part of REND-065: on synthetic lakes with a bowl (`lake_flood`), through the water plan's node masks (`water_lake`) and through the editor's edit path over a world with a stub lake with a bowl (`tests/lake_flood_edit.rs`).

Verify: A
Status: active
Source: Lead 2026-12-04 (the regression of #1818: the connected bowl; the owner's frames 55698, 7317, 19035 and 27391), REND-065, GEN-204, GEN-207, CON-29, CON-30
Detail:
- tier A, the bowl (`lake_flood`): over a lake with a bowl, a dry bowl cell under the live surface that joins the water is wet; a pocket the bowl holds apart, a cell above the level and a cell outside the bowl are dry; a bowl cell an edit raised above the level is dry, the cells behind it are cut off, and the undone edit gives them back
- the wet cells are bit-equal for three orders of asking and for four sources each asked a quarter of the face (CON-30); after an edit and its undo the cells are those of a fresh source, and a flood that moves drops what was kept (CON-29)
- the cap rule: a part of thirty bowl cells holding no water is dry for the caps 100 and 31 and wet for 30, 10 and 1, asked from each of its cells, with a fresh source and with one source; an edit whose reach holds a bowl cell moves the revision of `LiveLakes`, one far from every bowl does not; the stamp is the same for the discs in any order and for overlapping boxes, moves with the definition's revision when an item is changed in place, and is 0 again when the last such item is taken away (the world test follows the revision through an edit, an item changed in place and the undo)
- a bowl joins the water across the edge of a cube face and a ridge across the band cuts it off (a stub lake on a face's edge); a bowl cell beside a flooded channel joins the water through the flooded cells and is dry without the flood
- tier A, the plan (`water_lake`): a node's mask over the viewer's lakes holds the bowl cells that join the water and not a pocket, and holds none without a surface
- the world test: over a stub lake with a bowl round the disc, bowl cells under the level are the lake's, a cell outside the bowl is dry, a hill raised over a bowl cell dries it and leaves the others, a world that opens with the hill gives the edited world's lakes, and the undone edit gives the cell back
- replays (the owner's look rule, 2026-12-03: "Replay is enough"): after the fix the owner's frames 55698, 7317, 19035, 27391 and 11912 show the lakes whole (no blocks of missing water, no shore teeth) and the pockets of 27391 stay away

#### Scenario: The bowl and its pockets
- **WHEN** the tests of this requirement run
- **THEN** each clause of GEN-207 has an assertion that cites GEN-207 and TEST-194
