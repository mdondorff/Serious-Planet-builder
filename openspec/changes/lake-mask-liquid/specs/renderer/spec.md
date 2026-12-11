## MODIFIED Requirements

### Requirement: REND-070 The terrain tint is the height above the sea's level
The terrain pass SHALL tint the ground of both lit fragments by its height above the sea's level, whatever the water pass records. The tint SHALL read neither the water pass's node records nor the lake mask, so no node edge, mask edge or record boundary cuts the tint; only the surface material's liquid term (REND-092) reads them, gated by the water pass's own draw predicate. The water pass alone draws a lake's water over ground the live terrain puts under the lake's level (REND-065).

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option D; owner's frames 4604 and 11912), lead 2026-12-11 (S3, owner's I1/I2; a downstream fix by the fix-at-source rule's reason: lakes are live (GEN-204 flood, LiveLakes), so the baked fill channel cannot hold them, and the water pass's mask is the live answer, REND-065), lead 2026-12-05 (the regression of #1818: the lake-level tint cut green land and sand along node edges; owner's frames 55698, 7317, 19035), REND-030, REND-065, CON-07, CON-28
Detail:
- the terrain shader takes `in.height - g.extra.x` (the sea's level) for the shading and the detail of both lighting paths; the water pass's per-node record, the lake mask function and the draw predicate (`water_drawn`) are declared once in the terrain shader's head; the tint reads none of them (the lit tail and the atmosphere path name none), the surface material's lake term reads the record under the predicate
- the tint of ground under a lake's level that the water pass covers shallowly, or not at all, is the sea-level tint (green land stays green where the lake is shallower than the water's transparency); a tint against the lake's own level, continuous at a mask edge, is a separate decision of the owner
- history: #1818 tinted a lake node's ground against the lake's own level where its mask was wet and gave ground under the sea's level the sea-level height where the mask was dry or the node had no record; that cut the tint along the cells of the mask and the nodes of the plan

#### Scenario: Ground between the stripes
- **WHEN** a lake's mask is wet on diagonal stripes over ground under the level
- **THEN** every pixel the water pass draws no water on is the pixel of the same frame without the water plan: no cut along the stripes

### Requirement: REND-092 The surface material's liquid depth is the fragment's own
The surface material function (REND-080) SHALL read a fragment's liquid depth as `max(sea, fill, lake)`: `sea` is `max(W_sea - h, 0)` on a sea node (a water node of the plan whose body is not a lake, `WaterNode.lake` false), W_sea that node's level and h the fragment's height, else 0; `fill` is the fragment's fill depth (`tile_channels`, REND-079; 0 where the tile has no bake); `lake` is `max(W_lake - h, 0)` on a node whose material word carries the lake mark where the water pass draws its water (REND-065's predicate: below the level, its lake mask wet), W_lake the level of its water pass record, else 0. A lake node SHALL carry no level in its material word; the renderer SHALL set its lake mark only in a frame that writes its water record. The CPU functions `liquid_depth` and `lake_liquid` are the authority; the shader SHALL compute them bit-exact, the lake term from the cover it samples. Known limit: a dry basin below the sea inside a sea node is drawn wet; the fix is a per-texel ocean mask (ADR 0051 point 6, the tile-local mask).

Verify: A, B, C
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; the sea term gated by the node's sea mark; S3, the lake's level under its mask, frame 65416; the word's free bits for E5), owner's F9 frame 27989 (2026-12-10), REND-080, REND-079, REND-065, ADR 0051 point 6
Detail:
- why: REND-080 read `max(W - h, 0)` over every node the water plan marks as wet, W that node's level, so a lake node took shore or seabed materials over all its ground below the lake's level and its neighbour did not: node-shaped blocks along the hills region's coast (F9 27989);
- the sea term stays per node because the fragment has no ocean signal: ungated it would draw every dry depression under the sea as seabed (the owner's canon, 2026-12-06, frame 11912; GEN-210 lifts only cells whose base is above the sea);
- across a node edge the liquid depth of one ground point is then a function of the point's `h` and `fill` alone, except between a sea node and one that is not where `h < W_sea` (the known limit);
- the node material word (lane w of the node's tile reference):

  | Bits | Field | Written by |
  |---|---|---|
  | 0 to 7 | the rule word (REND-080) | the material plan |
  | 8 to 15 | a sea node's level slot in the table's uniform (REND-080's slots) | the material plan |
  | 16 to 29 | free (E5 plans a per-tile one-material flag and a material index here) | none |
  | 30 | the lake mark | the renderer, on every lake node in a frame that writes the water records |
  | 31 | the sea mark | the material plan |
- why the lake term (S3): the baked fill (GEN-120's pit depth) does not hold the lake stage's lakes, so under the piedmont lake of frame 65416 the fill alone drew grass under the water;
- the lake term reads the node's water pass record (its level and mask word, group 0 binding 2) and gates by the water pass's own draw predicate, one WGSL function (`water_wet`: `W - h > 0` and the cover wet from 0.5; the cover is the lake mask's read, 1 on a lake node whose mask has no atlas slot, as the water pass draws it), so it changes no pixel the water pass leaves dry (REND-070's stripes scenario holds); the renderer marks every lake node in a frame with a water pass; a lake node without the mark (no water pass in the frame) reads the fill alone;
- GEN-221's CPU liquid (the body's connected sea by its ocean mask, and lakes where the source holds them) stays the authority; REND-092's presentation stands the lake's mask in for a lake's extent and the sea node's mark in for the ocean mask;
- the fill is read per node (its channel block or its atlas level, REND-079), so across an edge of two levels the two reads of one ground point can differ by their bilinear difference: a step there predates REND-092 (the `fill_depth_m` driver reads the same);
- the water plan's text form writes ` lake` on a lake node's `wnode` line; a line without it reads as a lake when it names a mask (plans written before REND-092);
- cost, RTX, `material-bench --perf`, 12 poses at 2560 x 1440, the function on (2026-12-11): after minus before -0.046 ms on the mean (bar 0.05 ms), -0.195 to +0.144 ms a pose, within the before runs' own spread of -0.189 to +0.247 ms;
- the F9 pose (2026-12-11): main's 91 nodes with a level were all lake nodes; with REND-092 none carries one; the dominant-material view changes 6.6 % of its pixels.

#### Scenario: A lake edge across nodes
- **WHEN** a lake's shore runs across the edge of two nodes, one of them a lake node of the water plan whose mask is dry at the edge
- **THEN** each ground point of the edge has the same liquid depth from either node, the fill depth there

#### Scenario: A lake node under its mask
- **WHEN** a marked lake node's mask is wet at a fragment below the lake's level
- **THEN** its liquid depth is at least `W_lake - h` (the seabed under the water), and where the mask is dry it is the same as without the lake term

#### Scenario: A dry basin below the sea
- **WHEN** a node that is not sea holds ground below the sea level and no fill
- **THEN** its liquid depth is 0 (dry ground, not seabed)

#### Scenario: The CPU and the GPU
- **WHEN** the shader's liquid read runs on the draw's node words, heights and fill depths
- **THEN** it equals `liquid_depth` bit for bit
