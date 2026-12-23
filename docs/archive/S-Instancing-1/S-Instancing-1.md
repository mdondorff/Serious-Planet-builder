# S-Instancing-1: rocks and grass on one terrain patch, where their boundaries meet
Status: closed (owner, 2026-12-22)
Opened: 2026-12-21   Closes by: 2026-12-23   Owner look: 2026-12-23 (boundary sheet)   R&D lane: lead subagents
Objective: Rocks and grass placed by one CPU field (bit-exact on 1 and N threads) and drawn over one real terrain patch with a rock/meadow boundary, so that their overlaps and the ground seam are counted and shown, with a measured draw cost.
Out of scope:
- shrubs; cover beyond one patch (O3); LOD ladders and handover (O4); shadows (O5); trees. Draws off by default, no golden moves.
- ADR 0145 acceptance before X2's record; a WorldDefinition schema step.
- landform-erosion O8 (store schema, bake); ground-textures O5 alpine levers; an additive detail layer on every recipe.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| R1 | Material-choice surface scale: the surface the drawn material and cover suitability read slope from (ADR 0145 point 5) | R | package with options, GPU and CPU cost, golden impact, a prototype render of the pick; ADR draft if ADR 0138 or 0145 changes | look: speckle gone at the alpine golden pose and piedmont crop-3, no new grid form; num: fragment cost <= +0.1 ms at alpine-30m; num: BUILD-093 regs and spills recorded | days 1 -> park, keep mesh normal | lead (opus) | carried S-Instancing-2 | (e) rejected: neither, main kept (owner flight, 2026-12-22) |
| X0 | Lit-plan assembly in the shared frame step; cold field build timed from it | X | one lit-plan assembly for the window and `litperf`; cold field build ms per revision recorded from `framestep` | func: TEST-252 caller table one entry; func: 0 golden candidates | days 0.5 -> carried | explorer (sonnet) | done 2026-12-21 | #2115; cold field ms: Changes |
| X1 | [instancing O2] Bench and draw path, synthetic density, rocks and grass | X | `instancing-bench`: 2 rock and 2 grass-clump kinds, grass as geometry plus one alpha-card pass; GPU cull; indirect equals per-draw; IC8 backlit grass and layer-1 upsample; instance debug view; ms per M triangles and fragments, overdraw with and without a prepass; base gap (IC5) on ADR 0144 tiles | func: IC3, IC4, IC8; num: cost table recorded (feeds the lighting budget ADR) | days 1.5 -> carried | carbon | carried S-Instancing-2 | #2113 func done; cost table in S-Instancing-2 P1 |
| X2 | [instancing O1] Rocks and grass on a shared boundary, against proposed ADR 0145 | P | on `spike/instancing-patch` (#2100 folded in): two classes on piedmont crop-3 and the alpine golden pose, slope baseline from R1, drawn through X1's path; tier-A overlap census (grass in rock footprints, grass on scree or rock material, density steps across class, cell and face edges, base gap per class); D2 options measured; record names each ADR 0145 point confirmed or contradicted | func: IC2, IC9, in-memory kind table, barren preset places nothing; func: census per mechanism; num: build ms per cell; look: boundary sheet at 1.8, 30, 300 m, low sun | days 2 -> park, record | lead (opus) | parked X2-record | look: too uniform (owner, 2026-12-22) |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Accept ADR 0145 | at X2's record, after code confirms or amends it (owner, 2026-12-21) | keep-off: stays proposed | 2026-12-23 | default taken at close (2026-12-22): stays proposed; r3 in S-Instancing-2 D1 |
| D2 | Cross-class overlap rule (rock and grass in one place) | X2 measures footprint suppression, a shared candidate stream and contact blending; the pick becomes an ADR 0145 amendment | keep-off: measure only, no rule | 2026-12-23 | answered (owner, 2026-12-22): B, class rank rock > shrub > ground cover, point-evaluated footprint suppression |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: none
Sprint views: none
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | agent-guard: a stale `heavy.holder*` note blocks every agent; check the OS lock or the PID first | S-Erosion-10 overnight 2026-12-20 | no, because it changes build tooling only | done (PR 2108) |
| S2 | Shared compile cache (sccache): a 15-min Windows MSVC probe first, park on PDB friction; hashes, goldens and results identical with and without | lead, 2026-12-21 (three executors on one heavy lock) | no, because it changes build tooling only | dropped (85 % hits, -24 % wall: proc-macro rebuilds cascade; parking) |
| S3 | CI phase 2: per-OS build jobs, post-archive checks off the critical path, balanced A+B and C shards; identical test set proved (BUILD-098); no sccache | status Tracked `CI over BUILD-014's 16 min` (A+B 3/3 18.2 min) | no, because it changes CI and xtask only, no stage or golden | done (PR 2117) |
| S4 | look-compare `--ground-pack DIR`: every variant's stills bind one ground pack (`test-render --ground-pack`); `index.md` names it | SPIKE-167 (spike-only option, 2026-12-22) | no, because it changes xtask only, no stage or golden | done (PR 2126) |
| S5 | Material drags without hitch: a material-only swap keeps the field, floods and tile caches; panel sweeps and swatches cached, one texture draw; TEST-252 counts unchanged | world-authoring O1 draft (owner, 2026-12-21) | no, because it changes crates/app only, no stage or golden | done (PR 2127) |
## Changes
- 2026-12-21 | X0 Lane | carbon -> explorer (sonnet); carbon starts X1 | owner
- 2026-12-21, 12-22 | Side track | + S3 (explorer, after X0), + S4, + S5 | owner
- 2026-12-22 | R1 | -> carried: (e) ignores relief; then neither | owner
- 2026-12-22 | X0, X1 Done when | cold field ms, cost table -> S-Instancing-2 P1 (perf window cancelled) | owner's close
## Close
Closed 2026-12-22 (owner: `decision: close S-Instancing-1; open S-Instancing-2`); report `S-Instancing-1-report.md`.
