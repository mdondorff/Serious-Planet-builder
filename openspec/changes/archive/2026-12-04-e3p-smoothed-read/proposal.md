## Why
Main reads the erosion layer's `L` (102 m cells) through GEN-188's monotone cubic: smooth between the stored samples, exact at them, and so it shows the samples' own steps and rows (the 102 m terrace rows of the owner's frames). S-Erosion-6 (SPIKE-149) tried edge-directed reads, a warp, a learned read and a 4-cell kernel with 6 m creases on the bench; the owner flew main, e3p and e3r2 on 2026-12-03 and picked e3p, and D3 (owner, C+) sends it to main in S-Erosion-7 with one bounded roughness pass (E2) in place of the creases. S-Erosion-7 E1 (owner, 2026-12-04).

## What Changes
- The field reads the layer's change as the plain read (GEN-188, unchanged, exact at the stored samples) blended with a smoothed read, the cubic B-spline over the same 4 x 4 stencil, by a weight: 0 on water and its 1-cell shore ring, 1 away from it, ramping across 3 to 6 centre distances (the form S-Erosion-6's bar 4 passed). GEN-187's pin stays.
- The weight comes from the water halo: the baked lake mask and the sea at the cell centres, made per block of 32 x 32 cells and kept in a memo shared by the world's fields. The world gives it the commit's baked lakes; the live flood (GEN-204) is decided on the drawn surface as before, so flood, tint and water read one surface and no edit moves a height beyond its footprint (CON-29).
- The height bounds hold both reads (the layer's range over a cap, the tight range's grid extremes, its 4 x 4 window hull); the bounds read no weight.
- `LAYER_READ_VERSION` 3 and the halo's version enter the field's keys. No crease is added.

## Impact
- Specs: GEN-205 added (generator-pipeline); GEN-112, GEN-187, GEN-188, GEN-203 amended; TEST-189 added (testing).
- Code: `generators` (`erosion_layer`, `erosion`, `water_halo`, `height_fields`, `pipeline_catalog`), `app` (`worldfield`: the halo of the commit's lakes).
- The drawn ground changes everywhere the layer is read, away from water (a look change: D3, the owner's flight); every height tile re-keys; goldens that read a layered field change (declared in the PR). The bake, the layer's stored change and the stage manifest do not change.
