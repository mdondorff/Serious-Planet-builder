## MODIFIED Requirements

### Requirement: STRM-034 The plan cache keeps what an edit cannot reach
`SelectionCache::note_item_change(from, to, changes)` SHALL announce that the field's item revision went from `from` to `to` and where the items that differ were and are (`ItemChange`). The next plan SHALL keep, as checked at the new revision, the footprint hashes of tiles whose reads the changes cannot reach (the tile's cap with its halo, or the cover of a coarse tile, widened by the change's reach; never a tile that reads the whole body) and the certificates and cap bounds beyond eight radii of a change; the others SHALL be checked again. A revision that is not announced, or whose chain of announcements is broken, SHALL start the checks from all tiles. Plans SHALL equal a fresh cache's, node for node. Where an eroded field draws the local relief (GEN-230), a change of the stored layer or of a node input SHALL reach every tile within the field's read reach of the change (GEN-231), and the tile's halo and a commit's invalidation footprint SHALL be widened by it.

Verify: A, B
Status: active
Source: opus-planner (2026-10-22, SPIKE-29: the plan after an edit took 70 to 75 % of a cold plan), STRM-027, STRM-026, ADR 0074; ADR 0144 point 3 (accepted, owner 2026-12-17), GEN-231 (the read reach), TEST-243, S-Erosion-10 E1
Detail:
- the read reach: `ErosionField::relief_read_reach_cells`, in layer cells: the larger of the field's reach without recipes (GEN-205's halo, 8 cells: the 6 centre distances of the weight's smoothstep, the rim ring of a bowl and the bilinear read's cell; the pin's 4 cells) and `NODE_REACH_CELLS` (7), and for stamp recipes the largest tiling cell in layer cells plus 3 (the fall line is read at hex vertices up to a cell away, with the drivers' 2-cell stencils); a field without a recipe table keeps its reach;
- the widening in `SelectionCache::keep_across` (`HeightField::read_reach_rad`, scaled by `1.65 > sqrt(8/3)` for cube-corner diagonals) and `ErosionField::layer_edit_reaches_tile` is active;
- TEST-243 asserts it: a tile within the reach is invalidated and rebuilt, one beyond it keeps its key, both equal a fresh build (CON-29).

#### Scenario: The oracle
- **WHEN** ten random edits (put, change of place and size, removal; at the view, at a cube corner and a face edge, elsewhere) are announced one by one to two caches, each planned after the edit and compared with a fresh cache's plan
- **THEN** every plan equals the fresh one, and the persistent cache computes fewer footprint hashes than the fresh one in every plan

#### Scenario: Chains and gaps
- **WHEN** two edits are announced one after the other and planned once, then an edit nobody announced, then an announcement to a revision the field does not have
- **THEN** each plan equals the fresh one, and after the unannounced edit the tiles are checked again from all (at least half of a fresh cache's checks)

#### Scenario: The reach test
- **WHEN** tiles of levels 0 to 17 round random edits (including the largest reach, cube corners and face edges) and elsewhere have their reads hashed before and after the edit
- **THEN** every tile the test spares has the same hash before and after, and it spares at least a third of the tiles
