---
name: challenge-adr
description: Adversarially review a proposed ADR, its OpenSpec spec deltas, and its accompanying code before owner review or outside review. Use automatically on every new or amended ADR before asking the owner to accept it.
---
Stress-test a proposed ADR (and any paired OpenSpec deltas / PR diff) across six falsification axes before it reaches the owner. Output is falsifiable review input for the lead and author to verify — not settled truth.

## Step 1: Load Live Context (Never Guess)
Read directly from the target branch / PR diff and `origin/main`:
1. `docs/constitution.md` (`CON-01`..`CON-31`), `docs/adr/0055-documentation-model.md`, `docs/adr/0078-maintenance-of-accepted-adrs.md`, `docs/adr/0108-earth-is-the-default-preset.md`, `.claude/skills/adr/SKILL.md`, `.claude/agents/spec-guardian.md`, and `.claude/agents/numerics-reviewer.md`.
2. `docs/domain.md` (active vs. retiring terms) and `docs/adr/README.md`.
3. The target ADR in `docs/adr/NNNN-*.md` plus every ADR it amends, extends, or supersedes.
4. All touched `openspec/specs/<subsystem>/spec.md` requirements (and spec deltas) plus cited `spikes/` or `docs/learnings.md` entries.
5. The accompanying Rust/WGSL diff in `crates/` (if paired with a code PR) to verify prose claims against actual types, bounds, cache keys, and shaders.

## Step 2: Stress-Test Across Six Falsification Axes

1. **Numerics, Precision & Determinism (`CON-11`..`CON-14`, `ADR 0108`)**
   - `f32` holding planet-radius magnitudes on CPU or in shaders, or missing camera-relative / tile-local conversion (`CON-11`).
   - Platform transcendentals (`f64::sin`, `exp`, `powf`) instead of `libm` in generator code, or thread-count-dependent reductions (`CON-14`).
   - Hardcoded Earth literals (elevations, wavelengths, heights, `0.0 m` sea checks) not parameterized through world-definition / preset values (`ADR 0108`).
   - Disagreement between stored precision (`f16`/`f32`) and threshold/branch precision (`f64`), or nonlinear averaging bias.

2. **Spatial Boundaries, Halos & Bounds (`CON-07`, `CON-08`, `LOD-008`, `LOD-012`)**
   - Cube-face edges and corners: 3D unit-sphere direction / integer cube walking vs. face UVs; pole/asymptote behavior on small synthetic faces.
   - Halo reach vs. non-local stencils (`CON-30` partition invariance) and `heights_batch` gathered-footprint assumptions.
   - Monotone nested min/max bounds (`LOD-008`, `LOD-012`): can runtime interpolation/blending overshoot or stall CDLOD refinement (`ADR 0074`)?

3. **Cache Keys, Purity & Schema Stability (`CON-05`, `CON-06`, `CON-29`)**
   - Every parameter, version constant, mask identity, and `implementation_id` included canonically (and commutatively) in cache keys; no silent default `0` trait identities.
   - No static/global memoization breaking purity across definitions or presets (`CON-06`).
   - No live-edit feedback loops moving heights outside an edit's footprint (`CON-29`).

4. **Memory, Compute & Streaming Budgets (`CON-20`..`CON-22`)**
   - Peak RAM against `CON-21` (`8 GB` viewer/editor) and bake caps (`12 GB` planet bake).
   - Cold-block or per-vertex decode cost regressions; missing fast-path certificates on dry/flat ground.

5. **Multi-ADR Chain, ADR-vs-Spec Boundary & Amendment Risk (`CON-23`, `ADR 0055`, `ADR 0078`)**
   - **Over-specification / amendment-churn risk (`ADR 0055` points 1–3):** Flag volatile spec/PR details placed inside an immutable ADR — current version numbers, exact kernel weights, transition widths, anchoring/pinning mechanics, Rust symbol names, or transient sprint exit IDs (`E1`/`E2`, owner rule 2026-11-28). Every normative value belongs in `openspec/specs/`, not the ADR.
   - Amended/superseded ADR `Status:` line updated (`point N amended by NNNN` / `superseded by NNNN`) + `Maintained:` trace line (`ADR 0078`) + `docs/adr/README.md` row + `docs/domain.md` terms + `docs/log.d/` fragment.
   - Contradictions between untouched Detail/Scenario blocks of existing specs and the new ADR/spec delta.

6. **Reversibility & Cheapest Falsification Test (`CON-17`)**
   - Cost to unwind if the decision fails at a later gate (crates, stores, goldens).
   - Cheapest Tier-A test or small probe that falsifies each finding before merge.

## Step 3: Output Format (Strict ADR 0055 Style)
Write the review to the PR comment / `C:/DEV/SeriousPlanetData/lanes/digest/review/<YYYY-MM-DD>-challenge-adr-NNNN.md` (or inline when invoked interactively). Clearly separate **ADR edits** from **spec / code PR edits**:

```markdown
# Adversarial Review: ADR NNNN — <Title>
Date: <YYYY-MM-DD>
Target: <branch/PR, ADR path, touched specs and crates>
Verdict: sound | revise before accepting | spike required before accepting

## Summary Table
| # | Severity | Scope | Axis | Rule / Spec | Finding (one line) | Reversibility |
|---|---|---|---|---|---|---|
| F1 | BLOCKER / HIGH / MEDIUM / NIT | ADR / Spec / Code | ... | CON-xx / ADR xxxx / GEN-xxx | ... | high / medium / low |

## Verified Sound
- <key invariants checked and confirmed sound>

## Findings
### F1. <Short declarative title>
- **Claim under test:** <exact ADR point or file:line>
- **Failure scenario:** <concrete inputs -> broken invariant>
- **Cheapest falsification test:** <Tier-A test or probe>
- **Recommended change:** <exact adjustment, stating whether in ADR or spec/code>

## Cross-ADR & Spec Sync Checks
- <amended ADR Status:/Maintained: lines, README.md, domain.md, contradicting spec scenarios>
```

Target: $ARGUMENTS
