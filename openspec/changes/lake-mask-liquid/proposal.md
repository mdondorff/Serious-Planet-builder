## Why
S-GroundTex-5 S3 (the lead, 2026-12-11; frame 65416 of the owner's flight, I1/I2): REND-092 reads a lake node's liquid as the fill depth, and the baked fill (GEN-120's pit depth) does not hold the lake stage's lakes. Under the piedmont lake of frame 65416 the material function therefore draws grass, not seabed: E2 changes 152,112 pixels of the material view there, most of them that lake's ground. The water pass already draws each lake under a per-pixel mask (REND-065).

## What Changes
- REND-092 (modified): a lake node carries its lake's level and its lake mask's atlas slot in its material word; the liquid depth is `max(sea, fill, lake)` with `lake` = `max(W_lake - h, 0)` where the lake's mask is wet (from 0.5, where the water pass draws the lake), and 0 where it is dry, on any other node, and on a lake node whose mask has no slot (no water pass, or the atlas full: the fill alone, as before).
- The node word: bit 30 the lake mark, bits 16 to 29 the mask's coverage atlas slot (0x3fff none), written by the renderer when it uploads the masks.
- TEST-233 (modified): tier A gains a lake node with the mask wet (the lake's depth over the ground, seabed under the water) and dry (unchanged); the lake edge scenario names the mask.
- Code: `planet_frame::surface_material::{NodeLiquid, liquid_levels, build_part_liquid, with_lake_mask_slot, lake_liquid, node_liquid_masked}`; matplan passes the lake levels; the terrain pass writes each lake node's slot (`water::lake_mask_slots`); the shader's `material_lake` (fragment stages only: it reads the coverage atlas) joins `material_liquid` in `material_drivers` and `sm_drivers`.
- Not in this change: the lake shore band (the parking list, the lead, 2026-12-11).

Expected golden changes: none expected (the function is off in every golden, and no golden scene holds a lake mask).
