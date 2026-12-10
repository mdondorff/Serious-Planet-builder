# S-GroundTex-4: the surface material within its budget
Status: closed (owner, 2026-12-10)
Opened: 2026-12-09   Closes by: 2026-12-16   Owner look: 2026-12-16   R&D lane: spikes
Objective: the material function and the rock and grass method M2 together replace today's ground shading inside REND-044's 2.0 ms at the 13 baseline poses, or the owner has the numbers to change the bar.
Out of scope:
- O5; landform-erosion O8; plants, cliffs, painted layers; the height blend; the T0 encoding; per-node material weights (parked: only if E1 misses its share).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O3] Spill-free material function | P | on `spike/*`: drivers in three vec4 (no indexed local array), one pass with no weight array (`acc += q * appearance; s += q`, scaled at the end), trapezoids branch- and division-free from CPU-precomputed `(a, 1/rise, d, 1/fall)`; the top two `(id, weight)` in scalars for M2; bench sheet | num: the function alone (today's ground detail compiled out) at most 0.6 ms at the 13 poses (median, RTX); num: TEST-226's bounds; num: the top two weights within 1e-4 of the CPU's, their ids equal where the gap to the next exceeds 2e-4 (no id twice) | lane-days 2 -> park, keep-off | crusader | promoted E1-record.md | SPIKE-161 |
| E2 | [ground-textures O3] Terrain overdraw | P | fragments per pixel counted at the 13 poses; if over 1.5 at any, a front-to-back block order or a depth pre-pass on `spike/*` | num: depth complexity per pose reported; num: at alpine-30m the terrain pass without the material at least 20 % below main's (3.32 ms, E3's cmp-main), or shaded fragments at least 30 % fewer with the whole pass faster; num: picture bit-equal | lane-days 2 -> park, record | explorer | promoted E2-record.md | #1982 |
| E3 | [ground-textures O4] M2's cost ladder | P | M2 only, in order: the projection and frame once per fragment for both sets (E5's split: 2.27 ms left with all parts off); no indexed local arrays, no `e5_fdiv`; one `e5_sample_on` in the cube-edge band; a warp-coherent distance fade; means as constants; an up-plane fast path or biplanar; BC7 and BC5 sets; per-pixel tap or weight pruning last (one tap saved 0.03 ms: warp divergence); a two-stage fade (hex to 1 tap over lod 4-6, to the mean over 6.5-8), UDN or RNM normal blending, a smooth second-set threshold; each step measured; a before/after sheet | num: M2 at most 1.0 ms at the 13 poses (REND-088); num: `ground_reqs` REND-081 to 086 no worse than SPIKE-160, REND-087's rock drift measured, with the normal maps' mean tilt removed at import | lane-days 2 -> park, record | spikes | promoted E3-record.md | SPIKE-160 |
| E4 | [ground-textures O3, O4] E1 and M2 together, looked at | P | now, for D2 (owner): E1 feeds M2 with E2's order on `spike/*`, replacing today's detail; default switch unchanged (one /bless at O5) | num: all ground shading at most 2.5 ms at every baseline pose (D2); look: bench sheet and the 4-region flight | lane-days 1 -> park, record | crusader after E1, E3 | promoted E4-record.md | sgt4-e4 |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Promote E1, E3 (and E2 if used) into O5 | when E4's combined number meets 2.0 ms | pauses the promotion | 2026-12-13 08:00 | promote (owner 12-10) |
| D2 | E1 + M2 over 2.0 ms: widen, per-node weights, or cut | from E1-E3 | pauses E4 | 2026-12-13 08:00 | A: 2.5 ms (owner 12-10) |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: the material function's version (E1 on a spike branch)
Sprint views: none (the switch and its /bless move to O5)
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | the possible 0.1 ms off-path residual at alpine sunset; no RTX window before E1 to E3 close | S-GroundTex-3 E3 | no, because the off path only | dropped |
## Changes
- 2026-12-09 | Status | draft -> active | owner
- 2026-12-10 | E1 State | open -> running: a 2-hour check after the miss | owner
- 2026-12-10 | E3 Done when | + two-stage fade, UDN/RNM, second-set threshold | owner (Carbon)
- 2026-12-10 | D2 | held for E1's check, E2, E3 | owner
- 2026-12-10 | E1, E3 | shares missed; D2 | lead
- 2026-12-10 | E4 | runs now for D2 | owner
- 2026-12-10 | D2; E4 Gate | A, 2.0 -> 2.5 ms | owner
- 2026-12-10 | E2 | promoted | owner
- 2026-12-10 | D1; E1, E3, E4 | promoted | owner
## Close
Closed 2026-12-10 (owner: "decision: D1 = promote both E1 and M2 into O5. Please close S-GroundTex-4"); report `S-GroundTex-4-report.md`; next S-GroundTex-5.
