## Why
S-Erosion-8 E2 (O9): the region bake writes none of D2's driver channels; only the legacy `bake_layer` chain did, and E3 removes it. O8's store schema must carry the channels without a re-bake (ADR 0135, accepted by the owner 2026-12-06: area Q, moisture annual runoff, fill option (b) with three guards).

## What Changes
- K7 returns the depth deposited on the core (`K7Result::deposited`); the stored change's bits are unchanged.
- The region front keeps the regional routing's area (the weighted route's discharge Q, GEN-129) and the climate's runoff as 8-bit codes (fixed scales) before the routing frees its area; no second route.
- A new record kind 21 `TileChannels`, one per L tile: the deposit code on the local grid, the area and moisture codes on the regional grid; the commit names them (`channels` lines); the writer `bake_l_channels_progress` writes them and the region bake uses it; the reader `read_tile_channels`; `erosion_depth_m` is STRM-075's removal from the deposit plane and the decoded change (no plane).
- GEN-208 and STRM-088 added; TEST-197 added.

## Impact
- Specs: GEN-208 (generator-pipeline), STRM-088 (streaming-cache), TEST-197 (testing).
- Code: `generators` (`bake::k7`, `drivers`), `cache` (`key`, `tile_channels`, `l_writer`, `region_bake`, `layer_l`).
- Not changed: kind 13 and its key, the lakes, the graph, the runtime layer (nothing reads the channels yet); a commit baked before reads as before. Fill (kinds 17 and 18) is not touched here: option (b) is built by its own change (GEN-213, STRM-089, TEST-202).
- Bytes per cell of the real write, against the 40 GB budget: in the PR.
