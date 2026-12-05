## Why
#1822 (E1's halo) made the owner's tile streaming stall on main: at the owner's pose (`editor --regions ... --site -36.5636,-161.8364`, 25 km up) the view stays at 0 % (lag 8.11) where the build before it reaches 100 %. Bisected to #1822 and attributed (lanes/digest/look-S-Erosion-7-E1/stream-regression.md): the halo's wet tests read the baked lake mask cell by cell, ten locked lookups a cell (`lake_at` and 9 `bowl_at`), about 17,000 a block, from every generation worker; the smoothed read without the halo weight, and the halo without the lake mask or without the bowl lookups, are fast.

## What Changes
- `LakeMaskSource::window_flags` (default: the cell reads) returns the water and bowl flags of a window; `CommitLakes` and `MultiLakes` answer it with one lock of the mask cache a tile; the halo's block reads one window and its wet tests read the flags. The weights are the same bits; no version bump.
- GEN-205's Detail says so; TEST-195 covers it (the equality, the lock count, the tiling of `MultiLakes`, the halo's weights).

## Impact
- Specs: GEN-205 amended (generator-pipeline); TEST-195 added (testing).
- Code: `generators` (`lake_water`, `erosion`), `cache` (`lake_read`), `app` (`multiregion`).
- The tile streaming at the owner's pose ends its stall and reaches a stable `view 100%` (about 35 s after `ready`, against 5 s for the build before #1822: measured in the PR); the remaining lag is for a follow-up change.
