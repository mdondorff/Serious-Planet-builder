## Why
S-GroundTex-5 S4 (the lead's order, 2026-12-11; the owner's WGSL toolchain note as input): E4's look layers failed the 0.4 ms gate by up to 1.09 ms, and timing alone does not say whether a shader crossed a register step or spills. The driver knows what it compiled; this change asks it, for the exact WGSL the renderer composes.

## What Changes
- **BUILD-093** `cargo xtask shader-stats`: WGSL compiled as wgpu does on Vulkan (naga, wgpu-hal 30's options), the driver's register count, local memory, stack and binary size per stage, with the change of each file against the first; `test-render --shader-dump DIR` writes the terrain's composed modules.
- **TEST-236** the command's oracles: options against wgpu-hal's, reflection, refusals, NVIDIA's decode; a local ignored test on a real driver.
- **ADR 0142** (proposed): the tool is a planet-render example (ash and naga as render dev-dependencies; ADR 0004 and 0005 unchanged); the dump on the command line only; timing stays the verdict; no RGA, Apple or GUI tools; `f16` and subgroups only by ADR.
- The `shader-cost` skill: measure, one change, re-measure, parity, then timing in a lead's window.

## Impact
- Specs: build-tooling (BUILD-093), testing (TEST-236).
- Dependencies: `ash` 0.38.0 and `naga` 30.0.1 as render dev-dependencies, both already in the lock through wgpu; xtask gains none.
- Renderer: three terrain module sites call the dump (a no-op without the option); no pixel, plan or pipeline changes, so no golden moves. The dump folder is a process-wide setting on purpose (set once by the CLI; the module sites are deep in pipeline creation); a per-renderer option is the alternative if tests ever need two folders at once.
- The first run (main's E1 ground fragment against E4 and the cut) goes into the E4 record draft as a redesign seed.
