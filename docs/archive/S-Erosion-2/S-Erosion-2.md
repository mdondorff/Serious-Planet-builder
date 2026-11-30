# S-Erosion-2: 814 m de-faceting, look-compare and the side-track route
Status: closed (owner, 2026-11-30)
Opened: 2026-11-29   Closes by: 2026-12-04   Owner look: 2026-12-02   R&D lane: explorer
Objective: the region bake's 814 m stage (K5 and its upsampling) shows no pyramids or 45-degree valleys on the 4-region bench and the measured windows, 10 km relief within 10 %, judged on look-compare sheets.
Out of scope:
- any K7 change (O3); the runtime B read and the renderer;
- belt variance (O4), lakes (O5, O6), LOD bounds (O7);
- deleting river code; the global store bake.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | look-compare tool (BUILD-085) | X | `cargo xtask look-compare` renders one pose set for N variants (binary, commit, switches) through `capture-stills`, writes a sheet per scene with a diff panel against the first variant and step sheets with peak, mid and low crops and a scale; a skill for poses, the index and the colour-block rule | func: TEST-175 (2026-11-29) | lane-days 1 -> ship the render and sheet, park the skill | crusader | done 2026-11-30 | #1751 |
| E2 | Side-track route (routing rules 17, 18; BUILD-086) | X | `plan --pr` admits a `change/*` PR naming a side-track item and refuses one that bumps an exit stage's version, changes the stage manifest or a sprint view's golden; spec-lint takes the side-track section; the process-ADR status sweep | func: TEST-176 (2026-11-29) | lane-days 1 -> ship the route, park the sweep | crusader | done 2026-11-30 | #1752, #1753 |
| E3 | [landform-erosion O2] Facet and angle metrics calibrated (TEST-155) | M | X8 (the second-derivative jump on 814 m lines) and a valley-angle bias metric pass TEST-155's cases and get bands, before any E4 row | func: TEST-177 (2026-11-29) | lane-days 1 -> E4 judged on look only | spikes | done 2026-11-30 | #1749 |
| E4 | [landform-erosion O2] De-faceting spike (SPIKE-145) | P | on `spike/k5-defacet`, each lever on its own switch, then combined: C2 upsampling in `RegionField`, K5 isotropic diffusion, K5 2-receiver D-infinity; M1, R1h, R3a, R3b, F1 and the bench; look-compare sheets per round | dom: X8 <= 0.10 on M1 and R1h (TEST-177, 2026-11-29); look: the 0/45/90-degree valley bias (no registrable metric, #1749); num: 10 km relief p50 and p95 within 10 % of main on all five (2026-11-29); num: M1 S0 basins <= 25.2 %, p95 <= 600 m (2026-11-30); look: sheets and flight, 2026-12-02 | rounds 3 (hard stop) -> park, keep today's | explorer | parked E4-record.md | #1771, `spike/k5-defacet` |
| E5 | [landform-erosion O2] Promote E4's pick to main | X | an OpenSpec change lands the picked levers switched on (GEN-200..202, TEST-178), `EROSION_VERSION` bumped, pins updated; numerics-reviewer | func: spec-lint, determinism on Windows and Linux (2026-11-29) | lane-days 1 -> carry to the next sprint | explorer | parked E4-record.md | not run (E4 parked) |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E4's bars (X8 0.10, angle band, relief 10 %, 2 rounds) | accept | pauses E4 | 2026-11-30 | decided 2026-11-29 (owner) |
| D2 | Promote E4's pick (E5) | the variant passing E4's gate and look | keep-off on main | 2026-12-04 | decided 2026-11-30: keep-off, E4 parked (owner) |
## Changes
- 2026-11-29 | Status | draft -> active; D1 accepted | owner
- 2026-11-30 | E4 Gate | angle band -> look (E3's park default) | owner
- 2026-11-30 | E4 Park, Gate | rounds 2 -> 3; + M1 basins | owner
## Side track
Stage versions: BAKE_KERNEL_VERSION, PASS2_KERNEL_VERSION, EROSION_VERSION, EROSION_C1_VERSION, READER_C1_VERSION, GLOBAL_VERSION, CLASS_SOURCE_VERSION, H1_HYDRO_VERSION, LAKES_VERSION
Sprint views: none

| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | region-bake tests grouped (explorer) | Tracked | no | done 2026-11-30 (#1755) |
| S2 | `gpu_preflight` early refusal (crusader) | Tracked | no | done 2026-11-30 (#1757) |
| S3 | F9 write off the frame thread (crusader) | E3 flight | no | done 2026-11-30 (#1759) |
| S4 | slow region-bake tests run alone (explorer) | S1 | no | done 2026-11-30 (#1758) |
| S5 | stream-smoke precondition (spikes) | Tracked | no | done 2026-11-30 (#1762) |
| S6 | GEN-064 states `GLOBAL_VERSION` 9 (spikes) | spec read | no | done 2026-11-30 (#1763) |
| S7 | `gpu_skeleton` known class (crusader) | Tracked | no | done 2026-11-30 (#1761) |
| S8 | BUILD-026 split (spikes) | BUILD-027 | no | done 2026-11-30 (#1765) |
| S9 | VIEW-053..056 split (spikes) | BUILD-027 | no | done 2026-11-30 (#1766) |
| S10 | GEN-043, 063..065 split (spikes) | BUILD-027 | no | done 2026-11-30 (#1767) |
| S11 | STRM-044 split (spikes) | BUILD-027 | no | done 2026-11-30 (#1769) |
## Close
- report: docs/milestones/S-Erosion-2-report.md; signed off: owner, 2026-11-30
