# 0133 The layer is read smoothed away from water (amends 0122 point 1)
Status: accepted (owner, 2026-12-05; drafted by the explorer, 2026-12-04); point 1 amended by ADR 0144 for the local relief term (a level fade replaces exact centres)
Date: 2026-12-04
Source: S-Erosion-6 D3 (owner, 2026-12-03: C+, e3p to main); SPIKE-149 (`spikes/o3-upscale/results/results.md`); the owner's flight of main, e3p and e3r2, 2026-12-03; S-Erosion-7 E1; ADR 0122

## Context
- ADR 0122 point 1 requires the drawn ground to equal the stored `B + L` at every layer cell centre.
- The stored `L` is baked on a 102 m grid; an exact read reproduces its steps and terrace rows in close-range terrain.
- SPIKE-149 and the owner's flight (2026-12-03) showed that a smoothed runtime read of `L` removes the dominant 102 m step artefacts without a re-bake.
- Baked lake levels and shores were computed on the plain read and must not move at water.

## Decision
1. On the baked lakes (their water, bowls and the rims of the bowls) ADR 0122 point 1 continues to hold: the layer uses the plain read, so baked levels, rims and the rim floor of the bake stay as they are. At the sea the plain read holds where the specs' wet estimate marks a cell wet; where the estimate misses, the sea's shore is the smoothed read's.
2. Away from water, ADR 0122 point 1's exact-at-centres guarantee is lifted: the layer is read smoothed. The kernel, the transition and the fine-detail anchoring are owned by the generator specs (GEN-187, GEN-205).
3. The transition between the two depends only on baked water and the sea, never on a live flood, so an edit moves no height outside its footprint (CON-29).
4. ADR 0122 point 2 (the term is 0 on a river line) is unchanged.

## Consequences
- Every height tile over a layer re-keys through the specs' read and halo versions; lit goldens over the layer move as a declared change (ADR 0017).
- Gates and tests that verify the stored `B + L` read the plain surface; the viewer reads the smoothed one away from water.
- The wet test at the sea is an estimate checked by a tier-A and a bench falsifier (GEN-205, TEST-189), not a bound. A miss moves only the drawn sea shore, by at most the gap of the two reads; no level, bound or flood depends on it.
- Roughness the smoothing removes is for a separate bounded pass, not for the 102 m grid.

## Licences of adopted code or techniques
None.
