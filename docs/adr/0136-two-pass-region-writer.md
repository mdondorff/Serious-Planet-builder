# 0136 The region writer runs K7 on every tile first, and the lake stage reads the stored cores of the cell set
Status: proposed (drafted by the crusader lane, 2026-12-06); on acceptance 0119's status line gains "point 4: the lake stage's reading given by 0136"
Date: 2026-12-06
Source: the numerics review of PR 1863 (2026-12-06: the bowl was not a function of the stored data) and the challenge review of this ADR (2026-12-06); ADR 0119 point 4, ADR 0115 point 7; GEN-167, GEN-182, GEN-205, GEN-209, GEN-210, GEN-214; BUDG-016

## Context
- ADR 0119 point 4 gives K7's tile grid and halo the reading of CON-08, CON-14 and CON-30 and says another stage gets it only through its own ADR with its own measurement. The lake stage after K7 (bowl, pockets, bed: GEN-209, GEN-214) reads cells across tile edges, to any distance for the bed.
- A mask made from K7's unquantised per-tile output differs from what a reader decodes (the change is stored in steps of 0.25 m); decisions on a surface nobody reads left holes in lakes (frames 23074, 34611).
- Cost of holding the cores, main of 2026-12-06: 12 bytes a cell, 7.1 MB a tile of 768 x 768 cells, about 1,700 tiles at 12e9 bytes, 696 GB for a planet (98,304 tiles). These are values of the day; the spec holds them (point 6).
- Measurement for 0119 point 4 (build 0a69f4797, seed 14, rivers off; a commit baked whole and again with tiles dropped, the common tiles compared): coast, 3 of 14 tiles dropped: the stored core differs in 0 of 6,488,064 cells; the wet label in 11 cells and the bowl label in 11, in one tile, within 8 cells of the dropped tiles. Alpine, three cuts (8 of 16 tiles at i >= 89, 4 at j = 10, 8 at i <= 88): 0 cells differ in core, wet or bowl of 4.7 to 7.1 million.
- The measured cuts split no connected bed of the bench in a way a common tile shows beyond the coast's 11 cells; the effect of a bed across a region edge is shown small there, not shown absent.

## Decision
1. The writer runs K7 with its floors on every tile of the commit's cell set (pass one) and holds each tile's stored core: K7's change as the record stores it, decoded. Later passes read the held cores and never run K7 again.
2. The lake stage reads the stored surface (B plus the held core of every tile of the set), the H1 lakes' status and levels, and the sea level. It reads no unquantised K7 value and no regional change. The runtime's coast fade is not read; GEN-205's plain read of the bowl's cells covers the shore.
3. A cell of no baked tile is absent: never under a level, no flood enters it. A pocket's piece may hold absent cells and is judged with them.
4. GEN-182 holds for K7's result: a tile's stored core is the same bits in any cell set. The water section of an L record is a function of the stored data and the cell set, the same at any thread count, order or execution partitioning (CON-14, CON-30). The tile key carries no cell set; a commit is a store directory of its own, so two sets never share a record. This is the reading of CON-30 for the lake stage; the constitution is unchanged.
5. A further stage that needs the bowl or the bed (the fill plane, a bed-aware floor) is a further pass over the held cores, with a requirement of its own. Pass one reads B, the regional change and the H1 lakes only.
6. The bytes held for one bake are bounded by the world build's memory budget. The bytes a cell, the tile ceiling and the refusal of a set over it are spec values (a BUDG requirement of the region bake, counted against that process's peak), not this ADR's. No pass covers the whole planet at once.
7. A region edge cuts a bed: a bed or pocket across it is judged with the far side absent in both commits. The measurement shows the effect small on the bench and not absent. A planet built from regions needs the stitch (a neighbour's stored cores, or a set that holds every tile a lake touches and the halo) as a requirement of the planet bake's change before O8's bake.
8. The render's mask dilation (REND-072) is presentation only: the halo and the CPU water field read the undilated source, and the difference of 2 cells at a shore is accepted.

## Consequences
- On acceptance: 0119's status line (ADR 0078); GEN-182 gets the scope line (K7's result; the water section depends on the set) and a scenario; GEN-209's Detail gets the region-edge line beside the face-edge line; the BUDG requirement of point 6 is written.
- `docs/domain.md` defines "stored core" and "cell set"; `docs/adr/README.md` has the row.
- Reversal: a single pass per tile with K7's unquantised output returns per-tile independence and drops the bed and the neighbours' surface; the bowl then disagrees with the stored data again.

## Licences of adopted code or techniques
None.
