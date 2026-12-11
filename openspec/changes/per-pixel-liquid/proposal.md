## Why
S-GroundTex-5 E2 (order #242; owner's F9 frame 27989, 25.0 N 23.1 W, 56 km): the surface material function (REND-080) reads the liquid depth `max(W - h, 0)` with W the level of the whole node the water plan marks as wet. A lake node therefore takes shore or seabed materials over all its ground below the lake's level, and its neighbour does not: square, node-shaped blocks along the hills region's coast. The fragment already reads the bake's fill depth per pixel (the channel block, REND-079).

## What Changes
- REND-092 (new, renderer, beside REND-080): the liquid depth of a fragment is `max(sea, fill)`: `sea` = `max(W_sea - h, 0)` on a node the water plan draws as sea (a water node without a lake mask, REND-065), else 0; `fill` the fragment's fill depth (`tile_channels`, 0 where the tile has no bake). Lake nodes carry no level in the material word. Dry basins below the sea in a node that is not sea stay dry (the owner's canon, 2026-12-06, frame 11912).
- Known limit (lead, 2026-12-11): a dry basin below the sea inside a sea-marked node is drawn wet, and its edge to a node that is not sea is node-shaped (ADR 0051 option 1's limit); the fix is ADR 0051 option 3 (a per-vertex or per-texel ocean mask), not in this change.
- REND-080 (modified): its `liquid_depth_m` detail line points at REND-092; the node word's bit 31 becomes the sea mark.
- TEST-233 (new, testing): the oracles: a lake-edge fixture and the F9 pose with no node-shaped step; an ocean edge with no step; a dry basin below the sea in a node that is not sea stays dry; the known limit measured; CPU = GPU within TEST-226 (bit-exact); at most 0.05 ms.
- Code: `planet_frame::surface_material::liquid_depth` (the CPU function); `build_part` takes sea levels only (matplan passes the water nodes without a mask); the shader's `material_liquid(word, height, fill)`; `ground_probe::MaterialNodeCase` gains the fill depth.

Expected golden changes: none expected (the function is off in every golden; TEST-226's views draw with it on and are checked by the run).
