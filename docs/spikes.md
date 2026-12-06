# Spike register

Time-boxed experiments that answer a question before a decision. Opened and closed with `/spike`. Spike code lives on its spike branch and is never merged into the main crates as-is. **Each spike's report, numbers and renders live in `spikes/<name>/results/`** (`results.md` with a Visuals section; the `spike` skill has the rule). `docs/spikes/` holds only the frozen images of SPIKE-03 to 07.

Proposed after M8: game-layer exploration, a vehicle on chunk collision (`docs/roadmap.md`).

Per-spike register sections of M5 and M6: `docs/archive/M6/spikes.md`. Closed spikes up to M7 (SPIKE-08 to 32 and the explorations): `docs/archive/M7/spikes.md`. Closed spikes of M8 (SPIKE-33 to 57, 59 and 60) and of the M9 groundwork and Option B after the M8 acceptance (SPIKE-58, 61 to 84): `docs/archive/M8/spikes.md`. Closed spikes of the M9 groundwork from SPIKE-85 to 106 (SPIKE-96 never run): `docs/archive/M9/spikes.md`. Closed spikes of P3 (SPIKE-107 to 144): `docs/archive/P3/spikes.md`. Closed spikes of earlier milestones: `docs/archive/M0-M3/spikes.md` (SPIKE-01 to 04), `docs/archive/M4/spikes.md` (SPIKE-05 to 07). SPIKE-10 was never used. Closed spikes of S-Erosion-4 (SPIKE-145 to 147): `docs/archive/S-Erosion-4/spikes.md`. Closed spikes of S-Erosion-5 (SPIKE-148): `docs/archive/S-Erosion-5/spikes.md`. Closed spikes of S-Erosion-6 (SPIKE-149): `docs/archive/S-Erosion-6/spikes.md`. Closed spikes of S-Erosion-7 (SPIKE-150 to 152): `docs/archive/S-Erosion-7/spikes.md`.

## Index of open and planned spikes
| Id | Title | Status | Results |
|---|---|---|---|
| SPIKE-96 | Cheap edit-aware sky visibility factor for the sky ambient | planned only, not run (waits for the owner's look decision on the sky ambient (ADR 0095 was never written) and a perf slot; the horizon bake stays until it decides) | plan: `spikes/sky-visibility/results/plan.md`; no results folder |
| SPIKE-153 | S-Erosion-7 (before O8's bake): what K5 with climate and rock drivers costs and changes | closed 2026-12-06: the drivers cost about 0-1 s and 0-10 MiB a region; hills' -41 % relief is the runoff weight alone (arid contrast); K contrast raises M1's basins; E1 landed in #1865 with `K5_K_EXPONENT` 0.25 (owner: D1's M1 basin bar at most 25.0 %); round 2 in `round2.md` | `spikes/k5-drivers/results/results.md`, `round2.md`; branch `spike/k5-drivers` |
| SPIKE-154 | S-Erosion-8 (the owner's Q4, fix in S-Erosion-9): why the alpine valley floors reach 0 m 110-180 km inland: K5's carve, the base generator's +1.0 m shelves, the C1 read's -80 m overshoot | closed 2026-12-06: the law is fine; 41 % of the floors drain to the base's 53 inland ocean pockets (K5 outlets) and the 60 m uplift taper removes the gradient; the +1 m is `MIN_LAND_M`; the -80 m is K5's read between centres (main's GEN-210 hides it); three fixes for S-Erosion-9 (the lead signed, 2026-12-06: continue; fix 2 first or 1 and 2 together) | `spikes/inland-valleys/results/results.md`; branch `spike/k5-drivers` |

Every exploration gets a `SPIKE-NN` entry.
