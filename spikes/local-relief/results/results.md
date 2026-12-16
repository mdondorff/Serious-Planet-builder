# SPIKE-166 Natural local relief: a driver-chosen relief of 12-200 m after the bake (S-GroundTex-8 E3)

Opened: 2026-12-16
Exit: S-GroundTex-8 E3 (mode P)
Question: can a text recipe per surface material give 12-200 m relief after the bake that reads as rock and meadow, not as uniform creases, within frame time unchanged and tile generation <= +25 %?
Hypothesis: replacing the crease band on land by recipe relief (noise or stamps) chosen by ADR 0138's material weights removes the worms, keeps the store bit-equal under GEN-187's pin, and costs about what the creases cost once the drivers are read at fixed cells.
Constraints: CPU canonical (CON-28), libm and integer hashes, bit-exact on any thread count (CON-14, CON-30); no planet-radius value in WGSL (CON-11); the store unchanged (pin at the layer's centres, SPIKE-113); no cut under a lake's level in its rim and shore band; one heavy job at a time; about 3 agent-days; sheet by 2026-12-18 12:00.
Out of scope: product geometry under 12 m; boulders and overhangs; lake extent and sill on the final surface (O8); a node-graph UI; the port to main.
Evaluation (quantitative): tile generation against main on the same tiles, 1 thread and all threads (<= +25 %); GPU twin against the CPU (bound declared before measuring: |GPU - CPU| <= 1 mm, CON-14's height bound); water-guard violations in the band (target 0); grid check (cell-phase RMS modulation and four-fold axis alignment of the relief's gradient) against main.
Evaluation (visual): look-compare sheets, columns main, noise, stamps, sub-12 m; poses at 1.8 m, 30 m and 300 m over the four bench regions (alpine at the owner's f47911 and f35510); sun 20 degrees up; CPU hillshade crops of five places.
Falsifier: the variants keep the worms or show a grid form, or cost over +25 % with no lever left.
Code location: branch `spike/local-relief` (throwaway; never merged).

RESULTS_BODY
