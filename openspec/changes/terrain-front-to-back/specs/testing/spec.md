## ADDED Requirements

### Requirement: TEST-ORDER The draw order is tested by its depth complexity, its frames and its sort time
LOD-ORDER SHALL be tested at tier C on the software adapter with the depth complexity counter, which replays the terrain pass's own draws and counts per pixel the fragments that pass the depth test (shaded) and those rasterized. At every scripted view the nearest-first plan SHALL shade at most 1.10 fragments a covered pixel and no more than the same plan in tile order, rasterize the same fragments and draw the same bytes. The counter SHALL meet its own oracles. At tier B the order of keys, levels and tiles SHALL be checked, and the median time to order 4,096 nodes SHALL be at most 0.25 ms, measured alone.

Verify: B, C
Status: active
Source: LOD-ORDER, SPIKE-162
Detail:
- the counter's oracles: at every pixel shaded is at most rasterized and at least 1 where the pixel is covered; every node drawn twice in a row doubles the rasterized count exactly and leaves the shaded count exactly as it was (the second copy fails the reversed-Z `Greater` test at its own depth); the frame after the counter is the frame before;
- the 1.10 bound: SPIKE-162 measured 1.01 to 1.03 at the 13 baseline poses (2560 x 1440) and 1.004 to 1.060 at the ten scripted views (128 x 96), against 1.15 to 2.53 in tile order;
- the counts leave out the 2 x 2 quads' helper lanes; they count fragments, not shading cost;
- the sort-time test runs alone (`threads-required = "num-test-threads"`, BUILD-070's second rule): beside the crate's other tests it measured 0.36 ms.

#### Scenario: A nearest-first plan at a scripted view
- **WHEN** a scripted view's plan and the same plan in tile order are drawn on the software adapter with the counter
- **THEN** the frames are equal, the rasterized counts are equal, and the plan's shaded mean is at most 1.10 and at most the tile order's

#### Scenario: The sort's time
- **WHEN** 4,096 nodes with shuffled keys are ordered 31 times, alone
- **THEN** the median time is at most 0.25 ms
