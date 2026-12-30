# The rain of far tiles: how visible, averages or more points

Asked by the owner, 2026-12-30. Change: `openspec/changes/far-tile-rain/`.

## Answer
1. **Visible from orbit, not from 300 km.** Dots along mountain ranges, clearest in deserts, and other dots after a level switch. The new rain (`MonsoonLand::Heat`) is calmer, so the dots stand out more.
2. **Averages against more points:** averages turn the dots into soft lines and cut the change at a level switch by about a third, but do not make the rain more accurate (level 5: slightly worse) and pale the ranges. 17 x 17 points keep the ranges and cut the error by about 40 %, for 416 B a tile and a new format. One rain map for the planet, read by the shader, is exact at every level for 3.2 MB.
3. **The blocks at 300 km are the old rain, not the far tiles.** Picture 5: the tiles' rain and the full map give the same blocks; the new rain has none. On 2026-11-29 the default ground colour read no soil or moisture (rain, temperature, slope and height only), so an edge of baked against neutral drivers could not colour it. Not compared with the owner's own picture, which is not in the repository.
4. **The coarse shadow map draws nothing.** The renderer lost it in #1109 (2026-11-03, ADR 0085); its fade REND-043 is deprecated. Drawn on the CPU it does show rounded blots and block edges of about 20 km (picture 6). `horizonworld` still loads it, and the code and the stored channel (53 MB) remain.

## Pictures
### 1. From 9,000 km, today's rain
![](images/1-orbit-old-rain.png)
### 2. The same with the new rain
![](images/2-orbit-new-rain.png)
### 3. From 4,500 km
![](images/3-from-4500-km.png)
### 4. The same ground before and after a level switch
The upper row is enlarged to the scale of the lower one.
![](images/4-level-switch.png)
### 5. Blocks at 300 km
Upper row 22.47 N, 21.09 W (`hills-300km`), lower row 10.09 N, 26.26 W.
![](images/5-blocks-at-300-km.png)
### 6. The coarse shadow map
Sun 4 degrees up from azimuth 300 degrees, 900 km across, bake before erosion.
![](images/6-coarse-shadow-map.png)
### 7. Seed 1
![](images/7-seed-1.png)

## Numbers
| | Today: 9 x 9 points | 9 x 9 averages | 17 x 17 points | 33 x 33 points | One rain map for the planet |
|---|---|---|---|---|---|
| Look from orbit | dots, change with the level | soft lines, pale at level 3 | short strokes at level 3, lines from level 4 | near the full map | the full map at every level |
| Rain error on land, level 3, rms, mm | 315 / 322 | 292 / 302 | 198 / 174 | 96 / 73 | 0 |
| The same, level 4 | 198 / 174 | 196 / 185 | 96 / 73 | 33 / 14 | 0 |
| The same, level 5 | 96 / 73 | 106 / 91 | 33 / 14 | 12 / 4 | 0 |
| Land whose colour changes visibly from level 3 to 4 (CIELAB distance over 5), % | 16 / 22 | 10 / 14 | 8 / 9 | 2 / 2 | 0 |
| Step at a border of levels 3 and 4, 99 % of the border, mm (seed 14) | 907 | 585 | 642 | 325 | 0 |
| Rain read of a tile, ms, one thread | 0.01 | 0.8 to 1.7 | 0.01 | 0.04 to 0.06 | none |
| Memory | 324 B a tile | the same | + 416 B a tile (3.4 %), 4.4 MB in the pool of 128 MiB | + 2,016 B a tile (17 %), 21 MB | 3.2 MB once |
| Format | - | none; climate version | slot, pack, shader | slot, pack, shader | a texture, shader |

- Pairs are seed 14 / seed 1, today's rain (`MonsoonLand::Lattice`), 115,000 random land points. "Error" is against the climate's own lattice (512 cells a face edge).
- 17 x 17 and 33 x 33: the memory is for the rain alone (`f16`); the temperature is smooth and stays at 9 x 9. The rows "Memory" and "Format" of the last three columns are computed, no product code exists; their errors, steps and read times are measured in the lab build. The last column is the reference itself.
- Build time of the whole tile through a block source: 17 / 18 / 15 ms at levels 3 / 4 / 5 with points, 21 / 20 / 19 ms with averages; level 6, where nothing changes, 14.0 / 14.4 ms. The in-memory runs scatter by up to 25 %, more than the difference. All tiles of levels 3 to 5 (8,064) cost about 7 s (in memory) to 35 s (block source) more of one thread, once.
- The averages read no more blocks of the bake than the heights of the tile do (16, 9 and 4 blocks at levels 3, 4 and 5; the same count with points).

With the new rain, seed 14 / seed 1, level 3: error 243 / 237 mm with points, 224 / 220 with averages, 162 / 136 with 17 x 17 points; land that changes colour visibly from level 3 to 4: 6.4 / 6.8, 4.2 / 5.0 and 3.2 / 3.2 %.

## Method and limits
- Drawn on the CPU, not by the renderer: the product's tile selection (1080p), compact tiles, the point query's material weights, the look's default albedos, plain sun light. No atmosphere, water, cast shadows or texture detail, so the real contrast is lower from orbit.
- The terrain is `cpu-terrain-v1` over a bake of 2,048 cells a face edge, before erosion; the rain is the production climate's.
- The rain of the picture tool equals the rain the tiles store within 2 mm.
- Built with Rust 1.100.1 and stand-ins for `libm`, `png`, `blake3` and `toml`; the tool is not in the repository. Times are from 2 cores of a cloud machine: hints, no measurements.
