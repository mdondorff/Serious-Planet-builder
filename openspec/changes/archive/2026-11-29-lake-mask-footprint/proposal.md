## Why
The owner's E3 run A (2026-11-29, frame 32364): lakes end in straight lines at node edges. The commit's lake mask is whole (no cut at the L tile edge, lake level 5.0 m); the water pass reads it at the 33 x 33 samples of a node, each at its nearest cell, so a coarse node (levels 7 to 9 of the 1,581 drawn nodes; samples 150 m to 1 km apart) misses a lake about 10 cells wide and draws no water there, while a finer neighbour draws its shore (attribution note, section 2).

## What Changes
- `planet_frame::water::node_lake_mask`: a sample is wet where any cell of its footprint (one sample spacing round it, up to 8 x 8 probes, each at its nearest cell) is the lake's; a node with samples at most one cell apart reads as before. The terrain height test still bounds the drawn water (REND-069).
- Cost: at most 64 `lake_at` reads a sample, 70,000 a node mask, only for nodes whose samples are more than a cell apart; memoised per node and lake (`WaterTileCache`). Measured on the alpine bench commit (release, lake at 5.0 m): 9.5 to 13 ms a node mask at levels 6 to 9, 7 ms at level 9, under 2 ms from level 10, 0.2 ms at the finest, plus 65 to 325 ms the first time a node needs an undecoded L tile. A frame that first meets 10 coarse lake nodes spends about 100 to 130 ms on the plan thread; if a perf window shows hitches, probes of 4 x 4 cut it by about 4. Lakes narrower than the probe spacing (footprint / 8) at the coarsest nodes can still be missed.
- No new GPU interface: the mask atlas, its slots and the shader are unchanged.

## Impact
- Specs: REND-065 modified (the reading rule and the mask scenario), REND-069 and TEST-170 added.
- Code: `crates/frame/src/water.rs`; tier-A tests in `crates/frame/tests/water_lake.rs`.

## Expected golden changes:
- water_class_lake_mask_stripes: the stripes (8 cells wide, about 1.2 km) are narrower than the coarse nodes' sample spacing, so their masks now hold every sample whose footprint touches a stripe: the water ends at the stripe edges plus up to half a sample spacing (REND-069), under the terrain's own height test.

## Bound tests:
- water_class_lake_mask_stripes: gpu_water::a_lake_node_draws_its_water_only_where_its_mask_is_wet
