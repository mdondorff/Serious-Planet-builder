## Why
The owner's look at frame-11645 (2026-12-05): "at this spot, this is the original shape". The bead chain of ledges sits in a zero-weight blob of the water halo, made by the sea estimate: in a deep alpine trench (base 500 to 650 m, stored change about -400 m) the drawn ground stands 110 to 166 m over the sea, and the margin at the steepest slope (133.5 m) marks the ledge cells wet (lanes/digest/look-S-Erosion-7-E1/spot-attribution.md). The same margin makes the tile streaming's halo work heavy at the owner's pose (stream-regression.md).

## What Changes
- The sea's wet test is two tests: the estimate rules a cell out (as before: the lowest base plus faded plain change at its centre and corners at or under the sea plus the margin makes it a candidate), and a candidate is wet only where the plain surface at one of its five points stands at or under the sea plus a quarter of the margin (the centre's surface is its estimate; a corner's is read only where its estimate is within the margin).
- A block's weights are made from the wet flags of its own block and its eight neighbours, each block's flags tested once (a memo): the nine windows that overlap no longer redo each other's cells; the same bits as testing the whole window.
- `WATER_HALO_VERSION` 4: the wet set at the sea changes (a declared change: fewer false wets in deep trenches); lit goldens that hold such ground may move (golden-review, ADR 0017).
- GEN-205 amended; TEST-196 added.

## Impact
- Specs: GEN-205 (generator-pipeline); TEST-196 (testing).
- Code: `generators` (`erosion`, `water_halo`).
- Falsifier (wet by a direct read with a halo weight over 0) and bars 1 to 4 and 6 on the four S7 bench regions, and the streaming time at the owner's pose: in the PR.
