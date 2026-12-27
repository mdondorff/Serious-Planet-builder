## Why
The owner sees occasional stalls in frame time, after which the shadow map has updated (2026-12-27). A plan of the clipmap lands in one frame and that frame gathers all of it. A re-anchor (the camera a quarter of level 0 from the anchor: 256 m at 1 m texels) rebuilds all 11 levels, and a block runs over its whole cell of 128 x 128 texels however small its tile is.

Counted with the planner over the baked alpine region (seed 14, a lab run that is not in the repository), at the place of frame 47911, 100 m above the ground, one pass of a full rebuild:

| Count | main | this change |
|---|---|---|
| blocks | 19,828 | 19,828 |
| workgroups | 3,418,672 | 285,091 |

## What Changes
- The plan carries per block the box of the texels its tile can cover (REND-046), computed with the plan on its worker.
- The gather runs over that box (REND-047). The bytes it writes are the same. The number of dispatches, the clears and the mips do not change.
- TEST-259: a limit on the workgroups of a full rebuild.

## Impact
- Specs: REND-046 and REND-047 modified, TEST-259 added.
- Code: `crates/frame/src/clipmap.rs`, one line of `crates/render/src/shadow.rs`.
- Look and goldens: none.
- Time: not measured. That the rebuild causes the stalls the owner sees is inferred from its size and its moment.

## Not covered
- A rebuild still lands in one frame and still records about two dispatches per block (about 39,000). Spreading it over frames is the next change.
