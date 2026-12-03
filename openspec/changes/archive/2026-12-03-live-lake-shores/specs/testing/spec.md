## ADDED Requirements

### Requirement: TEST-185 A dug bay floods inside the lake's bowl and a raised island dries
Tier-A tests SHALL cover the bowl from the bake to the plan (REND-065, GEN-163, GEN-167), and a tier-C test (`gpu_water`) SHALL render an edit: a bay dug into the hillside inside the lake's bowl floods, one dug outside the bowl does not, and an island raised in the water dries what it covers.

Verify: A, C
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E5), REND-065, GEN-163, GEN-167, STRM-081, TEST-183
Detail:
- tier A: the CPU water field answers the bowl under the live surface: a dug bay is wet, a raised island dry, ground under the level outside the bowl is not the lake's, and with no surface the baked water; the bowl of a tile is the footprint of the lake's water, ring and basin H1 cells, the tiles of a partition agree, the wet cells lie in it; the section with a bowl round-trips and is refused when a wet cell is outside it or it is not canonical; the producer lists the basin cells that are not water with the lake's index; a commit answers `bowl_at` with the water and the dry basin cells and `lake_at` as before, and a commit without a bowl answers the water for the bowl; a lake node over a bowl is planned where no sample is wet, in the source's liquid (a table with no id 0 plans); a node's mask reads the bowl; an edit makes the water plan forget the named tiles only, so a dug bay's tiles are planned and a raised island's cut
- tier C: the unedited scene's water, then the scene with a bay of 1.5 km radius and 1,500 m depth dug 2 km inland: under the wet mask alone the water is unchanged, under a bowl that covers the bay it grows by at least 40 px and keeps every pixel it had; a bay dug 9 km inland, outside the bowl, shows what the unedited terrain shows under the same mask; an island of 900 m radius raised 4,000 m in the water removes at least 40 px and adds none
- the shore margin (owner, 2026-12-02): the bowl reaches 8 cells (one H1 cell) past the label over dry cells at or above the level, so a bay dug across the label edge floods; a rim notch under the level beyond the label stays out of the bowl and dry; the margin is the same in every tile of a partition
- rivers off only (the raster burn is deprecated, owner 2026-12-02): the bench and the tests of this change bake and read without rivers; the existing rivers-on tests stay green, none is added
- the L codec is 4 and the reader also reads codec 3 (a commit baked before the bowl opens and reads its bowl as its water: a record of codec 3 under the same key is read as stored; main's rivers-off bench of 2026-12-02 opens and gives the TEST-183 numbers below); the lakes' version stays 1 (the basin table is unchanged); `PINNED_VERSIONS` of the region-bake fixture and its two hashes are measured again with the codec
- the rim read (TEST-183) reads the wet mask and the basin tables only: on the 4-region bench baked rivers off with the bowl its numbers equal the baseline: alpine 3 of 4 lakes, 117 cells, 14.54 m; hills 1 of 1, 168, 46.74 m; piedmont 2 of 2, 90, 18.93 m; coast 25 of 28, 602, 3.53 m. The bowl adds 2.4 KB (alpine) to 7.9 KB (hills) to a lake tile's water section (2 % of a hills tile record), nothing to a tile with no lake

#### Scenario: The bowl bake
- **WHEN** a region is baked with the bowl
- **THEN** every wet cell lies in its lake's bowl with its label, `lake_at` answers what it answered before, and `bowl_at` answers the lake over the dry cells of its basin

#### Scenario: A dug bay and a raised island
- **WHEN** a bay is dug into the hillside inside the bowl and an island is raised in the water
- **THEN** the bay floods, a bay outside the bowl does not, and the island dries
