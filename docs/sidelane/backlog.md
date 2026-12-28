# Sidelane backlog

Queued laptop-free / non-GPU tasks for remote and GitHub-coordinated sidelane sessions (companion route `ag2/*`, `Sprint: companion`, `BUILD-087`).
Active status: `docs/sidelane/in-progress.md`. Recent completed changes: `docs/sidelane/done.md`. Workflow: `.claude/skills/sidelane/SKILL.md`.

## Rules
- Target queue size: at least **6** open items. Every claim PR (`PR1`) removes the claimed row to `docs/sidelane/in-progress.md` and adds **1** fresh laptop-free item here (checked against `HEAD`, active `docs/milestones/<M>.md`, `docs/status.md`, `docs/parking.md`, and `docs/sidelane/in-progress.md`).
- Keep `docs/parking.md` untouched when sourcing a candidate from it (cite it in `Source`).
- **Active parallel exclusions (do not pick or replenish):** pyramid / grid-artifact erosion fixes and river / hydrology features (parallel work in progress).
- **PR tiers:** `Tier 1` (cold zone: `crates/{app,editor}`, `xtask/`, `docs/`, `.agents/`, `.claude/`) self-merges on green CI; `Tier 2` (hot crates `core`/`generators`/`cache`/`render`/`frame`, `*.wgsl`, ADRs, schemas, looks) opens as a **Draft PR** for owner review.
- Never touch `docs/status.md`, `docs/milestones/<M>.md`, or `docs/epics/*.md` (reference epic IDs only).

## Queue (`SL-004`..`SL-011`, excluding claimed `SL-003`, `SL-008`)
| ID | Title | Tier | Primary paths | Source / Epic ref | Verification (cheapest tier) |
|---|---|---|---|---|---|
| `SL-004` | Near-limit test and `windows (WARP) A+B` shard timing audit (`BUILD-014` 16 min cap) | Tier 1 | `xtask/`, `.config/nextest.toml`, analysis doc | `docs/status.md` Tracked (`ci-stats`, near-limit 180 s kills) | Tier A `xtask` unit tests + CI duration table (`CON-31`: no weakened limits) |
| `SL-006` | Exclude post-bake authored items from `region_inputs_id` (`WDEF-019` false-stale fix) | Tier 2 (Draft) | `crates/cache/src/regions_file.rs`, `openspec/specs/world-definition/` | `docs/epics/world-authoring.md` O3, `docs/design/world-authoring.md` §3–§5 | Tier A invariance test: post-bake item edit leaves baked commit fresh |
| `SL-007` | Plumb explicit `global::landform_lattice` and `class_inputs` caches instead of static memos | Tier 2 (Draft) | `crates/generators/`, `crates/cache/` | `docs/status.md` Tracked (`CON-06`, `#1219`, ~18 call sites) | Tier A+B bit-exact parity + `repocheck::no_new_static_oncelock` |
| `SL-009` | Dynamic Lighting O2 pure-CPU pre-exposure & f16 range oracle (`LC7`: night EV100 `-11.3..+15.1`, day `+1.3..+17`) | Tier 2 (Draft) | `crates/frame/src/look/` | `docs/epics/dynamic-lighting.md` O2, `docs/design/dynamic-lighting-testability.md` LC7 | Tier A f16 normal-floor (`>= 2^-14`), monotone EV ramp, and `< 1%` step tests |
| `SL-010` | Add `EditWindow::sync_external_cover` on live `[cover.*]` reload (`SL-002` follow-up) | Tier 1 | `crates/app/src/editwin.rs`, `crates/app/src/window.rs`, `crates/app/tests/material_drag.rs` | `docs/parking.md` (`## Sidelane findings`, `SL-002` / `#2163`, epics `instancing`, `world-authoring`) | Tier A+B test: live `[cover.*]` reload syncs open editor definition before stamp publish |
| `SL-011` | Sync `openspec/specs/` repro bundle wording for `SL-005` (`WDEF-024`, `VIEW-085`, `VIEW-074`) and refresh `coverfeed.rs` comment | Tier 1 | `openspec/specs/{world-definition,viewer}/spec.md`, `crates/app/src/coverfeed.rs` | `SL-005` (`#2165`) Spec-Guardian & Verifier follow-ups (`WDEF-024`, `VIEW-085`, `VIEW-074`) | `cargo xtask check`, `cargo xtask spec-lint`, `cargo test -p planet --lib coverfeed::` |
