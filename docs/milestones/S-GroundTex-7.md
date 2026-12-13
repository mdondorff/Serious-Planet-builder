# S-GroundTex-7: S-GroundTex-6 port, shallow-water overlap, per-node material pruning
Status: draft (lead, 2026-12-13; rewritten by ag2-lead, awaiting owner `decision: open S-GroundTex-7`)
Opened: 2026-12-13   Closes by: 2026-12-20   Owner look: 2026-12-15 (TEST-235 /bless)   R&D lane: slot-rd
Objective: Land S-GroundTex-6's promoted E1-E3 work and the shallow-water overlap on main under one TEST-235 owner /bless inside REND-044's 2.5 ms limit (12 of 13 poses; alpine-30m at most 2.92 ms), and measure the exact per-node pruning ceiling toward alpine-30m at most 2.5 ms.
Out of scope:
- lighting, instancing, landform-erosion O8, displacement (parked in E5-record.md);
- resize freeze (`lanes/digest/sprints/S-GroundTex-6/resize-freeze-repro.md`: attach WinDbg `~*k` or `procdump -ma` on next recurrence);
- P1/P2 flight streaming (`e4-flight-replay-47911.md`) unless the owner adds it via D2.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O5] Port E1-E3 (`tag spike/sgt6-e12-look` `a1b0fa63d`, `origin/spike/e3-tone` `53a39535b`) | X | OpenSpec change in main: spill fix (`REND-091`), per-tile one-material flag + CPU interval bounds, height blend at S1's cut, pack manifest v2 (`BUILD-092`: mean height + `far_g`), and `far_g` normaliser in material uniform (no per-pixel fetch) | num: ground <= 2.5 ms at 12/13 poses and alpine-30m <= 2.92 ms (REND-077, 3 rounds, 2026-12-13); num: REND-083 (c) <= 1 m (2026-12-13); num: REND-087 rock-grass mix <= 2 % (2026-12-13); func: flag on vs off 0 px > 2/255 (13 poses), CPU fuzz 0 violations (>= 0.005), LOD 6.5-8 no-pop still pair, TEST-226, M2 oracles, BUILD-093 shader-stats, numerics-reviewer | lane-days 3 -> carried | slot-a | open | - |
| E2 | [ground-textures O5] Shallow-water overlap | X | shore and seabed overlap across 0.0-1.0 m liquid depth in the Earth preset; batched with E1 for one TEST-235 owner /bless | look: TEST-235 12 lit goldens incl. shore view (owner /bless); func: TEST-226 green | lane-days 1 -> carried | slot-b | open | - |
| E3 | [ground-textures O5] Material function per-node pruning | P | on `spike/*`: cheap ceiling variant first (3 dominant entries), then exact CPU interval pruning of dead entries, saturated responses, and unused channels (`lanes/digest/sprints/S-GroundTex-6/sm-mean-cpu-note.md`) | num: alpine-30m <= 2.5 ms (REND-077, 2026-12-13); num: BUILD-093 shader-stats <= 168 regs and 0 B local; func: pixel-identical (0 px > 2/255) at 13 poses + CPU fuzz | lane-days 2 -> park, record | slot-rd | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Fold WDEF-021 v4 parking fixes (sand break-up k=150; `forest` rule targeting id 10) into E2's single preset step? | yes if quick, so one TEST-235 /bless covers all preset tweaks | keep parked | 2026-12-14 | open |
| D2 | Add optional E4 (P1/P2 plan-worker stack sample for 25.2 s & 40-60 s gaps + `frame-65416` replay) to S-GroundTex-7? | keep out of scope; finish ground-textures O5 first | keep out of scope | 2026-12-14 | open |
| D3 | Promote E3 per-node pruning into main after its prototype record | decide after E3 ceiling + exact pruning results | keep-off | 2026-12-19 | open |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: the material function's version (E1, E3); the Earth preset's schema (E2); ground pack manifest version (E1)
Sprint views: TEST-235's lit views (E1, E2); E1's flag-on against flag-off view
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
## Changes
## Close
