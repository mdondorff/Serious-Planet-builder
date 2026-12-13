# S-GroundTex-6: ground cost levers, height blend, far tone, flight replay, displacement
Status: closed (owner, 2026-12-13)
Opened: 2026-12-12   Closes by: 2026-12-13 07:30   Owner look: 2026-12-12 evening   R&D lane: spikes
Objective: by Sunday 07:30, the ground fits 2.5 ms at all 13 poses with the spill fix and a per-tile flag, the height blend has its cost and look, the far vegetation tone is fixed at its source, the P1/P2 lag replays, and displacement has a research package.
Out of scope:
- lighting, instancing, erosion O8; no row starts after 2026-12-13 04:00 (the quota drops at 08:00).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O5] M2 cost levers | P | on `spike/*`: (1) the 80 B spill fix, timed alone; (2) a conservative per-node one-material bit and index in `tile_refs[node].w` | num: ground at most 2.5 ms at all 13 poses (REND-077); num: TEST-226; func: flag on against off at the same fade, 13 poses, 0 px over 2/255 (tier C) | hours 8 -> park, record | crusader | promoted E1-record.md | 12 of 13 within 2.5; alpine-30m 2.92 (limit) |
| E2 | [ground-textures O5] Height blend alone | P | on `spike/*`: zero-mean height (`albedo_height.a` - mean) times the fade weight, no noise; second-set cut 0.05-0.10 | num: at most 0.15 ms at 13 poses and shader-stats, before the stills; num: REND-083 (c) at most 1 m, no pop at LOD 6.5-8; look: the owner's flight on the spike build | hours 6 -> park, record | crusader after E1 (1) | promoted E2-record.md | at S1's cut, paid by E1 |
| E3 | [ground-textures O5] Far vegetation tone | P | attribute S5's teal (first `gs.diffuse = length(s.n)`, Grass004 0.68); fix at its stage for every LOD (e.g. pack-time normal strength) | num: one term named, its variant removes at least half the shift; num: REND-087 at most 2 % near to far per set; look: the owner's flight (300, 3,000, 12,000 km) | hours 6 -> park, record | spikes after row 0 | promoted E3-record.md | D1: promote into the port |
| E4 | [flight] Replay scene for P1/P2 | X | test-render replays frame-47911-path.txt (525 samples) through the managed loop; per frame residency, slots, evictions, CPU plan and record, GPU passes (BUILD-094, TEST-237) | func: the path end to end on the RTX; num: first-pose totals within 10 % of ground-baseline | hours 8 -> carried | explorer | done 2026-12-13 | replay runs (PRs 2032, 2037, 2039); 10 % gate n/a (named limit) |
| E5 | [ground-textures] Displacement research | R | SPIKE-164: vertex displacement of the finest ring against parallax on rock; ms over E1 inside BUDG-002 without lighting's reserve; the gap to the CPU height (CON-28); the GPU features wgpu lacks (compute and indirect multi-draw exist), a switch's rewrite and WARP/lavapipe parity (CON-26) | func: a research package with a `Decision:` line | hours 8 -> close as is | spikes after E3 | parked E5-record.md | reject (park): no other renderer |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Promote E1, E2, E3 each on its own | at the owner's look tonight; later rows stay on spike/* | keep-off | 2026-12-12 evening | answered: E1, E2, E3 promoted (owner, 2026-12-12/13) |
| D2 | Renderer decision from E5 | none before the owner reads it | keep today's | 2026-12-13 | dropped (E5 parked) |
| D3 | Row 0, carried: material on by default (TEST-235's /bless) | after S1 and the bless | keep-off | 2026-12-12 | done: on by default (PR 2027; owner, 2026-12-12) |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: the material function's version (E1, E2, E3, S1); the Earth preset's schema (S1)
Sprint views: TEST-235's four lit views (S1); E1's flag-on against flag-off view
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | Row 0: S5's Earth table, sand 3, snow 2, the ratio fade (#2019), then TEST-235's candidates, spikes | S-GroundTex-5, owner 2026-12-12 | no, because carried D2 work | done (PRs 2025, 2028, 2029) |
| S2 | Row 0: D2's switch, material on, the pack found (#2021), explorer; merges on D3 | S-GroundTex-5 | no, because D3's own answer | done (PR 2027) |
| S3 | gpu_water_coverage's horizon test into nextest's warp-heavy group (450 s; four CI timeouts on 2026-12-11/12, 92-302 s), explorer | lead, 2026-12-12 | no, because no assertion changes | done (PR 2024) |
## Changes
- 2026-12-12 | Status | draft -> active | owner
- 2026-12-12 | E5 | open -> parked (heavy on the shared machine) | owner
- 2026-12-12 | E2, E3 Gate | look: stills -> the owner's flight on the spike build | owner
- 2026-12-12 | D3 | open -> material on by default (TEST-235 blessed) | owner
- 2026-12-12 | E5 | parked -> running as filler on spare machine time | owner
- 2026-12-12 | E5 | running -> parked (SPIKE-164 closed: reject, park) | lead
- 2026-12-12 | D1 | E3 into the port (E3-record.md); E1, E2 promoted (E2: 12-13, "B; defer both; accept") | owner
- 2026-12-13 | E4 | done with a named limit: the 10 % gate not applicable (no exact plan at the first pose) | owner
## Close
- 2026-12-13: closed (owner's answers of 07:05); report `S-GroundTex-6-report.md`; D3 done, E1-E3 promoted, E4 done (named limit), E5 parked.
