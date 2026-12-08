## Why
SPIKE-157 (S-GroundTex-1 E3) found the LOD seam of the lit ground in the stored texel normals, and found that the smooth `lod-step` ramp cannot show it: a smooth surface has the same normal at every scale. The bench needs a feature with relief at the scale of the level spacings, and a cheap reproduction (owner's P4: a defect is reproduced at the cheapest tier first) that the fix of O2 can be judged by.

## What Changes (E1 PR 2a)
- `lod-step-rough` (35 N, 130 E): the ramp of `lod-step` plus 8 directional waves (2,000 m wavelength halving to 16 m, amplitude 1.2 % of the wavelength, a constant slope per octave) under the ramp's windows; the height bounds carry the waves (`ROUGH_MAX_M`, sound and monotone, the existing cap test covers it); `VERSION` 2. `lod-step` is unchanged.
- The twin of the shader's per-level reads in the library: `tile_reads` (the bilinear texel normal and the bilinear climate of the compact tile of one level at a world point) and `lit_8bit`.
- The tier-A baseline (TEST-213): the twin is exact at tile texels; the smooth ramp changes by under 2/255 at every level pair 9 to 19; the rough ramp changes by more than 2/255 at a tenth of its points or more at the pairs 12-13 to 14-15 . The bar is in the spec with its reasons; the fix of O2 amends it to "none over 2/255". The measured shares of the twin (41, 58 and 37 %) are in the log of the run, not the spec.
- The poses file key `level_mask = true` writes `<pose>-levels.png`: the same plan on the debug path with the colour of each node's level, the input of the seam statistic of SPIKE-157 (`spikes/lod-seam-shader/results/harness/seam_levels.py`).
- Two poses of the committed file on the rough ramp (`rough-near`, `rough-mid`, lighting view); the tier-C test checks the level masks of its two poses (they hold the level colours and are not the lit picture); the rough feature is covered at tier A, the field and the seam.
- REND-073 and TEST-213 amended (Verify A, C unchanged).

## Impact
- No change of any existing scene, key, golden or look; the shader and the product crates are untouched. `lod-step` keeps its heights, so spikes' E4 inputs are unchanged.
- Not in this change: the endpoint views, the ground-detail oracle (E1 PR 2b, with its IDs), the fix of the seam (next sprint).

## Earth-specific values (ADR 0108 points 1 and 4)
Synthetic test tooling: the wavelengths and amplitudes are fixtures of the bench, not world parameters.

## Test fixtures
New tier-A tests in `materialbench.rs` (the twin at texels; the level seam on `lod-step` and `lod-step-rough`); `gpu_bench.rs` extended (the level masks). Nothing existing is relaxed.
