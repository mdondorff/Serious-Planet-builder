# S-Erosion-10: port the local relief (ADR 0144) and the alpine shader levers
Status: draft (lead, 2026-12-17)
Opened: 2026-12-18   Closes by: 2026-12-25   Owner look: 2026-12-23 (the ported relief: 4-region sheet and flight)   R&D lane: lead subagents
Objective: The local relief of ADR 0144 replaces the crease band on land in main within +25 % tile generation and no visible step at a level edge, water level or cube edge.
Out of scope:
- placement layer (outcrops, dunes with crests), heightmap stamp packs (seam only), editor hot reload of recipes.
- material-side fixes (N2 flecks, triangle-edged blends, frame 38416), the lake-gap bug (frame 91603): parking.
- O8's planet bake and lakes recomputed on the final surface.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O8] Local relief stage on the CPU (ADR 0144 points 1-7, 9) | X | spec deltas (GEN-109, GEN-187, GEN-203, GEN-205; driver interface, shore fade); recipes as world data in the field key; driver lattice with cube-edge cross-fade; noise and stamps, stamps for rock, noise for meadow; shore fade prototyped and measured first; relief 0 on river lines; WGSL twin as oracle with the plan as a buffer | func: twin <= 1 mm incl. cube edges and corners; func: bowl lift 0, water-level cut 0, net binds counted; func: cube-edge continuity and variance; func: GEN-203 cap bounds hold | PRs 3 -> park, record | lead (opus) | open | - |
| E2 | [landform-erosion O8] Band-limited tiles with the morph rule (ADR 0144 point 8) | X | octaves fade by vertex spacing; at full morph a tile draws its parent's surface; shared level-edge vertices equal; filtered-tile deviation bound in the spec; no CPU caller of tile vertices for the field | num: tile generation <= +25 % 1T and 20T, levels 14-17 reported apart (quiet window); num: frame time unchanged (REND-077); num: streaming lag no worse; func: L/L+1 continuity, 0 held-back regressions (LOD-012); func: 1.8 m precision far from the origin; look: owner sheet and flight of 4 regions | lane-days 2 -> park, record | lead (opus) | open | - |
| E3 | [ground-textures O5] Alpine `<= 2.5 ms` shader levers (`material_breakup` / M2 2nd set) | P | prototype first on `spike/*`: cheaper `material_breakup` (`-10,368 B`) and/or single-layer M2 2nd-set path (`-28,544 B`) on `alpine-30m-midday`; record with picture sheet and timing in a lead perf window | num: `alpine-30m <= 2.5 ms` (REND-077, 2026-12-15); num: BUILD-093 <= 168 regs, 0 B local; func: `look-viewer` diff | lane-days 2 -> park, record | lead (opus) | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Accept ADR 0144 (store and water contract, tile class) | accept as challenged | none: E1 and E2 wait | 2026-12-19 | open |
| D2 | Meadow method: noise (decided) or stamps (levels 14-17: +26 % against +12 %) | keep noise unless E2's quiet run misses +25 % at 14-17, then stamps | keep noise | 2026-12-22 | open |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: EROSION_VERSION, the field version of the relief term
Sprint views: lit goldens over the layer (declared change)
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
## Changes
## Close
