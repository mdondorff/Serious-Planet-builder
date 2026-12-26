## Why
The owner's report (`docs/parking.md`): from a loaded view, a small turn and back loads parts of the first view again; detailed tiles are dropped and initialized again.

Cause: the viewer sets its tolerance from the start size (`--tau 6` at 1440 is 3 px at the default 1280x720). `lod_for_size` gave a resized window the new viewport height and kept the 3 px, so `viewport_h_px / tau_px` went from 240 to 480 in a window grown to 1440 high. R then exceeds the cap of 24,000 resident tiles (VIEW-070), `degrade` (STRM-006) keeps the view and merges tiles outside it, and every turn drops and loads tiles.

Measured in the managed loop over the baked alpine region (seed 14, K5 and K7 change, local relief), at the place of the owner's frame 47911, 30 m above the ground, cap 24,000:

| Count | 480 (grown window, main) | 240 (this change) |
|---|---|---|
| tiles of the view | 8,688 | 2,684 |
| tiles of R | 45,030 | 11,629 |
| first view's tiles dropped by a turn of 10 degrees | 503 | 0 |
| loaded on the turn back from 10 / 40 / 90 degrees | 857 / 3,332 / 7,689 | 0 / 0 / 0 |
| most nodes of a view that read the fine-channel atlas (1,024 slots) | 1,823 | 534 |

The owner's frame 47911 had 8,086 plan nodes, which only the 480 ratio reaches at that place. The owner maximised the window by hand (owner, 2026-12-26).

## What Changes
- `LodParams::for_target_height`: the tolerance keeps its share of the height. The window's resize uses it on the start's parameters (`resized_lod`, VIEW-006).
- `lod_for_size` is removed: at a constant ratio the parameters cannot fail their check. Its test pinned the kept 3 px (the fault) and is replaced by one of the new rule.
- TEST-257: the turn and back in a grown window, tier A, counts only.

## Impact
- Specs: VIEW-006 modified, TEST-257 added.
- Look: a window that grew draws at the intended 6 px of 1440 instead of 3 px, so its ground is coarser than the owner has seen in a grown window, and equal to that of `--size 2560x1440`. `--tau 3` asks for the finer one, over the cap. A window that shrank keeps the start's tile count, where main gave it fewer tiles.
- Goldens: none expected (no test resizes the plan's parameters).

## Not covered
- A tolerance finer than the default (`--tau 3`) still puts R over the cap and reloads on every turn. Raising the cap or fitting R without the view direction is a separate decision.
