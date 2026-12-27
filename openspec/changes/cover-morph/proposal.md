## Why
STRM-016 requires that, with every tile of R resident, the cover is the plan node for node. The cover's nodes carry the interval of a root (`morph_start_m = morph_end_m = 1e30`), so they do not morph. A frame of a turn or a flight whose newest plan is not usable or does not cover the view (STRM-016) is drawn from the cover, so its ground is unmorphed, and the morph returns when the camera stops. This fits the owner's report of 2026-12-22 (`docs/parking.md`: sharper while turning, blurrier when still; the LOD blend changes with the rotation); that it is its cause is not proven without a look in the viewer, so the parking entry stays until then.

## What Changes
- `TileBounds` carries the morph start of each level from the selection R was made from; an exact node of the cover takes its level's interval (LOD-017). A stand-in and a root keep `[1e30, 1e30]`.
- TEST-256: a work-count benchmark of a turn and back and of a flight, tier A, in the existing CI shards on Windows and Linux. It gates counts and no time (CON-20).

## Impact
- Specs: LOD-017 and TEST-256 added; STRM-016 reads as before.
- Code: `crates/frame/src/{lod,residency,pipeline}.rs`, `crates/frame/tests/turn_and_flight.rs`.
- Counts, main 47350b782 to this change: exact nodes drawn without the plan's morph 26,251 to 0 on the turn, 18,655 to 0 on the flight (TEST-256).
- Goldens: none moved (tier C on both software adapters); a settled frame does not change (its plan is unchanged).

## Not covered
- The start of a level's morph in a plan is the largest over the leaves in view, so on steep ground it moves with the yaw (under 6 % of the end distance in the measured cases). R's start covers every direction. The two differ by that amount when the camera stops. Taking the start from every direction in the plan moves plan snapshots and makes the selection visit more tiles than the `lod_prune` test allows: an owner decision.
- The reload after a small turn in a grown window: fixed by `resize-keeps-lod-ratio` (VIEW-006, TEST-257). TEST-256 covers the turn where R fits the cap.
- In flight R is that of an earlier position. On steep ground its start for a level can then be too early for the leaves of the new position, and a level R has no leaf of stays unmorphed. On main every level border of a cover was unmorphed.
- The cover carries no edge masks, so an edge the plan stitches (LOD-008, ADR 0074) is not stitched in a cover frame. This is as on main.
