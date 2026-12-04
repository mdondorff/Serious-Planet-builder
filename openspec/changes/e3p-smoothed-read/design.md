## Context
- SPIKE-149 built e3p behind environment switches with process-global state (a lake-mask registry, shard memos keyed by epoch, a thread-local "quiet" mode for a block certificate). Main takes the read and the halo without any of it.

## Decisions
1. **Two reads, one stencil.** `ErosionLayer::change_pair(d)` returns the plain (GEN-188) and the smoothed read from one lookup of the tiles; `change_at` is the plain one still, so the bake-facing tests of the stored samples stand. The cube-edge cross-fade is applied to both.
2. **The blend lives in the field.** `compose` takes `plain + w (smoothed - plain)`; `w` is asked for only where the coast fade and the two reads' difference make it matter.
3. **The halo is a value, not state.** `WaterHalo` holds the baked lakes and the memo; `ErosionSwitch` carries one `Arc<WaterHalo>` made when the world's lakes are, and `with_water_halo` gives it to each field. The memo key is the field's content hash, the face and the block; a block is made outside the lock (a pure function, the same bits whoever makes it) and stored as f32.
4. **Wet cells.** A lake of the mask at the cell centre; else the plain surface (base, pinned detail, faded plain change) at or under the sea at the centre or at one of four quarter points. Cells whose base and plain change stand more than 3 times the detail amplitude plus 60 m above the sea are dry without the reads. Reads go through the field's own lattice, not a gathered batch's, so a batch and single reads agree.
5. **The flood is not in the halo.** The flood reads the live surface; a halo made from it would change drawn heights beyond an edit's footprint (the footprint and the tile keys cover the item's reach, at most one cell edge, the halo 6 cells), so incremental would differ from fresh (CON-29). The flood stays decided on the drawn surface (`refresh_flood` reads the world's field), so flood, tint and water agree wherever it reaches, a long channel's far from baked water included.
6. **Bounds.** The smoothed read lies within its 4 x 4 window, the plain within the 2 x 2 around the point; the blend lies between them. The tight range takes the extremes of both at its grid points widened by `READ_SLOPE_FACTOR` (the smoothed slope is at most 1 in the same unit), the cell hull over the 4 x 4 window; the pyramid's range already covers the window. The bounds are wider than before by up to the difference of the two reads (metres on real ground).
7. **No creases, no warp, no learned read.** E2 replaces the creases with a bounded roughness pass.

## Risks
- The first read of a block near the sea costs five full surface reads per near-sea cell (the quarter points); the memo makes it once per block.
- Heights beside baked water follow the plain read; the owner's frames at the shores show the old rows within 3 to 6 cells of water.
