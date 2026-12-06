# 0136 The region writer runs K7 on every tile first, and the lake mask reads the stored surface of the whole tile set
Status: proposed (drafted by the crusader lane, 2026-12-06); extends 0119 (no point changed)
Date: 2026-12-06
Source: S-Erosion-8 E4 (the numerics review of 2026-12-06: the bowl was not a function of the stored data, CON-30); ADR 0119 (K7's tile grid and halo), ADR 0115 point 7 (the world build's own memory budget); GEN-209, GEN-210, GEN-167; BUDG-016

## Context
- ADR 0119 makes K7's tile grid and halo part of K7's definition and execution partitioning result-free. It says nothing on the stage after K7: the lake mask and bowl (GEN-167, GEN-209) of a tile need the surface of its neighbours.
- A mask built from K7's own output (unquantised, per tile) differs from what a reader decodes (the stored change is quantised to 0.25 m). The flood and the pocket search (GEN-209) then decide on a surface nobody reads.
- The bowl reaches up to 64 flood steps and a 64-cell halo (GEN-209): a tile's bowl depends on cells of the tiles around it, which a single-tile pass cannot see.
- The writer holds what the second pass needs until the records are written. That cost grows with the tile count of one bake and has no bound in ADR 0119.
- A planet is 98,304 tiles of 768 × 768 cells (6 × 128 × 128); a world build has a hard memory limit of its own (BUDG-016, ADR 0115 point 7).

## Decision
1. The region writer runs in two passes. Pass one runs K7 on every tile of the commit's tile set and keeps, per tile, the stored core: K7's change quantised to the store's step and decoded again, the surface a reader sees. Pass two builds each tile's lake mask and bowl and writes the records.
2. The mask stage reads one surface only: B plus the stored core of every tile of the bake, in a window of the tile plus GEN-209's halo. A cell that belongs to no baked tile reads as absent; the flood and the pocket search stop there. It reads no unquantised K7 value and nothing from the regional routing.
3. The bowl is therefore a function of the stored data and the baked cell set: the same for any thread count, any order of tiles, any execution partitioning of the same set (CON-14, CON-30). The cell set is part of the commit's identity (the commit names its tiles); within the halo of the set's edge the bowl depends on it, and nowhere else.
4. The writer holds 8 bytes a cell (K7's change as f32 and the stored core as f32) from the end of pass one to the last record: 4.7 MB a 768 × 768 tile. Pass two holds one tile's window at a time (about 35 MB, serial), a cost independent of the set's size.
5. The size of one bake is bounded by BUDG-016's hard limit: at 12e9 bytes the held cores allow about 2,500 tiles of 768 (50 × 50 tiles, 3,900 km a side at 101.8 m cells), less what the rest of the build holds. The writer refuses a tile set whose held bytes would exceed the budget, naming tile count, bytes and limit; it never spills to swap silently.
6. There is no whole-planet single pass: the 98,304 tiles of a planet would hold 464 GB. A planet is built from regions, each its own commit and its own cell set. Should one commit ever need more than the budget holds, the route is a streamed pass two (tile rows with their neighbours, the held cores kept on disk between the passes; the 64-cell halo is under half a tile, so one row of neighbours suffices). It is not decided here and needs its own ADR with the bit-identity test of point 3.

## Consequences
- GEN-209 keeps its text (the stored surface, the cell set, the halo); a requirement for point 5's refusal and a tier-A test with a set over the budget are named for the spec; the current numbers stay in BUDG-016.
- On acceptance ADR 0119 gets "extended by ADR 0136" on its status line (ADR 0078); until then it is untouched. `docs/adr/README.md` has the row; a log fragment records the ADR.
- The bench's largest region (4 × 4 tiles) holds 75 MB and one 35 MB window; the second pass raised the wall time of the bench bake by 50 to 90 % (the mask stage is serial).
- Reversal: a single pass per tile with K7's unquantised output returns the per-tile independence and drops the neighbours' surface; the bowl then disagrees with the stored data (the review's finding).

## Licences of adopted code or techniques
None.
