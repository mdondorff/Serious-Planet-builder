# Spike register

Time-boxed experiments that answer a question before a decision. Opened and closed with `/spike`. Spike code lives on its spike branch and is never merged into the main crates as-is. **Each spike's report, numbers and renders live in `spikes/<name>/results/`** (`results.md` with a Visuals section; the `spike` skill has the rule). `docs/spikes/` holds only the frozen images of SPIKE-03 to 07.

Proposed after M8: game-layer exploration, a vehicle on chunk collision (`docs/roadmap.md`).

Per-spike register sections of M5 and M6: `docs/archive/M6/spikes.md`. Closed spikes up to M7 (SPIKE-08 to 32 and the explorations): `docs/archive/M7/spikes.md`. Closed spikes of M8 (SPIKE-33 to 57, 59 and 60) and of the M9 groundwork and Option B after the M8 acceptance (SPIKE-58, 61 to 84): `docs/archive/M8/spikes.md`. Closed spikes of the M9 groundwork from SPIKE-85 to 106 (SPIKE-96 never run): `docs/archive/M9/spikes.md`. Closed spikes of P3 (SPIKE-107 to 144): `docs/archive/P3/spikes.md`. Closed spikes of earlier milestones: `docs/archive/M0-M3/spikes.md` (SPIKE-01 to 04), `docs/archive/M4/spikes.md` (SPIKE-05 to 07). SPIKE-10 was never used. Closed spikes of S-Erosion-4 (SPIKE-145 to 147): `docs/archive/S-Erosion-4/spikes.md`. Closed spikes of S-Erosion-5 (SPIKE-148): `docs/archive/S-Erosion-5/spikes.md`. Closed spikes of S-Erosion-6 (SPIKE-149): `docs/archive/S-Erosion-6/spikes.md`.

## Index of open and planned spikes
| Id | Title | Status | Results |
|---|---|---|---|
| SPIKE-96 | Cheap edit-aware sky visibility factor for the sky ambient | planned only, not run (waits for the owner's look decision on the sky ambient (ADR 0095 was never written) and a perf slot; the horizon bake stays until it decides) | plan: `spikes/sky-visibility/results/plan.md`; no results folder |
| SPIKE-151 | S-Erosion-7 E5: an additive 50-200 km range spine for the belts' 300 km look | closed 2026-12-05: parked after 2 rounds (safety bars pass, the owner's look: not a clear win over main; flank7's upper-right lake is absent); main stays | `spikes/belt-spine/results/results.md`, `round1.md`, `round2.md`, `docs/milestones/S-Erosion-7/E5-record.md` |
| SPIKE-152 | S-Erosion-7 E4: where the lake rim cells under the level come from, and the owner's flight findings | closed 2026-12-05: rim cells attributed; frame-1675's ledges were GEN-206 v1's freeze, fixed by #1832 | `spikes/bowl-rims/results/results.md`, `attribution.md` |
| SPIKE-153 | S-Erosion-7 (before O8's bake): what K5 with climate and rock drivers costs and changes | measured 2026-12-05: the drivers cost about 0-1 s and 0-10 MiB a region, rims stay sound, but 1-81 % of the land moves by over 20 m and M1's bars fail (basins 29.66 %, p95 depth 750 m); Decision signed by the lead 2026-12-05: continue with a revision (a calibration, S-Erosion-8 E1, draft) | `spikes/k5-drivers/results/results.md`; branch `spike/k5-drivers` |
| SPIKE-150 | O3 roughness pass over E1's smoothed read (S-Erosion-7 E2, mode P) | closed 2026-12-05: parked after round 1 (the lever passes D1's bars at 8 m but reads weak, a ripple at 16 m; E1 stays as it is; the reopen note is in the results) | `spikes/o3-roughness/results/results.md`; branch `spike/o3-roughness` |

Every exploration gets a `SPIKE-NN` entry.
