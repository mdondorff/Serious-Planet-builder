# S-Erosion-6 E2: record (2 rounds, parked 2026-12-04)
Draft by sonnet-spikes for `docs/milestones/S-Erosion-6/E2-record.md`; no PR. Mode P at its round limit. Nothing is promoted; GEN-188's monotone cubic stays. Research: `spikes/o3-raisr/results/` (`results.md`, `bars-e2.md`, `bar7.md`, `fit.json`) on `spike/o3-raisr` (SPIKE-149). Rows: `e2` = `PLANET_SPIKE_O3_RAISR=1` (216 5 x 5 filters by angle, strength, coherence; 16 phases; exact at cell centres), `e2c` = with `CREASE=6`. Round 1 trained on a 3 m D8 trench, round 2 on K7's own carve (the lead's order).

| Criterion | Class | Value (D1-bars.md, 2026-12-02) | e2 (round 2) | Verdict |
|---|---|---|---|---|
| 1 determinism | func | bit-identical, 1 and 8 threads, batch = single | every bench window; tier A | pass |
| 2 seams | num | within main's gap + 1 mm | all regions (alpine 7.69e-3 m, main 7.62e-3); cube edge: tier A | pass |
| 3 LOD-008, LOD-012 | func | every candidate | every sample inside; bound = range widened 2.55 x (loose); tier A | pass |
| 4 water, shores | num | 0 on wet cells + 1-cell ring | 0 of 1,412-4,096 samples differ | pass |
| 6 relief | num | 10 km +-10 %, 2 km -20/+15 % | 0.997-0.999 / 0.995-1.004 | pass |
| 7 step read (alpine / hills / piedmont / coast) | reported | 102 m peak over background, 1 = none | main 39 / 14 / 80 / 19; **e2 54 / 60 / 73 / 116** (raises it); e1 27 / 13 / 70 / 13; e3p 7 / 6 / 12 / 10 | reported |
| 8 decode time | reported | ms against main | 3-8 x main per sample (1 thread, indicative); perf window before any port | reported |
| held-out RMSE | reported | against the plain upsample | r1 (plain 7-14 m): Smokies -0.3 %, Canyon -2.9 %; r2 (34 / 70 m): -0.9 %, -1.6 % (ridge 10; ridge 2: -1.1 %, -3.0 %) | reported |
| 9 look | look | owner's flight 2026-12-08 | not flown; moves the surface 0.02-1.5 m at p50 (max 29.8 m) | park |

- Why park: the filters are safe but weak (a 102 m `L` holds too little for a 5 x 5 filter to recover the 25 m gully, whichever steps it trains on) and raise the 102 m peak. D3 (owner, 2026-12-03): C+, O3 closes on e3p, port in the next sprint.
- Bar 7 for E1 and E3 (alpine / hills / piedmont / coast): e1r2 13 / 9 / 15 / 14; e3r2 16 / 9 / 52 / 14; e3p + STEER_L=2 7.0 / 5.5 / 9.4 / 9.9 (not flown); e3r2 + STEER_L=2 18.7 / 8.9 / 52.4 / 14.0 (flown); main on that build unchanged.

## What stays on the spike branch
- `spike/o3-raisr` (head `ffb7bfa1f`, tag `spike/o3-raisr-final`): `o3_raisr.rs`, the 332 KB table, `raisr_fit`, `step_read`, 3DEP reader `testkit/dem3dep.rs`; nothing is ported.
- Fit data (CON-27): five USGS 3DEP 1 m tiles in `SeriousPlanetData/dem/3dep-1m/` (`NOTES.md`; public domain); sizes, hashes, cuts, table hash in `fit.json`. Dumps `tmp/s6-e2/` (8.9 MB, logs and tables only) kept.

## Port notes
- ADR 0108: the table is a named Earth preset parameter, not a kernel literal; its hash enters the field key.
- CON-30: a read reaches 8 x 8 cells (main 4 x 4): a partition-invariance note and test; CON-14: `f64`, `libm`.
- A per-filter bound on the patch's own cells would replace the 2.55 x widening.
