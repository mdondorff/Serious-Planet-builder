# 0136 The region writer runs K7 on every tile first, and the lake stage reads the stored cores of the cell set
Status: accepted (owner, 2026-12-07)
Date: 2026-12-06
Source: the numerics review of PR 1863 (2026-12-06: the bowl was not a function of the stored data) and two challenge reviews of this ADR (2026-12-06); ADR 0119 point 4, ADR 0115 point 7; GEN-167, GEN-182, GEN-205, GEN-209, GEN-210, GEN-214; BUDG-016

## Context
- ADR 0119 point 4 gives K7's tile grid and halo the reading of CON-08, CON-14 and CON-30 and says another stage gets it only through its own ADR with its own measurement. The lake stage after K7 (bowl, pockets, bed: GEN-209, GEN-214) reads cells across tile edges, and the bed to any distance.
- A mask made from K7's unquantised per-tile output differs from what a reader decodes (the change is stored in steps of 0.25 m); decisions on a surface nobody reads left holes in lakes (frames 23074, 34611). The bed restores the cells a floor raised to their pre-floor values in the held cores, so the record's change is not K7's floored change alone.
- Cost of holding the cores, main of 2026-12-06: 12 bytes a cell, 7.1 MB a tile of 768 x 768 cells, about 1,700 tiles at 12e9 bytes, 696 GB for a planet (98,304 tiles). These are values of the day; the spec holds them (point 6).
- Measurement for 0119 point 4 (`lanes/digest/sprints/S-Erosion-9/e5-bed-seam.md`; build 0a69f4797, seed 14, rivers off): a commit baked whole and again with tiles left out of its set, the common tiles compared. Eight cuts, five through the coast commit (lakes lie on both sides of each; the largest crosses two tiles with 8,272 wet cells) and three through the alpine commit: the stored core differs in no cell of 2.4 to 7.1 million; the wet and bowl labels differ in at most 21 cells (three of the five coast cuts differ: 11, 21 and 5) and in none for the alpine cuts, all within 8 cells of the cut.
- The fixture of TEST-208 (a bed over four tiles, each tile left out in turn) loses 0, 0, 5 and 0 bed cells in the common tiles, none gained. A bed whose only zone lies across the cut is lost whole; no lake of the bench is such a case.

## Decision
1. The writer runs K7 with its floors on every tile of the commit's cell set (pass one) and holds each tile's stored core. The level stage then gives each lake its effective level (GEN-219) and re-applies pass one's floors for it, and the bed stage writes the bed's cells back to their pre-floor values, in the held cores and in the tile's change (these two are the only writes after pass one). Later passes read the held cores and never run K7 again.
2. The lake stage reads the stored surface (B plus the held core of every tile of the set), the H1 lakes' status and levels, and the sea level (each lake at its effective level, GEN-219). It reads no unquantised K7 value and no regional change. The runtime's coast fade is not read: within the fade's height over the sea the drawn surface differs from the mask's, a known difference.
3. A cell of no baked tile is absent: never under a level, no flood enters it. A pocket's piece may hold absent cells and is judged with them.
4. GEN-182 holds for K7's result: a tile's change after pass one, floors included, is the same bits in any cell set. The record's change (with the floors corrected for the effective levels and the bed's cells restored), the lakes' stored levels and its water section are functions of the stored data and the cell set, the same at any thread count, order or execution partitioning (CON-14, CON-30). The tile key carries no cell set; a commit is a store directory of its own, so two sets never share a record. This is the reading of CON-30 for the lake stage; until GEN-218 lands a commit edge changes the water section within the measured margin, a declared limit that gates any planet bake (point 7); the constitution is unchanged.
5. A further stage that needs the bowl or the bed (the fill plane, a bed-aware floor) is a further pass over the held cores, with a requirement of its own. Pass one reads B, the regional change and the H1 lakes only: its floors use the H1 level and the level stage corrects them.
6. The bytes held for one bake are bounded by the world build's memory budget. The bytes a cell, the tile ceiling and the refusal of a set over it are spec values (a BUDG requirement of the region bake, counted against that process's peak), not this ADR's. No pass covers the whole planet at once.
7. A region edge cuts a bed: a bed or pocket across it is judged with the far side absent in both commits (point 3). The measured effect is small (Context). Two commits whose edge cuts a lake's bed or drain must give the bed and the effective level one commit gives, before any planet bake; the requirement is GEN-218 and its test is TEST-208's.

## Consequences
- On acceptance: 0119's status line gains "point 4: the lake stage's reading given by 0136" (CON-23, ADR 0055 point 2); GEN-182 gets the scope line (K7's result after pass one; the record's change with the corrected floors and the bed's restored cells, the lakes' stored levels and the water section depend on the cell set) and a scenario; GEN-209's Detail gets the region-edge line beside the face-edge line; GEN-218 (planned) is written; `docs/status.md` tracks the stitch.
- The BUDG requirement of point 6 follows as a tracked change of its own, before the next region-size decision and before any planet bake.
- `docs/domain.md` defines "stored core" and "cell set"; `docs/adr/README.md` has the row.
- Reversal: a single pass per tile with K7's unquantised output returns per-tile independence and drops the bed and the neighbours' surface; the bowl then disagrees with the stored data again.

## Licences of adopted code or techniques
None.
