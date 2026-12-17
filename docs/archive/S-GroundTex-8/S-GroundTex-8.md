# S-GroundTex-8: O5 flight sign-off, alpine shader levers, and an O8 local-relief prototype
Status: closed (owner, 2026-12-17)
Opened: 2026-12-16   Closes by: 2026-12-22   Owner look: 2026-12-18 evening (E1 flight, E3 sheet)   R&D lane: lead subagents (E3, then E2)
Objective: Complete ground-textures O5 flight sign-off on the rebaked 4 regions (with optional grass look-config tune), attack alpine <= 2.5 ms via `material_breakup` / M2 2nd texture set, and start landform-erosion O8's local relief: attribute the wormy relief and prototype driver-chosen 12-200 m relief.
Out of scope:
- lighting, instancing, displacement (parked), full-planet O8 bake until pre-bake list clears.
- for E3: relief under 12 m as product geometry, boulders and overhangs (instancing, cliffs), lake extent and sill recomputed on the final surface (O8's target, owner 2026-12-16), a node-graph editor, the port of E3's pick (next sprint).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O5] 4-region flight sign-off & optional grass look-config tune | X | owner flies rebaked 4 regions on merged E1+E2+E4 with `ground-1024` v2, 300 km far-view poses included; a small grass saturation cut in `SurfaceMaterialLook` before the flight (one `/bless` if defaults move), plus a `.look.toml` with the `surface_material` entries for live tuning in the flight (owner: an artist's data decision later) | look: owner 4-region flight sign-off; func: TEST-235 + 16/16 CI | lane-days 1 -> carried | explorer | done 2026-12-17 | owner flight sign-off 2026-12-17 (#2057, #2060) |
| E2 | [ground-textures O5] Alpine `<= 2.5 ms` shader levers (`material_breakup` / M2 2nd set) | P | prototype first on `spike/*`: cheaper `material_breakup` (`-10,368 B`) and/or single-layer M2 2nd-set path (`-28,544 B`) on `alpine-30m-midday`; record with picture sheet and timing in a lead perf window | num: `alpine-30m <= 2.5 ms` (REND-077, 2026-12-15); num: BUILD-093 <= 168 regs, 0 B local; func: `look-viewer` diff | lane-days 2 -> park, record | lead (opus) | carried S-Erosion-10 | not started |
| E3 | [landform-erosion O8] Natural local relief: attribution and a driver-chosen relief prototype (SPIKE-166) | P | the wormy relief (frames 35510, 47911, 58210) traced to its stage (base, crease band GEN-109, detail octaves); on `spike/local-relief`: a text recipe per surface material (basis, octaves, amplitude, driver response) for 12-200 m relief added after the bake, CPU canonical with a GPU twin; rock and meadow (dunes if time), noise against height-patch stamps; no cut under a lake's level in rim and shore band; a reload regenerates tiles and prints a cost readout (button optional) | look: owner picks on a 1.8 m / 30 m / 300 m sheet of the 4 regions with a sub-12 m prototype column, no grid-aligned form; num: frame time unchanged, tile generation <= +25 %, flight streaming lag no worse; func: GPU twin within its bound | lane-days 3 -> park, record | explorer (attribution), lead (opus, variants) | parked `docs/milestones/S-GroundTex-8/E3-record.md` | port by ADR 0144 (proposed), owner D1-D8 2026-12-17 |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
## Side track (at most 3 open; outside the 4 KB)
Stage versions: MATERIAL_FUNCTION_VERSION, DRIVER_VECTOR_VERSION, SCHEMA_VERSION
Sprint views: lit_material_pad_eye1p8m, lit_material_flank_30m, lit_material_shore_60m, lit_material_site_3km
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
## Changes
- 2026-12-17 | E3 Done when | relief chosen by surface material -> round 2: chosen by the stage drivers (no material cycle), coarse-map reads with no grid form, coarse-tile band-limit tried; sheet by 2026-12-18 12:00 | owner
## Close
- 2026-12-17 (owner: decision: close): E1 done, E2 carried to S-Erosion-10 (draft), E3 parked; report `docs/milestones/S-GroundTex-8-report.md`.
