## Why
The water pass draws a lake only where the commit's wet mask is wet (REND-065), and the mask is decided at bake time on `B + L`. A bay dug into the hillside beside a lake lies outside the mask, so it stays dry; the plan's memoised height bounds also cut the tiles the edit changed. S-Erosion-6 E5 (owner, 2026-12-02): live-editable lake shores. A dry shore with `B + L >= level` is diggable, the water stays inside the lake's own basin, and main's rim notches (TEST-183: hills 46.7 m under, 168 cells) do not flood out.

## What Changes
- The bowl of a lake: the H1 cells of its kept basin that are not water (the basin above the level, up to the spill rim), listed by the producer (`Lakes::bowl`, GEN-163), and the cells of a tile whose H1 parent is water, ring or basin cell of the lake (`lake_bowl`, GEN-167), stored in the L tile's water section after the wet rows (`encode_with_bowl`, STRM-081, L codec 4).
- The reader: `CommitLakes::bowl_at` and `LakeMaskSource::bowl_at` (default: the wet mask); `lake_at`, rivers and the rim read keep the wet mask.
- The CPU water field is the water the pass draws: `LakeProducer::with_surface` answers the bowl wet under the live `B + L` (`WorldTerrain::with_water_over`, given by the viewer's plan); without a surface the baked wet mask.
- The water plan reads each node's mask over the bowl, plans a tile that lies in a bowl though no sample of it is wet (`WaterTileCache::bowl_water`), and forgets the water, masks and height bound of the tiles an edit changed (`WaterTileCache::forget`, called by the viewer at an item edit and a lens change). Rivers end at the wet mask.
- Tests: TEST-185 (tier A and tier C `gpu_water`): the bowl from the bake to the plan; a dug bay inside the bowl floods, one outside does not, a raised island dries.
- Decision (owner, 2026-12-03: `decision: e5 codec c`): option C, codec 4 with the bowl rows and a reader that also reads codec 3 (a store-format change is the owner's). Stage version: the L codec 3 to 4 (lakes stays 1). The reader also reads codec 3, so every commit baked before still opens and reads its bowl as its water; only `bake-region`'s input hash moves (a commit baked before reads stale there). The region-bake fixture's pins are measured again.

## Impact
- Specs: REND-065, GEN-163, GEN-167 and STRM-081 modified; TEST-185 added.
- Code: `crates/generators/src/bake/{water_mask,lakes,build}.rs`, `crates/generators/src/lake_water.rs`, `crates/cache/src/{l_writer,lake_read,layer_l}.rs`, `crates/frame/src/water.rs`, `crates/app/src/{window,multiregion}.rs`, tests in the same crates and `crates/render/tests/gpu_water.rs`.
- No golden changes: the pictures of the existing water goldens read the wet mask, which the bowl does not change.
- The 4-region bench (TEST-183) before and after: in the PR.
