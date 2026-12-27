## Why
STRM-016 requires that, with every tile of R resident, the cover is the plan node for node. The cover's nodes carry the interval of a root (`morph_start_m = morph_end_m = 1e30`), so they do not morph. A frame whose plan was made for another camera is drawn from the cover, so every frame of a turn or a flight draws unmorphed ground, and the morph returns when the camera stops. The owner saw it on 2026-12-22 (`docs/parking.md`: sharper while turning, blurrier when still; the LOD blend changes with the rotation).

## What Changes
- `TileBounds` carries the morph start of each level from the selection R was made from; an exact node of the cover takes its level's interval (LOD-017). A stand-in and a root keep `[1e30, 1e30]`.
- TEST-256: a work-count benchmark of a turn and back and of a flight, tier A, in the existing CI shards on Windows and Linux. It gates counts and no time (CON-20).

## Impact
- Specs: LOD-017 and TEST-256 added; STRM-016 reads as before.
- Code: `crates/frame/src/{lod,residency,pipeline}.rs`, `crates/frame/tests/turn_and_flight.rs`.
- Counts, main 47350b782 to this change: exact nodes drawn without the plan's morph 87,778 to 0 on the turn, 57,799 to 0 on the flight.
- Goldens of frames drawn from the cover can change; a settled frame does not (its plan is unchanged).

## Not covered
- The start of a level's morph in a plan is the largest over the leaves in view, so on steep ground it moves with the yaw (up to 5 % of the end distance in the measured cases). R's start covers every direction. The two differ by that amount when the camera stops. Taking the start from every direction in the plan moves plan snapshots and makes the selection visit more tiles than the `lod_prune` test allows: an owner decision.
- The reload after a small turn in a grown window: fixed by `resize-keeps-lod-ratio` (VIEW-006, TEST-257). TEST-256 covers the turn where R fits the cap.
