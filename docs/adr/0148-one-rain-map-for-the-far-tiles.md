# 0148 One rain map for the far tiles
Status: proposed (the owner chose the form and asked for the build, on by default, 2026-12-31; the acceptance of this text is open)
Date: 2026-12-31
Source: SPIKE-171 (`spikes/far-tile-rain/results/results.md`), ADR 0039 point 2, GEN-021, GEN-117, CON-03, CON-07

## Context
- A tile stores its rain at 9 x 9 points; at levels 3 to 5 they are wider apart than the rain of a mountain range, so far ground shows dots that change at every level switch.
- Averages soften the dots and stay as inaccurate; 17 x 17 points cut the error by a third to 43 % and change the slot, the pack and the shader.
- The climate's own lattice has 512 cells a face edge; the points of far tiles are nodes of it.

## Decision
1. Tiles of levels 0 to 5 read the precipitation from one map of the planet; finer tiles read their climate block. The temperature stays in the block.
2. The map holds the bake's values at the climate's lattice, as the codes the tiles store. It is derived from the bake and no second source of rain.
3. The map is a record of the bake under the bake's stage key, added to an older store without baking again. A store without it opens and draws as before.
4. Tiles keep their 81 rain points. They are the check: a far tile whose points differ from the map draws its own rain and is reported.
5. The plan names the map by the hash of its values; the renderer uploads by that name.
6. Rain that becomes authored is written to the bake, or to the lattice a region reads. Points 3 to 5 then find every map and tile that was not made again.
7. The switch `--rain-map` is on by default and goes after the check on Rasierklinge.

## Consequences
- 3.2 MB of GPU memory, one more texture in the terrain group, four texture loads a fragment of a far tile. The frame time is not measured yet.
- No tile, key or pack changes; no far tile is built again.
- A bake whose size 512 does not divide has no map.
- An edit of the rain in a part of the planet makes the whole map again (1.6 million nodes); a partial update is left until rain is authored.

## Licences of adopted code or techniques
None adopted.
