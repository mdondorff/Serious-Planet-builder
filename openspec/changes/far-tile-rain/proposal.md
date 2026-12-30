## Why
A far tile stores the rain at 9 x 9 lattice points (GEN-021): 156, 78 and 39 km apart at levels 3, 4 and 5. The rain of a mountain range is one to three cells of 20 km wide. A lattice point hits a range or misses it, so a range shows as dots, and other dots at the next level. The ground colour reads this rain.

Where it shows: level 3 is drawn beyond about 6,100 km from the tile, level 4 beyond 3,050 km, level 5 beyond 1,525 km. From 300 km up the ground below is level 7 and 8 and is exact; level 5 is only near the horizon.

## What Changes
- GEN-021: a second form of the rain of a far tile, `FarRain::Mean`, the mean over the texel's footprint at levels 3 to 5. The block's layout, the slot and the shader do not change.
- It lands switched off (ADR 0118 point 2, routing rule 6): `FAR_RAIN` stays `Point`; no value, key, golden or store changes.
- The code is in the product crate before the look is decided because the owner asked for a draft PR with before and after pictures (owner, 2026-12-30; routing rule 5).
- The owner picks the form from the pictures (`spikes/far-tile-rain/results/results.md`). The averages are the only form that needs no new format, not the best looking one. More points or one rain map for the planet is a change of its own.

## Measured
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

## Impact
- Specs: GEN-021 modified.
- Code: `crates/generators/src/climate.rs`.
- Look, goldens, stores: none while it is off.

## Not covered
- Switching it on: `CLIMATE_VERSION` 3 (the mean also reads `read_direction` and `coarsehorizon::geographic_frame`), known answers of the mean (GEN-021), the goldens of far views, every stored tile's key.
- The switch-on of `MONSOON_LAND` is its own change and comes first or together with this one: both re-key every stored tile.
- `analytic_climate` and `height_climate` (fields without a bake): their rain is smooth and stays at points.
