# Tight LOD height bounds: today's looseness on the bench (S-Erosion-6 E4, baseline read, 2026-12-03)
Status: baseline read closed 2026-12-03 (spikes lane, `sonnet-spikes`); the change itself is open (E4, TEST-184).
Question (lead, 2026-12-02 23:55): how loose are the terrain tiles' height bounds on the 4-region bench today (the bound against the actual height range of each tile: p50, p95, max; the held-back tiles)? The tightness bar of E4 comes from this read.

## Finding
- **The bound's width is a fixed floor, not a function of the tile.** On tiles of level 20 (about 10 m a side) the bound's range has a median of 189 m (alpine), 22 m (hills), 78 m (piedmont) and 43 m (coast) against sampled height ranges of 1.8, 0.3, 0.9 and 0.1 m: bound over sampled 80, 77 and 74 at the median (alpine, hills, piedmont; 308, 123 and 159 at p95; 653, 192 and 501 at the maximum); coast tiles have a sampled range under 1 m, so the ratio is not defined (the bound is 400 times the sampled range). At level 22 the bound is as wide as at level 20 (199, 19, 84 and 42 m): the width stops falling at about level 18. With the cap shrunk to a ten-thousandth of its radius the median bound range stays at 156, 16, 77 and 40 m (the radius probe below): it does not come from the cap but from terms the cap does not enter (the base lattice cells the point reads, GEN-187's pin over a fixed reach of 4 cells).
- **The plan holds back leaves over most near-ground poses of the mountains.** Over 100 random poses 2 m to 1 km above the ground in each region (the window's LOD parameters, finest level 22): 89 % of the alpine poses, 61 % of the piedmont, 37 % of the hills and 29 % of the coast have at least one capped leaf (8,957, 4,908, 3,127 and 2,096 capped leaves); every capped leaf is a tile the ceiling keeps coarse because its bound leaves its morph interval no room (LOD-008, ADR 0074).

## Method
- `crates/app/examples/bound_read.rs` (committed with the E4 change): opens the bench as the viewer does (`WorldTerrain::open_regions_in_memory`, `.bounding_water()`), seed 14. The bench: the four regions of `S-Erosion-1-regions.toml` baked by main for S-Erosion-2 (`lanes/digest/sprints/S-Erosion-2-main/regions`, rivers off); the runtime field is the current main's code over them.
- Tiles: 300 random tiles per region and level (levels 10 to 22 in steps of 2) inside the region's box; a tile is read when its sampled maximum is above the sea (sea tiles skipped, so coast has fewer). The bound is `HeightField::height_bounds(dir, angular_radius)` for `planet_frame::lod::tile_extent` (the cap the plan builder asks); the sampled range is the range of 17 x 17 heights over the tile. The ratio counts tiles whose sampled range is at least 1 m.
- Held-back leaves: `plan_terrain_field` on 100 random poses per region (altitude 2 m to 1 km log-uniform above the ground, random heading and pitch, 1280 x 720, tau 3.0 as the window's), counting leaves with `capped` (ADR 0074). Raw: `raw/baseline-s2main.log.txt`, `raw/radius-probe.log.txt`.

## The read (bound range and sampled range in metres; ratio = bound range over sampled range)
| region | level | tiles | bound range p50 / p95 | sampled range p50 / p95 | ratio p50 / p95 / max | bound above the sampled max p50 / p95 |
|---|---|---|---|---|---|---|
| alpine | 10 | 300 | 4101.9 / 5463.0 | 936.3 / 1418.0 | 4.47 / 15.84 / 54.44 | 1464.3 / 2035.2 |
| alpine | 12 | 300 | 2050.8 / 3716.7 | 359.6 / 875.5 | 4.99 / 29.19 / 67.82 | 696.4 / 1605.8 |
| alpine | 14 | 300 | 894.3 / 1825.6 | 98.8 / 326.6 | 7.84 / 46.13 / 200.45 | 374.0 / 1012.1 |
| alpine | 16 | 300 | 443.1 / 1063.7 | 23.2 / 81.6 | 17.15 / 78.90 / 276.08 | 207.1 / 653.4 |
| alpine | 18 | 300 | 255.7 / 744.3 | 6.5 / 24.6 | 33.60 / 182.09 / 399.69 | 122.6 / 502.5 |
| alpine | 20 | 298 | 188.8 / 575.1 | 1.8 / 5.7 | 79.78 / 307.71 / 652.70 | 97.1 / 424.3 |
| alpine | 22 | 299 | 198.5 / 570.7 | 0.4 / 1.6 | 202.77 / 348.33 / 520.64 | 103.4 / 425.2 |
| hills | 10 | 300 | 298.2 / 2049.2 | 108.4 / 330.5 | 2.80 / 13.61 / 43.78 | 47.3 / 935.3 |
| hills | 12 | 300 | 190.2 / 1324.4 | 35.8 / 196.8 | 4.08 / 18.94 / 148.52 | 37.9 / 636.4 |
| hills | 14 | 300 | 58.6 / 277.3 | 10.1 / 86.7 | 5.30 / 19.37 / 109.47 | 22.9 / 146.1 |
| hills | 16 | 300 | 33.2 / 223.0 | 2.8 / 19.5 | 10.41 / 43.82 / 216.19 | 13.4 / 150.8 |
| hills | 18 | 300 | 20.0 / 200.9 | 0.8 / 6.7 | 22.93 / 56.56 / 103.82 | 7.4 / 141.5 |
| hills | 20 | 300 | 21.6 / 183.4 | 0.3 / 2.0 | 77.45 / 122.76 / 191.81 | 9.5 / 121.5 |
| hills | 22 | 300 | 18.7 / 192.5 | 0.1 / 0.4 | NaN / NaN / -inf | 7.4 / 140.8 |
| piedmont | 10 | 300 | 1963.4 / 5234.1 | 540.1 / 1465.1 | 3.14 / 17.26 / 43.11 | 565.2 / 1910.5 |
| piedmont | 12 | 300 | 775.9 / 2694.5 | 167.0 / 729.5 | 4.08 / 18.53 / 74.56 | 225.3 / 1182.7 |
| piedmont | 14 | 300 | 391.0 / 1575.5 | 57.1 / 258.1 | 6.62 / 28.51 / 100.45 | 164.7 / 719.4 |
| piedmont | 16 | 300 | 208.4 / 824.4 | 17.5 / 74.5 | 12.42 / 43.34 / 155.62 | 97.2 / 413.9 |
| piedmont | 18 | 300 | 119.5 / 462.4 | 4.0 / 16.5 | 27.54 / 85.46 / 399.34 | 56.5 / 268.6 |
| piedmont | 20 | 300 | 77.6 / 417.1 | 0.9 / 5.3 | 73.67 / 159.01 / 500.70 | 37.5 / 281.9 |
| piedmont | 22 | 300 | 83.9 / 324.7 | 0.2 / 1.2 | 212.06 / 370.28 / 586.58 | 41.9 / 251.4 |
| coast | 10 | 204 | 819.4 / 1201.6 | 22.4 / 58.1 | 32.64 / 129.95 / 256.01 | 394.1 / 565.4 |
| coast | 12 | 180 | 430.9 / 750.1 | 11.4 / 34.7 | 30.07 / 66.78 / 120.06 | 213.4 / 370.7 |
| coast | 14 | 188 | 95.7 / 218.9 | 3.8 / 11.7 | 22.49 / 52.14 / 92.67 | 49.2 / 150.5 |
| coast | 16 | 185 | 61.1 / 109.1 | 1.2 / 3.8 | 43.23 / 78.02 / 99.29 | 34.7 / 71.9 |
| coast | 18 | 185 | 44.2 / 84.1 | 0.3 / 1.0 | 48.40 / 90.25 / 93.14 | 25.5 / 53.6 |
| coast | 20 | 189 | 43.0 / 82.7 | 0.1 / 0.3 | NaN / NaN / -inf | 26.8 / 52.3 |
| coast | 22 | 177 | 42.3 / 98.9 | 0.0 / 0.1 | NaN / NaN / -inf | 25.7 / 60.3 |

## Held-back leaves near the ground (100 poses a region)
- **alpine**: 89 of 100 poses with a capped leaf (89.0 %), 8957 capped leaves by level {13: 20, 14: 577, 15: 1481, 16: 1653, 17: 2285, 18: 2159, 19: 456, 20: 157, 21: 169}
- **hills**: 37 of 100 poses with a capped leaf (37.0 %), 3127 capped leaves by level {16: 37, 17: 220, 18: 753, 19: 906, 20: 577, 21: 634}
- **piedmont**: 61 of 100 poses with a capped leaf (61.0 %), 4908 capped leaves by level {14: 87, 15: 207, 16: 605, 17: 944, 18: 970, 19: 986, 20: 1074, 21: 35}
- **coast**: 29 of 100 poses with a capped leaf (29.0 %), 2096 capped leaves by level {19: 499, 20: 1450, 21: 147}

## The floor: the same level-20 tiles with the cap shrunk (`--radius-probe 20`)
| region | cap radius x | bound range p50 (m) | p95 (m) | sampled range p50 (m) |
|---|---|---|---|---|
| alpine | 1 | 186.3 | 576.3 | 1.94 |
| alpine | 0.1 | 164.7 | 551.9 | 1.62 |
| alpine | 0.01 | 166.9 | 566.0 | 1.92 |
| alpine | 0.001 | 162.6 | 524.1 | 1.70 |
| alpine | 0.0001 | 156.2 | 515.6 | 1.83 |
| hills | 1 | 19.6 | 190.2 | 0.27 |
| hills | 0.1 | 17.9 | 216.1 | 0.26 |
| hills | 0.01 | 16.6 | 154.8 | 0.26 |
| hills | 0.001 | 17.8 | 174.9 | 0.28 |
| hills | 0.0001 | 15.8 | 195.2 | 0.26 |
| piedmont | 1 | 95.5 | 334.3 | 0.96 |
| piedmont | 0.1 | 84.9 | 332.7 | 1.01 |
| piedmont | 0.01 | 86.6 | 370.8 | 1.02 |
| piedmont | 0.001 | 79.5 | 320.5 | 0.85 |
| piedmont | 0.0001 | 77.3 | 333.9 | 0.91 |
| coast | 1 | 48.5 | 92.4 | 0.10 |
| coast | 0.1 | 36.7 | 93.0 | 0.11 |
| coast | 0.01 | 39.7 | 84.5 | 0.11 |
| coast | 0.001 | 38.8 | 78.2 | 0.12 |
| coast | 0.0001 | 40.2 | 82.0 | 0.12 |

## Reading (an inference from the numbers, not measured further)
- The bound range at a vanishing cap is the sum of independent intervals that do not shrink with the cap: the lattice cells the base read touches (with the ADR 0028 widening of one cell) and the pin term, `(dlo - whi, dhi - wlo)` with `whi`, `wlo` over a cap widened by `PIN_REACH_CELLS` = 4 cells (`erosion.rs`), which is twice the detail's range at the widest. The floor scales with the local detail amplitude (alpine 156 m, hills 16 m), which fits the pin term.
- A bound that holds a point as `height(c) +- L r` (a Lipschitz bound about the centre) would shrink with the cap: for the 10 m tile of the alpine with a slope of 1 it is 10 m, against 160 m today. E4's change is that kind of bound, intersected with today's.
- Not measured here: which of the two terms (base scan, pin) holds the floor on each region (an experiment in `generators` with the terms separated is the first step of the change), and the bounds of a real bake of today's main (the bench is the S-Erosion-2 bake; the runtime code is main's).
