# S-GroundTex-7: S-GroundTex-6 port, v5 preset, per-node pruning, flight P2
Status: closed (owner, 2026-12-15)
Opened: 2026-12-13   Closes by: 2026-12-16   Owner look: 2026-12-15 (TEST-235 /bless)   R&D lane: slot-rd
Objective: Land E1-E3's port & Earth v5 under one TEST-235 /bless, measure per-node pruning, and fix flight P2 stall/gap.
Out of scope:
- lighting, instancing, erosion O8, displacement (E5 parked), resize freeze, `sccache` (deferred in 3-day pilot).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O5] Port E1-E3 (`spike/sgt6-e12-look`, `spike/e3-tone`) | X | OpenSpec in main: spill fix (`REND-091`), per-tile flag + CPU bounds, height blend (S1), pack v2 (`BUILD-092`), `far_g` uniform | num: <= 2.5 ms 12/13, alpine-30m <= 2.92 ms (REND-077, 12-13); num: BUILD-093 <= 168 regs, 0 B local; num: REND-083 (c) <= 1 m; num: REND-087 <= 2%; func: 13-pose 0 px > 2/255, fuzz 0, LOD 6.5-8 no-pop, M2 oracles, numerics | lane-days 2 -> carried | slot-a | done 2026-12-15 | #2049 (`ec002c59`); 168r/0B; 11/13<=2.5ms, v5 alpine limits accepted (CON-31) |
| E2 | [ground-textures O5] Earth preset v5 & shallow-water | X | `SCHEMA_VERSION` 4->5 (`CON-10`): shore/seabed 0.0-1.0 m, sand k=150, `forest` id 10; batched on `slot-a` | look: TEST-235 12 lit goldens (single /bless); func: CON-10 v4->v5 + TEST-226 | lane-days 1 -> carried | slot-a (E1) | done 2026-12-15 | #2049 (`ec002c59`); 12 goldens blessed (`c493c997`) |
| E3 | [ground-textures O5] Material per-node pruning | P | on `spike/*`: ceiling (3 entries), exact CPU interval pruning + `look-viewer` HTML diff | num: alpine-30m <= 2.5 ms; num: BUILD-093 <= 168 regs, 0 B local; func: 13-pose + fuzz + look-viewer | lane-days 2 -> park, record | slot-rd | parked E3-record.md | #2047; ceil3 -0.079 ms (2.999 ms); parked (D3) |
| E4 | [flight] P2 cold first-plan stall, 40-60 s gap & `frame-65416` | X | replay `frame-65416`; attribute & fix 25.2 s stall and 40-60 s gap | func: `frame-65416` + stall/gap fixed w/ Tier A/B; num: RTX replay improved | lane-days 2 -> carried | slot-b | done 2026-12-14 | #2048 (`d144dfe4`); 47911 25.2->3.48s (0 gap); 65416 3.68->0.75s |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | WDEF-021 v4 fixes into E2 (`SCHEMA_VERSION` 4->5)? | increment to v5 (`CON-10`) | keep parked | 2026-12-13 | answered: v5 in E2 (owner, 2026-12-13) |
| D2 | Add E4 (`[flight]` P2 + `frame-65416`) on `slot-b`? | yes | out of scope | 2026-12-13 | answered: yes (owner, 2026-12-13) |
| D3 | Promote E3 per-node pruning after record | keep-off (`material_breakup` & M2 2nd set) | keep-off | 2026-12-15 | answered: keep-off, park w/ evidence (owner, 2026-12-15) |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: MATERIAL_FUNCTION_VERSION, DRIVER_VECTOR_VERSION, SCHEMA_VERSION
Sprint views: lit_material_pad_eye1p8m, lit_material_flank_30m, lit_material_shore_60m, lit_material_site_3km
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
## Changes
- 2026-12-13 | Status, E1-E4 | opened (Closes by 2026-12-16; F1-F4; D1 v5, D2 E4) | owner
- 2026-12-13 | E3 | open -> parked E3-record.md (ceil3 -0.079 ms at 0 B local) | lead
- 2026-12-15 | E1 Gate | CON-31: Earth v5 alpine named limits accepted (`2.589 ms`, `2.991 ms`; 0 vs 429 flagged; `REND-091` unchanged) | owner
- 2026-12-15 | E2, D3, Status | 12 TEST-235 blessed (`c493c997`); D3 parked; active -> closed | owner
## Close
Closed 2026-12-15 (owner): E1+E2 done (#2049), E3 parked (#2047), E4 done (#2048); report `S-GroundTex-7-report.md`.
