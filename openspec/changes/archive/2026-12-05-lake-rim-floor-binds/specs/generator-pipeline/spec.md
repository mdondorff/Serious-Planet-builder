## MODIFIED Requirements

### Requirement: GEN-206 K7 keeps the rim of a lake above its level
K7 SHALL keep the rim of each lake above its level: a cell in no lake's zone (an H1 cell that is a lake's water, ring or bowl) with a cell of lake l's zone among its 8 neighbours has the floor l's level plus 0.376 m, except in the H1 cell of the spill of an overflowing l. At the end of the pass a rim cell under its floor is raised to it; every other cell is K7's result bit for bit. The floor is a function of the cell and the lakes alone, so tiles agree (CON-30). After the 0.25 m rounding of the stored change no rim cell stands under its lake's level.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E4: bowls and rims; the day-1 attribution put 66 % of the rim cells under their level in K7's carve), owner 2026-12-02 (deep cuts are a fault), GEN-167, GEN-176, TEST-183, TEST-190; lead 2026-12-04 22:55 (the freeze of version 1 left ledges up to 53 m high, the owner's flight, frame-1675: the floor binds after the pass)
Detail:
- the floor is the level + 0.25 m (the epsilon of TEST-183) + 0.125 m (half the 0.25 m rounding of the stored change) + 1 mm (the f32 error and the tie of the rounding), so the stored surface is more than 0.25 m above the level; a cell beside two lakes takes the greater floor
- no floor on a cell of a zone: water, ring and bowl cells keep their surface, so a bowl is not lifted to its level (the flat-dry guard of TEST-190)
- K7 carves the rim as it carves any cell; the floor binds after the pass (`max(K7's result, floor)` on a floored cell) and no stage reads it: a floor changes no cell but the cells it raises, and fixes none; the lift of a cell is the depth of K7's result under its floor and no more (version 1 of these rules froze a floored cell at its start surface and left a band of cells standing up to 53 m above their carved neighbours, frame-1675); `k7_tile_floored` takes the floor as a function of the face's local cell, `k7_tile` has none and gives the bits of before; a dry gully K7 carved through the rim under the floor becomes a closed pit just outside it (the stage's pit count reads the raised surface) and the lift is not booked in the sediment ledger
- the zones and levels are the producer's (`lakes_from_hydro`); a tile whose window and the cells round it touch no zone has no floor; the L tile's key carries the version of these rules (`RIM_FLOORS_VERSION`, 2), so a store made before them is refused
- rivers off; with rivers on a channel cell (a cell the burn lowered or a cell of a line) is not raised: it keeps the burn's cut (the river mouth of TEST-183's split)

#### Scenario: A rim cut by the carve
- **WHEN** a tile is baked whose surface has a valley cut past a lake's rim
- **THEN** the cells round the lake's zone stand at or above the level plus 0.25 m, and no cell of the zone is raised

#### Scenario: K7 with floors
- **WHEN** K7 runs on a tile with floors, with none, and in two tilings
- **THEN** a floored cell is its floor where K7's result is under it and K7's result otherwise, bit for bit; no floor, and a floor under K7's result everywhere, give `k7_tile`'s bits; and a smaller tile whose window holds the rim reads the same rule
