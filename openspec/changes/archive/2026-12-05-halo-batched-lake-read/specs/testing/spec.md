## ADDED Requirements

### Requirement: TEST-195 The halo reads the baked lakes a window at a time, with the same bits and one lock a tile
Tier-A tests SHALL cover GEN-205's batched lake read: the window flags equal the cell reads, the weights equal the cell by cell read, and a window takes the mask lock once a tile.

Verify: A
Status: active
Source: Lead 2026-12-05 (the tile-streaming regression of #1822, bisected: the halo's per-cell locked lookups; the owner's flight), GEN-205
Detail:
- `CommitLakes::window_flags` equals `lake_at` and `bowl_at` cell by cell over windows of many sizes and places, on the fixture's face and one it lacks, beyond the face's edge on every side, over water and dry bowl cells;
- a window that meets k tiles takes the mask lock k times (the tiles cached), and the same cells read one by one take it once a read (`CommitLakes::lock_takes`);
- the window of `MultiLakes` is made tile by tile: each tile is asked once, a tile no region holds is dry and a cell outside the face is dry;
- over a lake inside a face and one on its edge column the weights of a halo reading windows equal those of a halo whose source refuses the window (the cells one by one), and a block's wet tests make a twentieth of the cell reads inside a face;
- the bench in the real window at the owner's pose reaches a stable `view 100%` (the stall of #1822 is gone), and the time from `ready` to it is reported against the build before #1822 (in the PR, not a tier; a lag beyond it is for a follow-up change).

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-205's batched read has an assertion that cites GEN-205 and TEST-195

