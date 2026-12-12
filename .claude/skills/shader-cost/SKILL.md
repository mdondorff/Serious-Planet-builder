---
name: shader-cost
description: Measure and reduce a WGSL shader's GPU cost from the driver's own counts (registers, local memory and spills, stack, code size) with `cargo xtask shader-stats` (BUILD-093), then confirm with REND-077 timing. Use for any shader change that touches a cost gate or budget (REND-044, BUDG-002), when a pass is slower than expected, or before guessing about register pressure, occupancy or spills from the source.
---
# Shader cost: measure, change one thing, re-measure, time

The source does not tell what a shader costs: naga (WGSL to SPIR-V, with wgpu's bounds-check policies) and then the driver (SPIR-V to ISA) decide registers, spills and code size. The counts explain a cost; REND-077 timing decides it (ADR 0142). Counts are evidence for a change, never a gate, and machine counts appear in specs only as examples.

## 1. Baseline: measure exactly what the driver gets
- Dump the composed source of the scene you time (same look, pack, switches): `planet test-render ... --shader-dump target/shader-dump/<name>`; `index.txt` names each module file (`<label>-<hash>.wgsl`).
- Measure it: `cargo xtask shader-stats --fragment <fs> [--vertex <vs>] --constant <NAME=VALUE>... target/shader-dump/<name>/<file>.wgsl`.
  - Pass the pipeline's override constants (`MATERIAL_CONSTANTS` in `terrain.rs`, e.g. `SURFACE_MATERIAL=1`); without them the gated code is dead and every variant reads the same, low register count.
  - The header names the adapter, driver, naga version and the source hash: quote them with every number.
- Read the counts (NVIDIA through `VK_KHR_pipeline_executable_properties`; another vendor may name them differently, `--raw` prints all):

| Count | What it means | What to do |
|---|---|---|
| Registers per thread | sets occupancy: warps an SM can hold = the register file / (registers x 32, rounded to the allocation unit), up to the SM's warp limit | a lower count helps only when it crosses the next allocation step; compute the step for the adapter, don't assume one |
| Local memory B | spills or a runtime-indexed array placed in memory; NVIDIA reports them together | aim for 0 in hot passes; find its source by stubbing candidates one at a time |
| Stack B | calls or recursion the driver could not inline | usually 0; non-zero needs a look |
| Binary B | the code size, a proxy for instructions (NVIDIA reports no instruction count) | more code can cost more than the registers it saves |

## 2. Diagnose: the usual causes, most likely first
1. **Arrays indexed at run time** (`var` arrays, per-plane or per-tap tables) go to local memory. Unroll into scalars or `vec4`s, or recompute each element where it's used (S-GroundTex-5: the stored per-plane axes caused E1's 80 B; recomputing them gave 0 B at the same register count).
2. **Values fetched early and used late** stay live across every later fetch. Move the load to just before its use, or recompute cheap values instead of holding them.
3. **Work repeated per tap, plane or face** that is constant per fragment, or a noise or hash the shader already evaluated. Compute it once (S-GroundTex-5 E4: its own position setup and noise per layer, doubled in the cube-edge band, cost about 1 ms).
4. **Runtime branches keep the registers of their largest side.** A pipeline override constant removes code; a runtime flag does not lower the count, only the work on the cheap side.
5. **Loops with several live accumulators.** Split or fuse loops so fewer values are live at once; hoist invariants.
6. **Bounds checks** from wgpu's policies add instructions on dynamic indices; prefer constant indices or provably bounded ones. Never turn the checks off.
7. **Half precision and subgroup operations** only by their own ADR (adapter support on WARP and lavapipe, CON-14 parity).

## 3. One change at a time
- Change one thing, dump again, and compare: `cargo xtask shader-stats ... before.wgsl after.wgsl` prints each count's change.
- Keep a change only if a count drops without a large rise in binary size, and only if a later timing shows it.

## 4. Parity
- The result must not move: the touched function's oracle (its compute-entry oracle and declared bound), `cargo xtask test`, and `cargo xtask test gpu`; goldens only through `golden-review`.
- Run `numerics-reviewer` on every WGSL change. A bound may change only by re-derivation from the new design, never to fit a measured value; never weaken a test (CON-31).

## 5. Timing decides
- Ask the lead for an RTX window; measure with REND-077 (paired, interleaved rounds against the baseline binary, `--ground-pack` explicit), on an idle machine (no cargo anywhere).
- Judge against the gates: ground shading at most 2.5 ms (REND-044); BUDG-002's headroom is reserved for lighting.
- A count that improved with no time gain is a finding, not a result.

## 6. Report
One table per change: file and hash, entry point, stage, the four counts and their change, then the timing per pose against the gate. Put it in the row's record or the lane's digest folder.
