# S-GroundTex-1: the material bench, the baseline and O2's causes
Status: closed (owner, 2026-12-08)
Opened: 2026-12-07   Closes by: 2026-12-13   Owner look: 2026-12-13   R&D lane: spikes
Objective: the ground work has a bench with oracles, a measured baseline, the bench's channels on the GPU, and O2's causes and options known, so the material system is built against numbers.
Out of scope:
- O2's fix (next sprint); O3 code and the ADR's acceptance; the O4 spike; the editor's look reload;
- the planet bake (landform-erosion O8, deferred); rocks and plants; painted layers.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O1] Material bench | X | PR 1 by 2026-12-09: `test-render --scene material-bench` on synthetic tiles (flat pad, cone, cube edge, `lod-step`), poses, compute-entry oracles (driver decode, material weights); PR 2: rough ramp, ground-detail oracle, views (dominant material, shading normal, footprint) | func: bench on WARP and the RTX; num: driver decode exact (GEN-074 codes), weights within the tolerance the spec delta sets before the test | lane-days 3 -> carried | explorer | done 2026-12-08 | PR 1906, 1912, 1915, 1921 |
| E2 | [ground-textures O1] Baseline and adapter facts | X | at 1440p on the bench's poses (water, shadow layer 1 on), one perf window, n >= 3: terrain pass, REND-044 (full minus `NoMaterial`), REND-052 layer 1, timestamps for raster, atmosphere, water; `TEXTURE_COMPRESSION_BC` printed per adapter | num: median and p95 per pose for every named time, spread under 10 % or 0.05 ms (layer 1, scene_copy tracked outside) | windows 1 -> carried | crusader after E5 | done 2026-12-08 | PR 1916, 1923; BC on all 3 |
| E3 | [ground-textures O2] The LOD seam's cause | R | shader side: the seam reproduced on `lod-step` (normal, footprint, edge texels) and attributed; a research package naming the fix's stage | func: delta over 2/255 outside the morph band; func: one cause confirmed on/off | lane-days 2 -> park, record | explorer after E1 PR 1 | done 2026-12-08 | SPIKE-157 (PR 1908): texel normals, morph |
| E4 | [ground-textures O2] Inputs at fixed scales | R | world-input side: each ground input's sampling scale (climate GEN-021, drivers GEN-074, slope, detail); a snowline and lapse edge's shift per level pair; after E5, kind 21's bleed (814 m area, moisture; 102 m deposit, fill) bilinear, B-spline, terrain-gated; the option per input | num: shift in m per level pair on `lod-step` and the bench; num: edge contrast per read form | lane-days 2 -> park, record | spikes | done 2026-12-08 | SPIKE-156 (PR 1907, 1920) |
| E5 | [ground-textures O2] The bench's channels reach the GPU | X | the kind 21 reader (STRM-075) fills the driver block; VIEW-066's refusal lifted for the new chain; plain read (E4 picks the filter) | num: tier-A round trip, decoded codes equal the stored ones; func: `--channels on` opens the bench | lane-days 2 -> carried | crusader | done 2026-12-08 | PR 1910, 1913 |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | The ground share of BUDG-002 | 1.5-2.0 ms after E2's numbers | keep today's 1.5 ms (REND-044) | 2026-12-10 | 2.0 ms (owner 12-08) |
| D2 | BC7 required or an RGBA8 fallback | from E2's adapter facts | keep today's: no BC requirement | 2026-12-10 | BC7 (owner 12-08) |
| D3 | Fixed-scale and read form of climate and channel inputs (owner: a format if the block grows) | from E4's package | pauses O3's spec delta | 2026-12-12 | atlas + T0 (owner 12-08) |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: none
Sprint views: none
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | the adapter gate asserts 5 fragment storage buffers, the number in use (`gate.rs` checks >= 4) | ground-textures review (Carbon F4) | no, because the gate table only; no shader or golden | done (PR 1923) |
| S2 | `/challenge-adr` (Opus) on the ground-class ADR draft, ready for O3 (lead) | Carbon F6 | no, because a review only | dropped (copied into S-GroundTex-2) |
| S3 | D1 into the contract: REND-044 and BUDG-002 at 2.0 ms of ground shading, `COST_BUDGET_MS` (crusader, PR 1928) | D1 (owner, 2026-12-08) | no, because no exit's measurement reads the budget constant; E2 is done | done (PR 1928) |
## Changes
- 2026-12-07 | Status | draft -> active | owner
- 2026-12-07 | E1 | reviews | lead
- 2026-12-07 | E2 | reviews | lead
- 2026-12-07 | E3 | reviews | lead
- 2026-12-07 | E4 | reviews | lead
- 2026-12-07 | E5 | added | lead
- 2026-12-08 | E1 Done when | oracles in PR 1, rough ramp in PR 2 | lead
- 2026-12-08 | E2 Gate | spread: or 0.05 ms; layer 1, scene_copy out | owner
- 2026-12-08 | E3 Done when | lod-step -> rough ramp (#1912) | lead
- 2026-12-08 | E4 Done when | terrain-gated bounded only; cells 659 / 82.4 m | lead
- 2026-12-08 | E2 Park | windows 1 -> 2 (re-time) | owner
## Close
- 2026-12-08: closed by the owner ("Please close the current sprint and draft and open the next"); look: "I think this is fine". Report: `S-GroundTex-1-report.md`.
