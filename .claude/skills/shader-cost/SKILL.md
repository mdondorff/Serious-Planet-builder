---
name: shader-cost
description: Reduce a WGSL shader's cost with the driver's own counts: measure registers and local memory with `cargo xtask shader-stats` (BUILD-093), make one change, re-measure, check parity, then time it in a lead's window (REND-077). Use when a shader change misses a cost gate or a pass is slower than expected, before guessing from the source.
---
Never judge register pressure or spills from WGSL alone: naga and the driver decide them. The counts explain a cost; REND-077 timing decides it (ADR 0142).

**1. Baseline.** Dump the exact source and measure it.
- `planet test-render ... --shader-dump target/shader-dump/<name>` (the same scene, look, pack and switches as the timing run); `index.txt` names each module file.
- `cargo xtask shader-stats --fragment <fs> --constant <NAME=VALUE>... target/shader-dump/<name>/<file>.wgsl` with the pipeline's override constants (the terrain's material pipelines: `--constant SURFACE_MATERIAL=1`; see `MATERIAL_CONSTANTS` in `terrain.rs`): without them the gated code is dead and every variant measures the same: registers, local B, stack B, binary B per stage; the header names the adapter and driver.
- Local B above 0 means spills or an indexed array in local memory; NVIDIA does not separate the two.

**2. One change at a time.** Change one thing, dump again, and pass both files: `shader-stats ... before.wgsl after.wgsl` prints each count's change.
- Look first at: values fetched early and used late (sink the load); `var` arrays indexed by a runtime value (unroll into scalars or vec4); work repeated per tap or per plane that is constant per fragment (hoist it); a second evaluation of a noise or hash the shader already made.
- Keep a change only if it lowers registers or local memory without a large rise in binary size (more code can cost more than it saves).
- No `f16` and no subgroup operations without their own ADR (adapter support, CON-14 parity).

**3. Parity.** The change must not move the result: the oracles of the touched function (its compute-entry oracle, TEST-226-style bounds) and `cargo xtask test gpu`; goldens only through `golden-review`. Run `numerics-reviewer` on every WGSL change. Never weaken a test to keep a gain (CON-31).

**4. Timing.** Ask the lead for a window and measure with REND-077's protocol (interleaved rounds against the baseline binary). Report the counts beside the times; a count that improved with no time gain is a finding, not a result.

**5. Report.** One table per change: file, entry point, stage, the four counts and their change, then the timing. Machine counts are examples, never rules in a spec.
