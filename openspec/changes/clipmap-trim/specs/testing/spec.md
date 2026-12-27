## ADDED Requirements

### Requirement: TEST-259 A full rebuild of the clipmap does the work of the ground it writes
A tier-A test SHALL count the workgroups (8 x 8 texels) one pass of the gather runs for the first plan of the viewer's clipmap over the viewer's tiles (`cells` 32, viewport / tau 240, 100 m above the ground), and SHALL gate counts only (CON-20); a tier-C test SHALL hold the gather's own count of its workgroups equal to the plan's (Detail).

| Count | Limit |
|---|---|
| workgroups a pass | 4 times the workgroups of the windows (720,896 of 180,224) |

Verify: A, C
Status: active
Source: owner 2026-12-27 (stalls when the shadow map updates), CON-20, REND-046, REND-047
Detail:
- the plan's count and the gather share the rectangle of a block and a dirty rectangle (`BlockMap::work_in`); the gather reports what it dispatched (`ClipmapGpu::gathered_workgroups`), less than half of the count over whole blocks;
- guard: over the blocks' whole rectangles the count is over 10 times the windows' (4,074,624 measured);
- measured 628,289 at this place, where the tiles lie askew in the clipmap's grid; a tile along the grid fills its box.

#### Scenario: Rebuild
- **WHEN** the plan of a new anchor is made
- **THEN** the count is within its limit, and a failure prints the blocks and both counts
