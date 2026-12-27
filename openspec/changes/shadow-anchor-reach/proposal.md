## Why
The owner sees occasional stalls in frame time, after which the shadow map has updated (2026-12-27). A re-anchor of the clipmap rebuilds all 11 levels in one frame: about 19,800 blocks and 39,000 dispatches, where an ordinary update in flight has 90 to 1,400 blocks. It came whenever the camera was a quarter of level 0 from the anchor: every 256 m near the ground, 2.6 s at 100 m/s and 0.5 s at 500 m/s. No ADR, spec or spike gives a reason for the 256 m. The windows scroll with the camera, so a distant anchor needs no rebuild.

Compared with a CPU model of the march (not in the repository) over the baked alpine region at the place of frame 47911, 30 m up, 230,000 pixels; share of the ground whose visibility differs by more than 0.1:

| Sun | two near anchors | a near anchor and one 4.9 km away |
|---|---|---|
| 60 degrees | 0.000 % | 0.000 % |
| 25 degrees | 0.002 % | 0.015 % |
| 6 degrees | 0.464 % | 0.313 % |
| 2 degrees | 0.000 % | 0.012 % |

## What Changes
- The anchor's reach is 4 extents of level 0 within 1/1536 of the body's radius, and never less than today's quarter extent (REND-046): 4.1 km near the ground on a body of 6,371 km, a sixteenth of the rebuilds there. The factor falls as the finest texel grows with the camera's height; from a texel of about 16 m on the reach is the old one.
- The bound of the hidden ground (REND-049) takes the horizon into account, so a distant anchor does not lengthen the rays over low ground.
- After a step the march is in the cell past the border it crossed (REND-049). A few kilometres from the anchor an f32 position is half a millimetre coarse, and a ray almost along a grid axis crept along a cell's border to the step limit, which lit ground in full shadow (found by the numerics review; its second pass found the same at texels that are no power of two, where the quotient rounds). In the CPU twin no visibility of 120,000 rays changes at the anchor, one at 256 m.
- An update without any block still clears its dirty texels (REND-047); before, ground that left could stay when nothing replaced it.
- TEST-260: rebuilds and update work of a flight.

## Impact
- Specs: REND-046, REND-047 and REND-049 modified, TEST-260 added.
- Code: `crates/frame/src/clipmap.rs`, `crates/render/src/{march,shadow}.rs`.
- Look: a shadow's edge no longer moves by a fraction of a texel every 256 m, and its history is kept. Goldens: none expected (a still's first plan anchors at the camera).
- Time: not measured.

## Not covered
- A rebuild still lands in one frame: at the first plan, every 4.1 km, and when the finest texel changes (a climb or a dive through a tile level). Spreading it over frames needs a second clipmap beside the first (about 60 MB): a decision for the owner if stalls remain.
- The reprojection of the shadow's history (REND-050) sums anchor positions in f32: at 4 to 5.8 km from the anchor a point 1.7 m from the camera is looked up to 0.18 pixels aside (0.011 at 256 m), which can soften a shadow's edge at a walker's feet. Taking points from the camera removes it and moves four pixels of a golden by one step; it needs the golden review, so it is a change of its own.
- `gpu_shadow_frame` gave the planner an unordered tile list, so its clipmap was empty and its marches crossed the 0 m of a texture never written. It now has ground.
