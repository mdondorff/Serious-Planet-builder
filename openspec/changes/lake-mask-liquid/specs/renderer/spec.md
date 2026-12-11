## MODIFIED Requirements

### Requirement: REND-092 The surface material's liquid depth is the fragment's own
The surface material function (REND-080) SHALL read a fragment's liquid depth as `max(sea, fill, lake)`: `sea` is `max(W_sea - h, 0)` on a sea node (a water node of the plan whose body is not a lake, `WaterNode.lake` false), W_sea that node's level and h the fragment's height, else 0; `fill` is the fragment's fill depth (`tile_channels`, REND-079; 0 where the tile has no bake); `lake` is `max(W_lake - h, 0)` on a lake node whose lake mask (REND-065) is wet at the fragment, W_lake that node's level, else 0. A lake node SHALL carry its level and its lake mask's coverage atlas slot in its material word. The CPU functions `liquid_depth` and `lake_liquid` are the authority; the shader SHALL compute them bit-exact, the lake term from the mask value it samples. Known limit: a dry basin below the sea inside a sea node is drawn wet; the fix is a per-texel ocean mask (ADR 0051 point 6, the tile-local mask).

Verify: A, B, C
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; the sea term gated by the node's sea mark; S3, the lake's level under its mask: frame 65416), owner's F9 frame 27989 (2026-12-10), REND-080, REND-079, REND-065, ADR 0051 point 6
Detail:
- why: REND-080 read `max(W - h, 0)` over every node the water plan marks as wet, W that node's level, so a lake node took shore or seabed materials over all its ground below the lake's level and its neighbour did not: node-shaped blocks along the hills region's coast (F9 27989);
- the sea term stays per node because the fragment has no ocean signal: ungated it would draw every dry depression under the sea as seabed (the owner's canon, 2026-12-06, frame 11912; GEN-210 lifts only cells whose base is above the sea);
- across a node edge the liquid depth of one ground point is then a function of the point's `h` and `fill` alone, except between a sea node and one that is not where `h < W_sea` (the known limit);
- the node word: bit 31 the sea mark, bit 30 the lake mark, bits 16 to 29 a lake node's mask slot in the coverage atlas (0x3fff none; the renderer writes it when it uploads the masks), bits 8 to 15 the slot of the node's level in the table's uniform (REND-080's slots), bits 0 to 7 the rule word;
- why the lake term (S3): the baked fill (GEN-120's pit depth) does not hold the lake stage's lakes, so under the piedmont lake of frame 65416 the fill alone drew grass under the water;
- the mask is wet from 0.5, the value from which the water pass draws the lake (REND-065), so the seabed and the drawn water share one footprint; a lake node without a mask slot (no water pass in the frame, or the atlas full) reads the fill alone;
- GEN-221's CPU liquid (the body's connected sea by its ocean mask, and lakes where the source holds them) stays the authority; REND-092's presentation stands the lake mask in for a lake's extent and the sea node's mark in for the ocean mask;
- the fill is read per node (its channel block or its atlas level, REND-079), so across an edge of two levels the two reads of one ground point can differ by their bilinear difference: a step there predates REND-092 (the `fill_depth_m` driver reads the same);
- the water plan's text form writes ` lake` on a lake node's `wnode` line; a line without it reads as a lake when it names a mask (plans written before REND-092);
- cost, RTX, `material-bench --perf`, 12 poses at 2560 x 1440, the function on (2026-12-11): after minus before -0.046 ms on the mean (bar 0.05 ms), -0.195 to +0.144 ms a pose, within the before runs' own spread of -0.189 to +0.247 ms;
- the F9 pose (2026-12-11): main's 91 nodes with a level were all lake nodes; with REND-092 none carries one; the dominant-material view changes 6.6 % of its pixels.

#### Scenario: A lake edge across nodes
- **WHEN** a lake's shore runs across the edge of two nodes, one of them a lake node of the water plan whose mask is dry at the edge
- **THEN** each ground point of the edge has the same liquid depth from either node, the fill depth there

#### Scenario: A lake node under its mask
- **WHEN** a lake node's mask is wet at a fragment below the lake's level
- **THEN** its liquid depth is at least `W_lake - h` (seabed under the water), and where the mask is dry it is the same as without the lake term

#### Scenario: A dry basin below the sea
- **WHEN** a node that is not sea holds ground below the sea level and no fill
- **THEN** its liquid depth is 0 (dry ground, not seabed)

#### Scenario: The CPU and the GPU
- **WHEN** the shader's liquid read runs on the draw's node words, heights and fill depths
- **THEN** it equals `liquid_depth` bit for bit
