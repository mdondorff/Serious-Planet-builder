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
- The anchor's reach is 4 extents of level 0 within 1/1536 of the body's radius, and never less than today's quarter extent (REND-046): 4.1 km near the ground on a body of 6,371 km, a sixteenth of the rebuilds.
- The bound of the hidden ground (REND-049) takes the horizon into account, so a distant anchor does not lengthen the rays over low ground.
- The march picks its cell a thousandth of a texel ahead (REND-049). A few kilometres from the anchor an f32 position is half a millimetre coarse, and a ray almost along a grid axis crept along a cell's border to the step limit, which lit ground in full shadow (found by the numerics review; 192 steps instead of 26 also in milder cases).
- The reprojection of the shadow's history takes points from the camera, not from the anchor, so its precision does not depend on the anchor's distance (REND-050 as before).
- An update without any block still clears its dirty texels (REND-047); before, ground that left could stay when nothing replaced it.
- TEST-260: rebuilds and update work of a flight.

## Impact
- Specs: REND-046, REND-047 and REND-049 modified, TEST-260 added.
- Code: `crates/frame/src/clipmap.rs`, `crates/render/src/{march,resolve,shadow}.rs`.
- Look: a shadow's edge no longer moves by a fraction of a texel every 256 m, and its history is kept. Goldens: none expected (a still's first plan anchors at the camera).
- Time: not measured.

## Not covered
- A rebuild still lands in one frame: at the first plan, every 4.1 km, and when the finest texel changes (a climb or a dive through a tile level). Spreading it over frames needs a second clipmap beside the first (about 60 MB): a decision for the owner if stalls remain.
