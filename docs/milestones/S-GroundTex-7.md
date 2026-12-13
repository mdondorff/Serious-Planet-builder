# S-GroundTex-7: S-GroundTex-6 port, v5 preset, per-node pruning, flight P2
Status: active (owner, 2026-12-13)
Opened: 2026-12-13   Closes by: 2026-12-16   Owner look: 2026-12-15 (TEST-235 /bless)   R&D lane: slot-rd
Objective: Land E1-E3's port and Earth preset v5 on main under one TEST-235 /bless (12/13 <= 2.5 ms; alpine-30m <= 2.92 ms), measure exact per-node pruning toward <= 2.5 ms, and attribute/fix flight P2's 25.2 s stall and 40-60 s gap.
Out of scope:
- lighting, instancing, erosion O8, displacement (E5 parked), resize freeze (WinDbg `~*k`), `sccache` (deferred: MSVC PDB / `CARGO_INCREMENTAL=0` risk in 3-day pilot).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O5] Port E1-E3 (`tag spike/sgt6-e12-look` `a1b0fa63d`, `origin/spike/e3-tone` `53a39535b`) | X | OpenSpec in main: spill fix (`REND-091`), per-tile flag + CPU bounds, height blend (S1 cut), pack manifest v2 (`BUILD-092`: mean height + `far_g`), `far_g` in uniform | num: <= 2.5 ms at 12/13, alpine-30m <= 2.92 ms (REND-077 3 rounds, 2026-12-13); num: BUILD-093 <= 168 regs, 0 B local (2026-12-13); num: REND-083 (c) <= 1 m (2026-12-13); num: REND-087 mix <= 2 % (2026-12-13); func: flag on/off 0 px > 2/255 (13 poses), CPU fuzz 0 violations (>= 0.005), LOD 6.5-8 no-pop, TEST-226, M2 oracles, numerics-reviewer | lane-days 2 -> carried | slot-a | open | - |
| E2 | [ground-textures O5] Earth preset v5 & shallow-water overlap | X | `SCHEMA_VERSION` 4->5 (`CON-10` migration preserving v4 table-less worlds): shore/seabed 0.0-1.0 m overlap, sand k=150, `forest` id 10; batched with E1 on `slot-a` for one `TEST-235` /bless | look: TEST-235 12 lit goldens incl. shore view (single owner /bless); func: CON-10 v4->v5 migration + TEST-226 | lane-days 1 -> carried | slot-a (with E1) | open | - |
| E3 | [ground-textures O5] Material per-node pruning | P | on `spike/*`: ceiling (3 dominant entries), then exact CPU interval pruning (dead entries, saturated responses, unused channels; `sm-mean-cpu-note.md`) + `look-viewer` HTML diff | num: alpine-30m <= 2.5 ms (REND-077, 2026-12-13); num: BUILD-093 <= 168 regs, 0 B local (2026-12-13); func: 0 px > 2/255 (13 poses) + CPU fuzz + look-viewer HTML diff | lane-days 2 -> park, record | slot-rd | parked E3-record.md | ceil3 -0.079 ms (2.999 ms); parked |
| E4 | [flight] P2 cold first-plan stall, 40-60 s gap & `frame-65416` | X | replay `frame-65416`; attribute & fix P2's 25.2 s cold first-plan stall and 40-60 s plan gap (`e4-flight-replay-47911.md`), zero overlap with `slot-a` | func: `frame-65416` replayed + stall & gap attributed/fixed with Tier A/B test; num: first-plan stall & gap improved on RTX replay (2026-12-13) | lane-days 2 -> carried | slot-b | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | WDEF-021 v4 fixes (sand k=150, `forest` id 10) into E2 with `SCHEMA_VERSION` 4->5? | increment to v5 (`CON-10`) | keep parked | 2026-12-13 | answered: increment to v5 + fold into E2 (owner, 2026-12-13) |
| D2 | Add E4 (`[flight]` P2 stall/gap + `frame-65416`) on `slot-b`? | yes, decouples `slot-a`/`slot-b` | keep out of scope | 2026-12-13 | answered: yes, E4 on slot-b (owner, 2026-12-13) |
| D3 | Promote E3 per-node pruning after prototype record | decide after E3 record + `look-viewer` diff | keep-off | 2026-12-15 | open |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: MATERIAL_FUNCTION_VERSION, DRIVER_VECTOR_VERSION, SCHEMA_VERSION
Sprint views: lit_material_pad_eye1p8m, lit_material_flank_30m, lit_material_shore_60m, lit_material_site_3km
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
## Changes
- 2026-12-13 | Status | draft -> active (Closes by 2026-12-16; F1-F4) | owner
- 2026-12-13 | E1 Gate, Park | pinned BUILD-093 <= 168 regs, 0 B local; park 2 d | owner
- 2026-12-13 | E2 Item, Done when, Gate, Lane | v5 (SCHEMA_VERSION 4->5, CON-10); batched on slot-a | owner
- 2026-12-13 | E3 Done when, Gate | added look-viewer HTML diff | owner
- 2026-12-13 | E4 | added [flight] P2 stall/gap & frame-65416 on slot-b (D2) | owner
- 2026-12-13 | E3 | open -> parked E3-record.md (ceil3 -0.079 ms at 0 B local) | lead
## Close
