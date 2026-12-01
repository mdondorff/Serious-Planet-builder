# Spike register

Time-boxed experiments that answer a question before a decision. Opened and closed with `/spike`. Spike code lives on its spike branch and is never merged into the main crates as-is. **Each spike's report, numbers and renders live in `spikes/<name>/results/`** (`results.md` with a Visuals section; the `spike` skill has the rule). `docs/spikes/` holds only the frozen images of SPIKE-03 to 07.

Proposed after M8: game-layer exploration, a vehicle on chunk collision (`docs/roadmap.md`).

Per-spike register sections of M5 and M6: `docs/archive/M6/spikes.md`. Closed spikes up to M7 (SPIKE-08 to 32 and the explorations): `docs/archive/M7/spikes.md`. Closed spikes of M8 (SPIKE-33 to 57, 59 and 60) and of the M9 groundwork and Option B after the M8 acceptance (SPIKE-58, 61 to 84): `docs/archive/M8/spikes.md`. Closed spikes of the M9 groundwork from SPIKE-85 to 106 (SPIKE-96 never run): `docs/archive/M9/spikes.md`. Closed spikes of P3 (SPIKE-107 to 144): `docs/archive/P3/spikes.md`. Closed spikes of earlier milestones: `docs/archive/M0-M3/spikes.md` (SPIKE-01 to 04), `docs/archive/M4/spikes.md` (SPIKE-05 to 07). SPIKE-10 was never used.

## Index of open and planned spikes
| Id | Title | Status | Results |
|---|---|---|---|
| SPIKE-96 | Cheap edit-aware sky visibility factor for the sky ambient | planned only, not run (waits for the owner's look decision on the sky ambient (ADR 0095 was never written) and a perf slot; the horizon bake stays until it decides) | plan: `spikes/sky-visibility/results/plan.md`; no results folder |
| SPIKE-145 | The K5 de-faceting levers: C2 upsampling, isotropic diffusion, 2-receiver D-infinity (S-Erosion-2 E4, mode P) | open 2026-11-29 (no measured row before E3's metrics land) | `spikes/k5-defacet/results/results.md` |
| SPIKE-146 | The K5 round from r3b: no sill lifting, pit fill, headwater ramp, catchment-local (S-Erosion-3 E3, mode P) | open 2026-11-30 (no measured row before spikes' E2, TEST-179) | `spikes/k5-sills/results/results.md` |
| SPIKE-147 | The K5 round from r4e: trunk groove and divide wall (S-Erosion-4 E3, mode P) | open 2026-12-01 (no measured row of a new lever before spikes' E1, TEST-181) | `spikes/k5-trunks/results/results.md` |

Every exploration gets a `SPIKE-NN` entry.
