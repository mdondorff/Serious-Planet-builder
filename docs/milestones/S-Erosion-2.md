# S-Erosion-2: 814 m de-faceting, look-compare and the side-track route
Status: active (owner, 2026-11-29)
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
| E4 | [landform-erosion O2] De-faceting spike (SPIKE-145) | P | on `spike/k5-defacet`, each lever on its own switch, then combined: C2 upsampling in `RegionField`, K5 isotropic diffusion, K5 2-receiver D-infinity; M1, R1h, R3a, R3b, F1 and the bench; look-compare sheets per round | dom: X8 <= 0.10 on M1 and R1h (TEST-177, 2026-11-29); look: the 0/45/90-degree valley bias (no registrable metric, #1749); num: 10 km relief p50 and p95 within 10 % of main on all five (2026-11-29); look: sheets and flight, 2026-12-02 | rounds 2 -> park, keep today's | explorer | open | - |
| E5 | [landform-erosion O2] Promote E4's pick to main | X | an OpenSpec change lands the picked levers switched on (GEN-200..202, TEST-178), `EROSION_VERSION` bumped, pins updated; numerics-reviewer | func: spec-lint, determinism on Windows and Linux (2026-11-29) | lane-days 1 -> carry to the next sprint | explorer | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E4's bars (X8 0.10, angle band, relief 10 %, 2 rounds) | accept | pauses E4 | 2026-11-30 | decided 2026-11-29 (owner) |
| D2 | Promote E4's pick (E5) | the variant passing E4's gate and look | keep-off on main | 2026-12-04 | open |
## Changes
- 2026-11-29 | Status | draft -> active; D1 accepted | owner
- 2026-11-30 | E4 Gate | angle band -> look (E3's park default) | owner
## Side track
Stage versions: BAKE_KERNEL_VERSION, PASS2_KERNEL_VERSION, EROSION_VERSION, EROSION_C1_VERSION, READER_C1_VERSION, GLOBAL_VERSION, CLASS_SOURCE_VERSION, H1_HYDRO_VERSION, LAKES_VERSION
Sprint views: none

| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | the two region-bake tests into BUILD-070's limited-thread group (explorer, `change/nextest-region-bake-tests`) | status Tracked, the near-limit region-bake test (5 hits on 2026-11-29/30) | no, because it changes `.config/nextest.toml` only, no stage, golden or manifest | done 2026-11-30 (#1755) |
| S2 | `gpu_preflight` refuses a bad `--out` first (TEST-174, crusader, `change/preflight-out-first`) | status Tracked, the `gpu_preflight` smoke | no, because it touches the preflight path only | done 2026-11-30 (#1757) |
| S3 | F9's repro write off the frame thread (TEST-173, crusader, `change/f9-off-frame-thread`) | the E3 flight's 1 s F9 stall (owner, 2026-11-29) | no, because it touches the editor's capture path only | done 2026-11-30 (#1759) |
| S4 | the slow region-bake tests run alone (nextest `threads-required = "num-test-threads"`; explorer) | S1 did not cure the 180 s kill (#1755; 2 more hits, 2026-11-30) | no, because it changes `.config/nextest.toml` only | done 2026-11-30 (#1758) |
| S5 | `oracle_stream_smoke`'s precondition (TEST-172, spikes, `change/stream-smoke-precondition`) | status Tracked, the older flakes | no, because it tightens a test's precondition only | open |
| S6 | GEN-197 and GEN-198 state the code's `GLOBAL_VERSION` 9 (spikes) | spikes' spec read, 2026-11-29 | no, because it changes spec text only, no constant | open |
| S7 | `gpu_skeleton` upload-flag timeout into `xtask/known-tier-c.txt` (crusader) | 3 hits under load, 14 s alone (2026-11-30) | no, because it changes the known-class list only | open |
## Close
- report: docs/milestones/S-Erosion-2-report.md; signed off: -
