## Why
S-Erosion-9 E5: ADR 0136 (the region writer runs K7 on every tile first; the lake stage reads the stored cores of the cell set) is revised after two challenge reviews and is waiting for the owner's acceptance. Its Consequences name three spec lines: GEN-182's scope, GEN-209's region-edge line and the stitch across commit edges (owner guardrail 2 of S-Erosion-8 E4: the region-edge seam measured under the bed, a requirement before any planet bake).

The measurement (`lanes/digest/sprints/S-Erosion-9/e5-bed-seam.md`, build of PR 1879, seed 14, rivers off): a commit baked whole and again with tiles left out of its cell set, the common tiles compared. Eight cuts through the coast and alpine commits: the stored core differs in no cell (2.4 to 7.1 million compared); the wet and bowl labels differ in at most 21 cells, all within 8 cells of the cut. The fixture of TEST-208 (a bed across four tiles, each tile left out in turn) loses 0, 0, 5 and 0 bed cells in the common tiles, none gained.

## What Changes
- GEN-182 (modified): the "same bits in any region" statement is K7's result after pass one, floors included; the record's change (the bed's restored cells) and the water section depend on the commit's cell set; the "A region" scenario says so.
- GEN-209 (modified): the Detail names the region edge beside the cube-face edge: a flood or pocket stops at the edge of the commit's cell set; the measured size is in TEST-208.
- GEN-213 (modified): the Detail's stage order names the bed: K7 for every tile, the bed (GEN-214), the mask, the fill.
- GEN-218 (new, planned): two commits whose edge cuts a lake's bed give the bed one commit gives; a planet bake does not proceed while a bed or pocket is cut at a commit's edge.
- TEST-208 (new, active): the fixture test and the bench record of the seam; the cases it does not cover are named; its counts flip to 0 when GEN-218 is implemented.
- TEST-203 (modified): the bench numbers of the cut tile set in its "not covered" line are corrected to the eight cuts of TEST-208 (at most 21 cells within 8 cells, core none).
- No code beyond the fixture test `lake_bed_baked::a_cell_set_without_one_tile_loses_only_the_bed_cells_whose_link_to_a_zone_ran_through_it`.

## Impact
- Specs: generator-pipeline (GEN-182, GEN-209, GEN-213, GEN-218), testing (TEST-203, TEST-208). Docs: ADR 0136 (proposed), `docs/domain.md` ("stored core", "cell set"), `docs/adr/README.md`, `docs/status.md` Tracked (the stitch; the region bake's BUDG requirement).
- ADR 0136's acceptance (the owner's) is the archive gate of this change; the ADR's Consequences name 0119's status line, which changes then.
- Expected golden changes: none.
