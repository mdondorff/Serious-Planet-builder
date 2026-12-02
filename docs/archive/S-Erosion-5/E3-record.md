# S-Erosion-5 E3: record (2 rounds, parked 2026-12-02)
Mode P at its round limit. Parked on the owner's word (2026-12-02, in chat): E4 skipped, D2 keep-off, D3 no; O2 paused on main's 814 m base, O3 next as a runtime decode of main's `L` (S-Erosion-6). Nothing is promoted; today's base stays. Research: `spikes/k5k7-coupled/results/results.md` on branch `spike/k5k7-coupled` (737e3d11a; SPIKE-148; main's copy is the opening stub). Reviews: lanes digest `review/s5-e3-review-2026-12-02.md`, `review/fable-s5-e3-review-2026-12-02.md`; sheets `look-S-Erosion-5-E3/index.md`.

| Criterion | Class | Value and date set | r4e | both | both + area 1,000 | Verdict |
|---|---|---|---|---|---|---|
| 1 X8 by sign on S0 | dom | convex <= 0.30, concave <= 0.19 (TEST-179, TEST-181; 2026-12-02) | fails 6 windows | 7 of 9; hills 0.319 / 0.408, R3b concave 0.203 | as both | fail |
| 2, 6 relief: mountains 10 km; 1-2 km p95 | num | within 10 %; <= 1.15 (2026-12-02) | pass | pass | pass | pass |
| 3-5 relief: lowlands; 1-2 km p50 | num | 0.85-1.15 / 0.75-1.20 / >= 0.75 (2026-12-02) | pass | fail, 5 windows | borderline: piedmont 1 km 0.850, just under its floor (explorer) | fail (both) |
| 7 fine band, spot 3555 | num | 3.6-12.7 m (2026-12-02) | 4.13 m | 3.41 m | 5.04 m | fail (both) |
| 8 direction share | reported | target 0.30 (did not calibrate) | 0.386 | 0.387 | 0.384 | reported (main 0.324) |
| 9, 10 basins, bench lakes | num | <= main; <= 2 x main (2026-12-02) | pass | pass | not baked | pass |
| 11 lake rims per region: cells under; worst depth; lakes under | num | <= max(ceil(1.05 x main), main + 8); <= main + 1.0 m; <= main + 1 (2026-12-02); main 117 / 168 / 90 / 602; hills 46.7 m; 3 / 1 / 2 / 25 | 298 / 784 / 87 / 1,055; hills 93.0 m; 6 / 1 / 2 / 31 | 366 / 919 / 39 / 1,017; hills 93.6 m; 5 / 1 / 2 / 27 | not baked | fail |
| 12 tile seams, `k7-layout` | func | p99 and max <= 2 x baseline, 0.0057 m / 4.1 m (2026-12-02) | ok | p99 0.181 m, max 23.8 m (unattributed; no k5-alone read) | p99 2.62 m, max 54.0 m | fail |
| 13 determinism | func | tier A; two thread counts (2026-12-02) | tier A only | pass (coast, 1 and 8 threads) | pass | pass |
| 15 look | look | sheets (2026-12-02) | - | frame 24270's terrace rows gone; lowland flattened; ribs at spot 3555 kept; pale patches | - | park (owner, 2026-12-02) |

- With every lever off the spike build equals main bit for bit on all nine windows.
- The comb is K7's own D8 incision (a diagnosis, unverified: incision off read share 0.296 and fine band 1.66 m; the dumps are gone). D-infinity enters only K7's target height (`carve.rs:371-383`); the incision strength reads the D8 area (Fable).
- Bar 11 is failed by r4e already, on K5's side: the hills lake changed (rim 77 k -> 29 k cells). Candidates: C2's read ringing at the shore step (`region_bake.rs:320`), or D-infinity with diffusion reshaping the fill; not attributed.
- Bar 12: K7's levers (p99 0.0205 m, max 14.2 m) fail; D-infinity alone (p99 0.0175 m, max 3.6 m) fails on p99, a ratio artifact in Fable's reading. The area-cap row's CON-30 dependence: the local carve's catchment is bounded by the cap, not the halo (`k7.rs:852-864`).
- D3, the grid-relative core (D-infinity, cell-scaled widths) to main switched off: answered no (owner, 2026-12-02); main stays as it is.
- Why park (owner, 2026-12-02): no row passes (CON-31); b121 over-blurs the lowland ridges and r4e worsens the lake rims; the 102 m gully look at close range (frame 24270) dominates, so O3 moves to a runtime decode.

## What stays on the spike branch
- `spike/k5k7-coupled` (tag `spike/k5k7-coupled-final`): the `_B121`, `_B121S`, `_K7_*` switches, their tier-A tests, the round tables; nothing is ported.
- The `both` row for the owner's visual flight: lanes digest `sprints/S-Erosion-5-both/` (pinned binary, bakes, `fly.md`); kept until the owner releases it.
- Dumps `tmp/explorer-e2/` and `tmp/s5-e1/`: to be deleted by their lanes after the close (logs and tables kept).
