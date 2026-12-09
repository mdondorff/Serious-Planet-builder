# look-review: SPIKE-160 E5 final sheet (spikes lane, 2026-12-09)
Sheets: the ten `sheet-*.png` here (crusader, look-compare e5-final, RTX, 2560 x 1440, spike/e5-gpu on c45b7c2b3); all opened. Reference: `today` (main's ground detail at the same poses). Path: the material bench (production tile, lit and atmosphere path; synthetic terrain, no bake, no world).

| # | Pose | Box (sheet px) | Canon line | Mechanism | On the reference? | Crop |
|---|---|---|---|---|---|---|
| 1 | ramp-300m-sun10, M1 | x 855-1709, y 200-506 | grids must be invisible | M1's 64 m cells as squares of different brightness. Probable: the cell's turn rotates the normal map's mean tilt (Ground037 1.16 deg, Rock030 3.8 deg, measured on the maps), so at a 10-degree sun each cell's mean shading differs by about 12 %. Runtime, the method's own lattice. | no | crop-1.png (M2 at the same box: crop-1-m2.png, no grid) |
| 2 | pad-30m-sun10, M1 | x 855-1709, y 130-506 | grids must be invisible | the same: straight cell edges of the 64 m lattice | no | crop-2.png |
| 3 | pad-eye-sun30, M1 | x 855-1282, y 300-506 | grids must be invisible | faint parallel stripes at the texture period (REND-082's fail) | no | crop-3.png |
| 4 | ramp-300m-sun30, M1 | x 855-1709, y 200-506 | grids must be invisible | finding 1 at a 30-degree sun: faint (my reading, not measured) | no | crop-4.png |

M2: no canon finding on any of the ten sheets.

Not canon lines, listed for the owner's look (my readings, not measured):
- Both methods draw the cone darker than today (Rock030's short normals).
- The red sky in the diff panels is the exposure adapting to the darker ground; the sky is drawn the same (pad-eye-sun10's sky diff is zero).

Proposed source fix for 1, 2 and 4 (loader, not built; the lead decides): remove each normal map's mean tilt at import (subtract the mean x and y in linear space), as the albedo's low frequencies are flattened. This does not fix 3 (M1's tiling inside a cell).
