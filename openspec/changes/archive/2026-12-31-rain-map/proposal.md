## Why
A tile stores its rain at 9 x 9 points (GEN-021). At levels 3 to 5 they are 156 to 39 km apart, wider than the rain of a mountain range, so the ground seen from about 3,000 km up shows dots that change at every level switch (`spikes/far-tile-rain/results/results.md`). The owner chose the planet-wide map over averages and over more points (2026-12-31).

## What Changes
- GEN-243: one rain map a planet, at most 512 cells a face edge, with a key and a check of a tile against it.
- STRM-091: the map is a record of the global bake (kind 22), added to an older store without baking again.
- REND-097: the shader reads the map for tiles of levels 0 to 5; a tile built from other rain reads its own.
- REND-094: the one-material flag bounds the rain with the map's range too.
- REND-027: names the exception.
- REND-074: the probe binds the map too.
- REND-016: names the lanes of the tile reference as they are.
- `--rain-map on|off`, on by default. Routing rule 6 lands such a change switched off; the owner asked for it on (2026-12-31).
- `spikes/far-tile-rain/`: the comparison of averages, more points and the map.

## Keeping the map up to date
- The record's key holds the bake's stage key: a bake with other rain asks for another map.
- The frame plan names the map by the hash of its values, and the renderer writes the texture when the name changes.
- Every far tile holds 81 values that are nodes of the map; each plan compares them. A tile or a map that was not made again is found, reported, and that tile draws its own rain.

## Not covered
- The look and the frame time on Rasierklinge, and the removal of the switch and of the code it leaves behind: `docs/parking.md`.
- `MONSOON_LAND` stays off; its switch-on is a change of its own.
- Rain as an authored input: there is none yet.

## Impact
- Specs: GEN-243, STRM-091, REND-097 added; REND-016, REND-027, REND-074, REND-094 modified; ADR 0148 (proposed).
- Memory: 3.2 MB on the GPU, the same in the process and at most the same in a store.
- Tiles, their keys and packs: unchanged.
- Goldens: the lit views over a bake that show tiles of levels 3 to 5.
