# S-GroundTex-1: the material bench, the baseline and LOD-stable inputs
Status: draft (lead, 2026-12-07)
Opened: 2026-12-08   Closes by: 2026-12-13   Owner look: 2026-12-13   R&D lane: spikes
Objective: the ground material work has a bench with oracles, measured costs and LOD-stable inputs with their causes known, so the new material system is built against numbers, not by eye.
Out of scope:
- the surface material code and the ADR's acceptance (O3); the rock + grass spike (O4);
- the planet bake (landform-erosion O8, deferred); rocks and plants; painted layers.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O1] Material bench | X | `test-render --scene material-bench` over synthetic tiles (flat pad, cone, cube edge, `lod-step`), a poses file, look-file reload in the editor; compute-entry oracles for driver decode and material weights (the REND-025 pattern) | func: bench on WARP and the RTX; num: oracles within their declared bounds | lane-days 3 -> carried | explorer | open | - |
| E2 | [ground-textures O1] Baseline and adapter facts | M | BUDG-002's 5.0 ms split measured at 1440p (raster, atmosphere, water, shadows, material map, detail) in a perf window, n >= 3; `TEXTURE_COMPRESSION_BC` on WARP, lavapipe and the RTX | num: numbers recorded | windows 1 -> carried | crusader | open | - |
| E3 | [ground-textures O2] The LOD seam's cause | R | the tracked seam reproduced on `lod-step` and attributed (normal, footprint, edge texels); a research package naming the fix's stage | func: reproduced and attributed, or park | lane-days 2 -> park, record | crusader after E2 | open | - |
| E4 | [ground-textures O2] Inputs at fixed scales | R | an inventory of every ground input whose sampling follows the tile, not the world (the 9 x 9 climate block, GEN-021, texel = tile edge / 8; the driver block, GEN-074; slope): the shift of a snowline and a lapse edge between LOD levels on `lod-step` and on `s9-bench-c1`; a research package with the fixed-scale option per input | func: inventory and shift measured, or park | lane-days 2 -> park, record | spikes | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | The ground share of BUDG-002 | 1.5-2.0 ms after E2's numbers | REND-044 stays 1.5 ms | 2026-12-10 | open |
| D2 | BC7 required or an RGBA8 fallback | from E2's adapter facts | fallback path | 2026-12-10 | open |
| D3 | The fixed-scale form for the climate inputs (E4) | from E4's package: a world-scale texture or a denser block | pauses O3's spec delta | 2026-12-12 | open |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: none
Sprint views: none
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | the adapter gate asserts 5 fragment storage buffers, the number in use (`gate.rs` checks >= 4) | ground-textures review (Carbon F4) | no, because the gate table only; no shader or golden | open |
## Changes
## Close
