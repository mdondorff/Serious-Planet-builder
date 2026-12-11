## Why
S-GroundTex-5 S3 (the lead, 2026-12-11; frame 65416 of the owner's flight, I1/I2): REND-092 reads a lake node's liquid as the fill depth, and the baked fill (GEN-120's pit depth) does not hold the lake stage's lakes. Under the piedmont lake of frame 65416 the material function therefore draws grass, not seabed: E2 changes 152,112 pixels of the material view there, most of them that lake's ground. The water pass already draws each lake under a per-pixel mask (REND-065).

## What Changes
- REND-092 (modified): the liquid depth is `max(sea, fill, lake)`, `lake` = `max(W_lake - h, 0)` on a node whose word carries the lake mark where its lake mask is wet (from 0.5, where the water pass draws the lake), W_lake its water record's level, else 0. The renderer sets the mark (bit 30) only in a frame that writes the node's water record and mask; an unmarked lake node reads the fill alone, as before. REND-092 gains the word's full map; bits 16 to 29 stay free (E5's flag and material index, the lead, 2026-12-11).
- REND-070 (modified): the tint still reads neither the water records nor the lake mask; the surface material's lake term reads both. The record and `lake_mask_at` move from the water module into the terrain shader's head (declared once).
- TEST-233 (modified): tier A gains a marked lake node with the mask wet (seabed under the water) and dry (unchanged) and the word's free bits; the lake term's GPU read is checked on frame 65416's material view.
- Code: `planet_frame::surface_material::{NODE_LAKE_BIT, LAKE_MASK_WET, with_lake_mark, lake_liquid, node_liquid_lake}`; `water::lake_marks`; the terrain pass marks the words; the shader's `material_lake` (fragment stages only) joins `material_liquid` in `material_drivers` and `sm_drivers`.
- Not in this change: the lake shore band (the parking list, the lead, 2026-12-11).

Expected golden changes: none expected (the function is off in every golden, and no golden scene holds a lake mask).
