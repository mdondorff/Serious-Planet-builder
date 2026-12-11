# ADR 0142: The shader statistics toolchain
Status: proposed (crusader, 2026-12-11, the lead's order for S-GroundTex-5 S4; the owner's WGSL toolchain note as input)

## Context
- The ground shading cost (E1, E4) is judged by REND-077 timing alone; nothing says why a change costs what it costs (register pressure, local memory).
- Register counts depend on two compilers (naga to SPIR-V, the driver to its ISA) and on wgpu's options (bounds checks, loop bounding); reading WGSL cannot predict them.
- `VK_KHR_pipeline_executable_properties` reports per-stage statistics: NVIDIA reports registers, local memory, stack and binary size, and no instruction count (probe 2026-12-11; details in BUILD-093).
- ADR 0004 (BUILD-001) lets only render list a graphics-API crate (ash, naga among them); ADR 0005 keeps xtask small.
- The note's other vendors' tools (AMD RGA, Apple's Metal tools) need hardware this project does not use.

## Decision
1. The tool (BUILD-093) compiles WGSL with naga to SPIR-V with wgpu-hal's Vulkan options and asks the Vulkan driver for each stage's statistics; it draws and times nothing.
2. It is the `planet-render` example `shader_stats`, with `ash` and `naga` (the versions wgpu locks) as render dev-dependencies; `cargo xtask shader-stats` runs it. ADR 0004 and ADR 0005 stay as they are (the lead, 2026-12-11).
3. The renderer writes its composed terrain WGSL only when asked by `--shader-dump DIR` on the command line, never from the environment.
4. The counts are evidence for a change, not a gate: REND-077 timing stays the verdict, and machine counts appear in specs only as examples.
5. Out of scope: AMD RGA, Apple tools, and GUI captures. `f16` and subgroups come only by their own ADR (adapter support, CON-14 parity).

## Consequences
- The first run builds the example in release (naga and ash are already built for wgpu; no new crates in the lock); xtask itself gains no dependency.
- A naga or wgpu upgrade must update the tool's options in the same change (TEST-236 pins them against wgpu-hal's).
- Another vendor's driver may name its statistics differently; the table shows NVIDIA's names, `--raw` prints every statistic.
- The shader-cost skill (`.claude/skills/shader-cost/`) runs the loop: measure, one change, re-measure, parity, then timing in a lead's window.

## Licences of adopted code or techniques
- `ash` 0.38.0: MIT OR Apache-2.0; `naga` 30.0.1: MIT OR Apache-2.0; both already pass `cargo deny` through wgpu.
