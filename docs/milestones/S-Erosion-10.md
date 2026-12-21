# S-Erosion-10: port the local relief (ADR 0144), then the alpine shader levers
Status: closed (owner, 2026-12-21)
Opened: 2026-12-17   Closes by: 2026-12-24   Owner look: 2026-12-23 (the ported relief: 4-region sheet and flight)   R&D lane: lead subagents
Objective: The local relief of ADR 0144 replaces the crease band on land in main within +25 % tile generation and no visible step at a level edge, water level or cube edge.
Out of scope:
- placement layer, heightmap stamp packs (the seam only), editor hot reload of recipes, bodies without a sea level.
- material-side fixes (N2 flecks, frame 38416 blends), the frame 91603 lake gaps: parking.
- O8's planet bake and lakes recomputed on the final surface.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O8] Local relief stage on the CPU (ADR 0144 points 1-7, 9) | X | spec deltas (GEN-109, 187, 203, 205; driver interface, shore fade); recipes as world data in the field key, a stamp-source seam with a pack-hash slot; node reach declared, edit footprint widened by it; noise and stamps per recipe, a slope limit per recipe; shore fade prototyped first on steep rims and flat coasts; relief 0 on river lines; WGSL oracle twin reading the compiled plan from a buffer; spike code checked for borrowed source before PR 1 (CON-27); default world keeps the crease band until E2 | func: twin <= 1 mm incl. cube edges and corners; func: bowl lift 0, water-level cut 0, net binds counted; func: cube-edge continuity and variance; func: GEN-203 bounds; func: edit next to a tile within node reach = fresh build (CON-29, tier B); func: slope-driver alignment <= the stored change's own + 0.05 per region; func: rock-weight modulation <= 2.6 at 0.5 m | PRs 3 -> carried | carbon | done 2026-12-19 | 7 PRs (report); gates met |
| E2 | [landform-erosion O8] Band-limited tiles, morph rule, cutover (ADR 0144 point 8) | X | octaves fade by vertex spacing; the parent band as a partial sum of the same evaluation (no second pass); at full morph a tile draws its parent's surface, shared level-edge vertices equal; filtered-tile deviation bound; picking, camera clearance, collision and anchors read `height(dir)`; the default world's recipes switched on in E2's last PR; recipe-weight break-up (GEN-239) | num: tile generation <= +25 % over 12-17 and over 14-17, 1T and 20T (quiet window, priority over E3); num: frame time (REND-077); num: streaming lag no worse; func: L/L+1 continuity, 0 held-back regressions (LOD-012); func: 1.8 m precision far out; look: owner sheet and flight | lane-days 2 -> carried | carbon | done 2026-12-21 | report; LOD-012 exception |
| E3 | [ground-textures O5] Alpine `<= 2.5 ms` shader levers (`material_breakup` / M2 2nd set) | P | levers per parking | num: `alpine-30m <= 2.5 ms` (REND-077, 2026-12-15); num: BUILD-093 <= 168 regs, 0 B local; func: `look-viewer` diff | lane-days 2 -> park, record; stretch: starts after E1 and E2 are look-pending | lead (opus) | parked docs/milestones/S-Erosion-10/E3-record.md | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Accept ADR 0144 | accept at open | none: E1, E2 wait | 2026-12-18 | answered: accepted (owner, 2026-12-17) |
| D2 | Method per recipe (data): noise or stamps for rock and meadow | E2's 14-17 timing settles it (owner, 2026-12-17); meadow sets the cost (noise +26 %, stamps +12 % at 14-17) | keep D3 (stamps rock, noise meadow) | 2026-12-22 | answered: stamps rock, noise meadow (owner, 2026-12-20) |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: EROSION_VERSION, the field version of the relief term
Sprint views: lit goldens over the layer (declared change)
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | prepush speed-up: measure, affected-binary tier C, heavy-lock queue (BUILD-095/096) | status Tracked `test fast` (#2088); owner 2026-12-19 | no, because it changes build tooling only, no stage or golden | done (PR 2093) |
## Changes
- 2026-12-17 | E1 Done when, Gate | twin "reading the compiled plan from a buffer"; cube edges "and corners" (ADR 0144 point 9) | owner (at open)
- 2026-12-18 | E1 Gate | + relative alignment (stored change's own + 0.05 per region) and modulation <= 2.6 at 0.5 m (E1 step 0, 0b) | owner
- 2026-12-19 | E1 Done when | river lines -> deferred (parking) | owner
- 2026-12-20 | E2 Done when | + recipe-weight break-up | owner
- 2026-12-20 | E3 | parked | owner
- 2026-12-21 | E2 Gate | streaming lag -> TEST-252 (requests +0.5 %, completed +2 %); LOD-012 -> dated exception (report) | owner
## Close
- 2026-12-21 | closed (owner); `S-Erosion-10-report.md`
