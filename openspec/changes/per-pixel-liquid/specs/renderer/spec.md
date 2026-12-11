## ADDED Requirements

### Requirement: REND-092 The surface material's liquid depth is the fragment's own
The surface material function (REND-080) SHALL read a fragment's liquid depth as `max(sea, fill)`: `sea` is `max(W_sea - h, 0)` on a node the water plan draws as sea (a water node without a lake mask, REND-065), W_sea that node's level and h the fragment's height, else 0; `fill` is the fragment's fill depth (`tile_channels`, REND-079; 0 where the tile has no bake). A lake node SHALL carry no level in its material word. The CPU function `liquid_depth` is the authority; the shader SHALL compute it bit-exact. Known limit: a dry basin below the sea inside a sea node is drawn wet (ADR 0051 option 1); ADR 0051 option 3 is the fix.

Verify: A, B, C
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; option 1 of the sea term), owner's F9 frame 27989 (2026-12-10), REND-080, REND-079, REND-065, ADR 0051 point 6
Detail:
- why: REND-080 read `max(W - h, 0)` over every node the water plan marks as wet, W that node's level, so a lake node took shore or seabed materials over all its ground below the lake's level and its neighbour did not: node-shaped blocks along the hills region's coast (F9 27989);
- the sea term stays per node because the fragment has no ocean signal: ungated it would draw every dry depression under the sea as seabed (the owner's canon, 2026-12-06, frame 11912; GEN-210 lifts only cells whose base is above the sea);
- across a node edge the liquid depth of one ground point is then a function of the point's `h` and `fill` alone, except between a sea node and one that is not where `h < W_sea` (the known limit);
- the node word: bit 31 the sea mark, bits 8 to 15 the slot of the sea's level in the table's uniform (REND-080's slots), bits 0 to 7 the rule word;
- cost (TEST-233, RTX, `test-render --perf --scene material-bench`, 12 poses at 2560 x 1440, the function on, two runs each, 2026-12-11): the terrain pass after minus before -0.195 to +0.144 ms a pose, -0.046 ms on the mean (bar 0.05 ms; met on the mean, lead 2026-12-11); the before runs alone differ by -0.189 to +0.247 ms from run to run; lod-step-high's +0.144 ms lies within its own runs' 0.13 ms spread;
- measured at the F9 pose: (the look-compare sheet's changed pixels, filled in).

#### Scenario: A lake edge across nodes
- **WHEN** a lake's shore runs across the edge of two nodes, one of them a lake node of the water plan
- **THEN** each ground point of the edge has the same liquid depth from either node, the fill depth there

#### Scenario: A dry basin below the sea
- **WHEN** a node that is not sea holds ground below the sea level and no fill
- **THEN** its liquid depth is 0 (dry ground, not seabed)

#### Scenario: The CPU and the GPU
- **WHEN** the shader's liquid read runs on the draw's node words, heights and fill depths
- **THEN** it equals `liquid_depth` bit for bit
