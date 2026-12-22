# Spike register

Time-boxed experiments that answer a question before a decision. Opened and closed with `/spike`. Spike code lives on its spike branch and is never merged into the main crates as-is. **Each spike's report, numbers and renders live in `spikes/<name>/results/`** (`results.md` with a Visuals section; the `spike` skill has the rule). `docs/spikes/` holds only the frozen images of SPIKE-03 to 07.

Proposed after M8: game-layer exploration, a vehicle on chunk collision (`docs/roadmap.md`).

Per-spike register sections of M5 and M6: `docs/archive/M6/spikes.md`. Closed spikes up to M7 (SPIKE-08 to 32 and the explorations): `docs/archive/M7/spikes.md`. Closed spikes of M8 (SPIKE-33 to 57, 59 and 60) and of the M9 groundwork and Option B after the M8 acceptance (SPIKE-58, 61 to 84): `docs/archive/M8/spikes.md`. Closed spikes of the M9 groundwork from SPIKE-85 to 106 (SPIKE-96 never run): `docs/archive/M9/spikes.md`. Closed spikes of P3 (SPIKE-107 to 144): `docs/archive/P3/spikes.md`. Closed spikes of earlier milestones: `docs/archive/M0-M3/spikes.md` (SPIKE-01 to 04), `docs/archive/M4/spikes.md` (SPIKE-05 to 07). SPIKE-10 was never used. Closed spikes of S-Erosion-4 (SPIKE-145 to 147): `docs/archive/S-Erosion-4/spikes.md`. Closed spikes of S-Erosion-5 (SPIKE-148): `docs/archive/S-Erosion-5/spikes.md`. Closed spikes of S-Erosion-6 (SPIKE-149): `docs/archive/S-Erosion-6/spikes.md`. Closed spikes of S-Erosion-7 (SPIKE-150 to 152): `docs/archive/S-Erosion-7/spikes.md`. Closed spikes of S-Erosion-8 (SPIKE-153 to 154): `docs/archive/S-Erosion-8/spikes.md`. Closed spikes of S-GroundTex-1 (SPIKE-156 to 157): `docs/archive/S-GroundTex-1/spikes.md`. Closed spikes of S-GroundTex-2 (SPIKE-158): `docs/archive/S-GroundTex-2/spikes.md`. Closed spikes of S-GroundTex-3 (SPIKE-159 to 160): `docs/archive/S-GroundTex-3/spikes.md`. Closed spikes of S-GroundTex-4 (SPIKE-161 to 162): `docs/archive/S-GroundTex-4/spikes.md`. Closed spikes of S-GroundTex-6 (SPIKE-164): `docs/archive/S-GroundTex-6/spikes.md`. Closed spikes of S-GroundTex-7 (SPIKE-165): `docs/archive/S-GroundTex-7/spikes.md`. Closed spikes of S-GroundTex-8 (SPIKE-166): `docs/archive/S-GroundTex-8/spikes.md`.

## Index of open and planned spikes
| Id | Title | Status | Results |
|---|---|---|---|
| SPIKE-167 | Material-choice surface scale: the surface the drawn material and cover read slope from (S-Instancing-1 R1) | closed 2026-12-22, revise: a fixed-level landform slope removes the speckle but erases real small landforms; next, prototype the relief-free (`B + L`) slope | `spikes/material-scale/results/README.md` |
| SPIKE-96 | Cheap edit-aware sky visibility factor for the sky ambient | planned only, not run (waits for the owner's look decision on the sky ambient (ADR 0095 was never written) and a perf slot; the horizon bake stays until it decides) | plan: `spikes/sky-visibility/results/plan.md`; no results folder |

Every exploration gets a `SPIKE-NN` entry.
