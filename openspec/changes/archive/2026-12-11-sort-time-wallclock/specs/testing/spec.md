## MODIFIED Requirements

### Requirement: TEST-230 The draw order is tested by its depth complexity, its frames and its sort time
REND-089 SHALL be tested at tier C on the software adapter with the depth complexity counter (per pixel the shaded, rasterized and tied fragments, the last those at the final depth). At every scripted view the nearest-first plan SHALL shade at most 1.10 fragments a covered pixel and no more than the tile order, rasterize the same fragments, tie at the same pixels (two or more) and draw the same bytes at every other pixel; tied pixels SHALL be at most 0.1 % of the covered ones. The counter SHALL meet its own oracles. At tier B the order by key and TileId SHALL be checked; ordering 4,096 nodes SHALL take at most 0.25 ms (median, a BUILD-003 wall-clock check).

Verify: B, C
Status: active
Source: REND-089, SPIKE-162
Detail:
- the counter's oracles: at every pixel shaded is at most rasterized and at least 1 where the pixel is covered, and so is tied (the fragments at the pixel's final depth); every node drawn twice in a row doubles the rasterized and the tied count exactly and leaves the shaded count exactly as it was (the second copy fails the reversed-Z `Greater` test at its own depth); the frame after the counter is the frame before;
- tied pixels: REND-089 leaves their colour to the order; bound moved after a result (lead, 2026-12-10): lavapipe's run 48657386554 drew one tied pixel at view 6 differently in the two orders (equal depth 5.430354e-4 in both); 0 to 1 tied pixels per view of about 7,700 covered on WARP and lavapipe; the same check runs on REND-015's multi-block pools; a failure lists the pixels and writes the frames and their difference to `target/review/draw-order/`;
- the 1.10 bound: SPIKE-162 measured 1.01 to 1.03 at the 13 baseline poses (2560 x 1440) and 1.004 to 1.060 at the ten scripted views (128 x 96), against 1.15 to 2.53 in tile order;
- the counts leave out the 2 x 2 quads' helper lanes; they count fragments, not shading cost;
- the sort time is a wall-clock check (BUILD-003): `cargo xtask perf wallclock` runs it alone, in release, under the readiness gate; CI and `test` do not run it (in a nextest slot of its own it still measured 0.35 ms on CI's runner, the runner's CPU: lead, 2026-12-11).

#### Scenario: A nearest-first plan at a scripted view
- **WHEN** a scripted view's plan and the same plan in tile order are drawn on the software adapter with the counter
- **THEN** the rasterized and tied counts are equal, the frames are equal at every untied pixel, tied pixels are at most 0.1 % of the covered ones, and the plan's shaded mean is at most 1.10 and at most the tile order's

#### Scenario: The sort's time
- **WHEN** `cargo xtask perf wallclock` orders 4,096 nodes with shuffled keys 31 times, alone, in release
- **THEN** the median time is at most 0.25 ms
