## 1. Probe (step 0)
- [x] 1.1 NVIDIA 621.01 reports Register Count, Local Memory Size (lower 32 bits), Stack Size and Binary Size per stage; no instruction count, no ISA (probe outside the repo, 2026-12-11)

## 2. The command (BUILD-093)
- [x] 2.1 `xtask/src/shaderstats.rs`: wgpu-hal 30's SPIR-V options, reflection (layout, vertex inputs, targets), pipelines per entry point, statistics, table with changes
- [x] 2.2 `--shader-dump DIR` on test-render and editor; `crates/render/src/shaderdump.rs`; the three terrain module sites
- [x] 2.3 ADR 0142 (proposed), the ADR index

## 3. Tests (TEST-236)
- [x] 3.1 tier A: options, layout, inputs and targets, pairing and refusals, decode and table, arguments, the dump
- [x] 3.2 the ignored real-driver test on Rasierklinge

## 4. The skill
- [x] 4.1 `.claude/skills/shader-cost/SKILL.md`

## 5. First run
- [ ] 5.1 main's ground fragment (E1) against E4 and the cut (spike/look-layers with the dump cherry-picked); the table into the E4 record draft

## 6. Gate
- [ ] 6.1 numerics-reviewer (none: no WGSL change), spec-guardian on ADR 0142, verifier, prepush, PR, archive
