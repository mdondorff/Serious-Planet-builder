# 0133 The layer is read smoothed away from water (amends 0122 point 1)
Status: proposed (explorer, 2026-12-04; for the owner's acceptance)
Date: 2026-12-04
Source: S-Erosion-6 D3 (owner, 2026-12-03: C+, e3p to main); SPIKE-149 (`spikes/o3-upscale/results/results.md`); the owner's flight of main, e3p and e3r2, 2026-12-03; S-Erosion-7 E1; ADR 0122

## Context
- ADR 0122 point 1 pins the fine detail to the stored samples so that the drawn ground equals the stored `B + L` at every layer cell centre.
- The stored `L` has 102 m cells, and its steps and rows show in the drawn ground (the terrace rows of the owner's frames); GEN-188's read is exact at the samples and so keeps them.
- SPIKE-149 on the bench: a 4-cell B-spline read of `L` with the pin kept (e3p) passed the six sanity bars, lowered the 102 m lattice peak of the slope spectrum from 39 / 14 / 80 / 19 to 7 / 6 / 12 / 10 (alpine, hills, piedmont, coast), and the owner flew it against main and picked it ("e3p is better").
- The smoothed read is not exact at the centres: a centre reads `1 4 1` of its row and column.
- At water the bake set levels and rims on the plain read; D1 bar 4 asks for no change of height on wet cells and their 1-cell shore ring.

## Decision
1. Point 1 of ADR 0122 holds where the plain read holds: on water and its 1-cell shore ring, and in the halo's zero zone (3 centre distances from a wet cell), the drawn ground equals the stored samples at the cell centres.
2. Away from water the layer's change is the smoothed read (GEN-205): the drawn ground at a centre is the base plus the smoothed change, not the stored sample. The fine detail stays pinned (0 at every centre).
3. Between the two, a weight ramps from 0 at 3 centre distances to 1 at 6 (GEN-205). It reads the baked water and the sea only; the live flood stays decided on the drawn surface, so no edit moves a height beyond its footprint (CON-29).
4. Point 2 of ADR 0122 (the term is 0 on a river line) is not touched; rivers are out of scope.

## Consequences
- Every height tile over a layer re-keys (`LAYER_READ_VERSION` 3, the halo's version); lit goldens over the layer move and go through golden-review as a declared change.
- Consumers that compare the drawn ground with the stored `B + L` at a centre read the plain read (`ErosionField::with_plain_read`, `ErosionLayer::change_at`); the bake's G-SURF gate keeps measuring the plain read.
- The stored samples are still the data; the drawn ground is a smoothing of them away from water, by a few metres on steep, rough ground.
- E2 adds the roughness the smoothing removes (a bounded pass), instead of the 6 m creases of the bench.

## Licences of adopted code or techniques
None.
