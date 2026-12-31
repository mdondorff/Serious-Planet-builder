# SPIKE-171: the rain of far tiles: how visible, averages or more points

Opened: 2026-12-30
Exit: outside a sprint (the owner's order, 2026-12-30)
Question: how visible is it that a far tile stores its rain as 9 x 9 point samples; do averages or more points fix it, at what build time and memory; do the blocks at 300 km and the coarse shadow map have the same cause?
Hypothesis: averages over the ground round each point show less than points and change less with the level (the owner's order asks for the comparison; written down after the work).
Constraints: no Rasierklinge and no GPU: pictures from the CPU, times are hints; the new rain (`MONSOON_LAND` = `Heat`) as the base.
Out of scope: the frame time, the look through the renderer, switching the new rain on.
Evaluation (quantitative): rain error on land against the 512-cell lattice, land whose colour changes from level 3 to 4, the step at tile borders, build time, bytes a tile; seeds 14 and 1.
Evaluation (visual): the seven pictures below: orbit, a level switch, 4,500 km, a second seed, 300 km, the coarse shadow map, the old rain.
Falsifier: no visible difference between the points and the full map from any height (written down after the work).
Code location: a picture tool outside the repository; the averages in the closed PR #2179; the map in `crates/generators/src/rain_map.rs`.

Finding: the dots are visible from about 3,000 km up; averages soften them and stay as inaccurate, one map of the planet removes them at every level for 3.2 MB.
Decision: promote the map (owner, 2026-12-31): ADR 0148 (proposed), GEN-243, STRM-091, REND-097, `openspec/changes/archive/2026-12-31-rain-map/`.

Status: closed 2026-12-31.

## Answer
1. **Visible from orbit, not from 300 km.** Dots along mountain ranges, clearest in deserts, and other dots after a level switch. Without the blocks of the old rain round them the dots stand out more.
2. **Averages against more points:** averages turn the dots into soft lines and cut the change at a level switch by about a third, but make the rain hardly more accurate (level 3: 7 to 8 % better, level 5: slightly worse) and pale the ranges. 17 x 17 points keep the ranges and cut the error by 33 to 43 %, for 416 B a tile and a new format. One rain map for the planet, read by the shader, is exact at every level for 3.2 MB.
3. **The blocks at 300 km are the old rain, not the far tiles.** Picture 5: the tiles' rain and the full map give the same blocks; the new rain has none. On 2026-11-29 the default ground colour read no soil or moisture (rain, temperature, slope and height only), so an edge of baked against neutral drivers could not colour it. Not compared with the owner's own picture, which is not in the repository.
4. **The coarse shadow map draws nothing.** The renderer lost it in #1109 (2026-11-03, ADR 0085); its fade REND-043 is deprecated. Drawn on the CPU it does show rounded blots and block edges of about 20 km (picture 6). `horizonworld` still loads it, and the code and the stored channel (53 MB) remain.

## Pictures
All with `MONSOON_LAND` on, except 6, 7 and the columns marked "flag off" of 5. "Today" is today's form of storing, 9 x 9 points.
### 1. From 9,000 km, seed 14
![](images/1-orbit.png)
### 2. The same ground before and after a level switch
The upper row is enlarged to the scale of the lower one.
![](images/2-level-switch.png)
### 3. From 4,500 km
![](images/3-from-4500-km.png)
### 4. Seed 1
![](images/4-seed-1.png)
### 5. Blocks at 300 km
Upper row 22.47 N, 21.09 W (`hills-300km`), lower row 10.09 N, 26.26 W.
![](images/5-blocks-at-300-km.png)
### 6. The coarse shadow map
Sun 4 degrees up from azimuth 300 degrees, 900 km across, bake before erosion.
![](images/6-coarse-shadow-map.png)
### 7. As picture 1 with the flag off
![](images/7-orbit-flag-off.png)

## Numbers
| | Today: 9 x 9 points | 9 x 9 averages | 17 x 17 points | 33 x 33 points | One rain map for the planet |
|---|---|---|---|---|---|
| Look from orbit | dots, change with the level | soft lines, pale at level 3 | short strokes at level 3, lines from level 4 | near the full map | the full map at every level |
| Rain error on land, level 3, rms, mm | 243 / 237 | 224 / 220 | 162 / 136 | 82 / 59 | 0 |
| The same, level 4 | 162 / 136 | 156 / 142 | 82 / 59 | 30 / 12 | 0 |
| The same, level 5 | 82 / 59 | 87 / 71 | 30 / 12 | 11 / 4 | 0 |
| Land whose colour changes visibly from level 3 to 4 (CIELAB distance over 5), % | 6.4 / 6.8 | 4.2 / 5.0 | 3.2 / 3.2 | 1.1 / 1.1 | 0 |
| Step at a border of levels 3 and 4, 99 % of the border, mm | 761 / 600 | 438 / 513 | 469 / 423 | 237 / 175 | 0 |
| Rain read of a tile, ms, one thread | 0.01 | 0.8 to 1.7 | 0.01 | 0.04 to 0.06 | none |
| Memory | 324 B a tile | the same | + 416 B a tile (3.4 %), 4.4 MB in the pool of 128 MiB | + 2,016 B a tile (17 %), 21 MB | 3.2 MB once |
| Format | - | none; climate version | slot, pack, shader | slot, pack, shader | a texture, shader |

- Base: `MONSOON_LAND` = `Heat` with its rounded mountain foot (the switch of #2167 on, in the lab only; owner, 2026-12-30). Pairs are seed 14 / seed 1, 115,000 random land points. "Error" is against the climate's own lattice (512 cells a face edge).
- 17 x 17 and 33 x 33: the memory is for the rain alone (`f16`); the temperature is smooth and stays at 9 x 9. The rows "Memory" and "Format" of the last three columns are computed, no product code exists; their errors, steps and read times are measured in the lab build. The last column is the reference itself.
- Build times are of the base with the switch off; the read does not depend on it. Build time of the whole tile through a block source: 17 / 18 / 15 ms at levels 3 / 4 / 5 with points, 21 / 20 / 19 ms with averages; level 6, where nothing changes, 14.0 / 14.4 ms. The in-memory runs scatter by up to 25 %, more than the difference. All tiles of levels 3 to 5 (8,064) cost about 7 s (in memory) to 35 s (block source) more of one thread, once.
- The averages read no more blocks of the bake than the heights of the tile do (16, 9 and 4 blocks at levels 3, 4 and 5; the same count with points).

With `MONSOON_LAND` off (`Lattice`), seed 14 / seed 1, level 3: error 315 / 322 mm with points, 292 / 302 with averages, 198 / 174 with 17 x 17 points; land that changes colour visibly from level 3 to 4: 16 / 22, 10 / 14 and 8 / 9 %. The order of the forms is the same.

## Method and limits
- Drawn on the CPU, not by the renderer: the product's tile selection (1080p), compact tiles, the point query's material weights, the look's default albedos, plain sun light. No atmosphere, water, cast shadows or texture detail, so the real contrast is lower from orbit.
- The terrain is `cpu-terrain-v1` over a bake of 2,048 cells a face edge, before erosion; the rain is the production climate's.
- The rain of the picture tool equals the rain the tiles store within 2 mm.
- Built with Rust 1.100.1 and stand-ins for `libm`, `png`, `blake3` and `toml`; the tool is not in the repository. Times are from 2 cores of a cloud machine: hints, no measurements.
