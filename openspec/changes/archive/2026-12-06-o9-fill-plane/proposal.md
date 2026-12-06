## Why
S-Erosion-8 E2 (O9), the second half of ADR 0135 (accepted by the owner 2026-12-06: fill option b with three guards): the region bake closes no pit on a region commit (K7 leaves them open), and the legacy chain's fill (kinds 17 and 18) retires with E3. The runtime needs the fill as a channel it adds back, built on the one bake path.

## What Changes
- A fill stage after the K7 and mask stages of `bake_l_channels_progress`: GEN-121's three stages in memory over the stored surfaces of the run's tiles (`region_fill::fill_planes`), the cells of a lake's water and bowl left at 0 (guard 1), a tile outside the run taken as sea.
- Kind 21 record codec 2: a fourth plane, the fill, u16 with row deltas; `TILE_CHANNELS_VERSION` 2; `REGION_FRONT_VERSION` 3 (every region commit made before reads `stale`); the TEST-168 pins moved with it.
- `CommitLayer` adds the fill back to the stored core before the tile's pyramid is built (guards 2 and 3 follow).
- A fill deeper than the plane holds, or a tile whose filled change leaves the layer's range, is refused at the bake naming the tile.
- GEN-213, STRM-089, TEST-202 added; STRM-088's payload, GEN-208's erosion-depth bullet, STRM-083 and TEST-111 reworded (MODIFIED in the deltas).

## Impact
- Specs: GEN-213 (generator-pipeline), STRM-089 (streaming-cache), TEST-202 (testing); STRM-088 and GEN-208 reworded.
- Code: `cache` (`region_fill`, `l_writer`, `l_layer`, `tile_channels`, `region_bake`), `generators` (`drivers`).
- Not changed: kind 13 and its key, the lakes, the graph; the legacy chain (E3 part 2 removes it and kinds 17 and 18).
- The region border as an outlet is the bench's edge, not the final rule (GEN-213 states it and counts the cells that spill through it).
