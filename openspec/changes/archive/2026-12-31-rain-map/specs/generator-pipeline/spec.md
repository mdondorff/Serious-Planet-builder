## ADDED Requirements
### Requirement: GEN-243 The planet's rain map
A global bake SHALL have one rain map: the precipitation at the nodes of its lattice on at most 512 cells a face edge (the lattice of GEN-117), each node the f16 code a tile stores at that point (GEN-021). The map SHALL be a pure function of the bake, the same bits for any thread count, and SHALL carry a key, the hash of its values. A tile up to level 5 whose 81 stored rain codes differ from the map's nodes at its points SHALL be reported as built from other rain.

Verify: A
Status: active
Source: owner 2026-12-31 (the planet-wide map of `spikes/far-tile-rain/results/results.md`), GEN-021, GEN-117, CON-07, CON-14
Detail:
- why: a tile's 9 x 9 points are 156, 78 and 39 km apart at levels 3, 4 and 5 on the Earth, the rain of a mountain range is 20 to 60 km wide; a far tile drew it as dots that changed with the level;
- cells a face edge: the bake's own when it has at most 512, else 512 where 512 divides the bake's; a bake of another size has no map (`map_cells`);
- the read between nodes is bilinear; the range over a tile is the least and the greatest node of the cells it touches;
- levels: 0 to 5 (`RAIN_MAP_MAX_LEVEL`); from level 6 on the points of a tile are as close as the map's nodes, and both reads agree at the border of levels 5 and 6;
- the check (`RainMap::agrees`): the hash of the tile's 81 codes against the hash of the map's 81 nodes; no answer for a finer tile or a map whose nodes miss the points;
- authored rain: whatever writes the rain writes it to the bake that the tiles and the map are both read from. The key changes with any node, and the check finds a tile or a map that was not made again; neither depends on a caller that remembers the map.

#### Scenario: The tiles' own values
- **WHEN** the map of a bake is made on 1, 3 and 8 threads and compared with the climate blocks of all its tiles of levels 0 to 3
- **THEN** codes and key are equal for any thread count, each of the 81 points of a tile is the tile's code, and every tile agrees with the map

#### Scenario: Rain that changes
- **WHEN** one node of the map changes
- **THEN** the key changes, and exactly the tiles that have a point on that node no longer agree

#### Scenario: Borders and ranges
- **WHEN** the map is read along borders of tiles of levels 4, 3 against 4, and 5 against 6, and densely over tiles of levels 0 to 5
- **THEN** both sides agree within 0.05 mm, and every read is inside the tile's range
