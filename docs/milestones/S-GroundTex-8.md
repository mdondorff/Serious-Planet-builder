# S-GroundTex-8: O5 flight sign-off, alpine shader levers, and O8 pre-bake prep
Status: draft (lead, 2026-12-16; opus-architect after the reverse handover, rewritten from ag2-lead's 2026-12-15 draft)
Opened: 2026-12-16   Closes by: 2026-12-22   Owner look: none   R&D lane: lead subagents
Objective: Complete ground-textures O5 flight sign-off on the rebaked 4 regions (with optional grass look-config tune), attack alpine <= 2.5 ms via `material_breakup` / M2 2nd texture set, and prepare landform-erosion O8 pre-bake items.
Out of scope:
- lighting, instancing, displacement (parked), full-planet O8 bake until pre-bake list clears.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O5] 4-region flight sign-off & optional grass look-config tune | X | owner flies rebaked 4 regions on merged E1+E2+E4 with `ground-1024` v2; tune `SurfaceMaterialLook` grass albedo config if requested (one `/bless` if defaults move) | look: owner 4-region flight sign-off; func: TEST-235 + 16/16 CI | lane-days 1 -> carried | explorer | open | - |
| E2 | [ground-textures O5] Alpine `<= 2.5 ms` shader levers (`material_breakup` / M2 2nd set) | P | prototype first on `spike/*`: cheaper `material_breakup` (`-10,368 B`) and/or single-layer M2 2nd-set path (`-28,544 B`) on `alpine-30m-midday`; record with picture sheet and timing in a lead perf window | num: `alpine-30m <= 2.5 ms` (REND-077, 2026-12-15); num: BUILD-093 <= 168 regs, 0 B local; func: `look-viewer` diff | lane-days 2 -> park, record | lead (opus) | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
## Side track (at most 3 open; outside the 4 KB)
Stage versions: MATERIAL_FUNCTION_VERSION, DRIVER_VECTOR_VERSION, SCHEMA_VERSION
Sprint views: lit_material_pad_eye1p8m, lit_material_flank_30m, lit_material_shore_60m, lit_material_site_3km
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
## Changes
## Close
