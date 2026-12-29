# Sidelane backlog

Queued laptop-free / non-GPU tasks for remote and GitHub-coordinated sidelane sessions (companion route `ag2/*`, `Sprint: companion`, `BUILD-087`).
Active status: `docs/sidelane/in-progress.md`. Recent completed changes: `docs/sidelane/done.md`. Workflow: `.claude/skills/sidelane/SKILL.md`.

## Rules
- Target queue size: at least **6** open items. Every claim PR (`PR1`) removes the claimed row to `docs/sidelane/in-progress.md` and adds **1** fresh laptop-free item here (checked against `HEAD`, active `docs/milestones/<M>.md`, `docs/status.md`, `docs/parking.md`, and `docs/sidelane/in-progress.md`).
- Keep `docs/parking.md` untouched when sourcing a candidate from it (cite it in `Source`).
- **Active parallel exclusions (do not pick or replenish):** pyramid / grid-artifact erosion fixes and river / hydrology features (parallel work in progress).
- **PR tiers:** `Tier 1` (cold zone: `crates/{app,editor}`, `xtask/`, `docs/`, `.agents/`, `.claude/`) self-merges on green CI; `Tier 2` (hot crates `core`/`generators`/`cache`/`render`/`frame`, `*.wgsl`, ADRs, schemas, looks) opens as a **Draft PR** for owner review.
- Never touch `docs/status.md`, `docs/milestones/<M>.md`, or `docs/epics/*.md` (reference epic IDs only).

## Queue (`SL-004`..`SL-013`, excluding claimed `SL-010`, `SL-011`)
| ID | Title | Tier | Primary paths | Source / Epic ref | Verification (cheapest tier) |
|---|---|---|---|---|---|
| `SL-004` | Near-limit test and `windows (WARP) A+B` shard timing audit (`BUILD-014` 16 min cap) | Tier 1 | `xtask/`, `.config/nextest.toml`, analysis doc | `docs/status.md` Tracked (`ci-stats`, near-limit 180 s kills) | Tier A `xtask` unit tests + CI duration table (`CON-31`: no weakened limits) |
| `SL-006` | Exclude post-bake authored items from `region_inputs_id` (`WDEF-019` false-stale fix) | Tier 2 (Draft) | `crates/cache/src/regions_file.rs`, `openspec/specs/world-definition/` | `docs/epics/world-authoring.md` O3, `docs/design/world-authoring.md` §3–§5 | Tier A invariance test: post-bake item edit leaves baked commit fresh |
| `SL-007` | Plumb explicit `global::landform_lattice` and `class_inputs` caches instead of static memos | Tier 2 (Draft) | `crates/generators/`, `crates/cache/` | `docs/status.md` Tracked (`CON-06`, `#1219`, ~18 call sites) | Tier A+B bit-exact parity + `repocheck::no_new_static_oncelock` |
| `SL-009` | Dynamic Lighting O2 pure-CPU pre-exposure & f16 range oracle (`LC7`: night EV100 `-11.3..+15.1`, day `+1.3..+17`) | Tier 2 (Draft) | `crates/frame/src/look/` | `docs/epics/dynamic-lighting.md` O2, `docs/design/dynamic-lighting-testability.md` LC7 | Tier A f16 normal-floor (`>= 2^-14`), monotone EV ramp, and `< 1%` step tests |
| `SL-012` | Surface `material_hash`, `cover_hash`, and short `build_hash` in `planet_editor::ReproEntry` (`VIEW-074`) | Tier 1 | `crates/editor/src/repro_shelf.rs`, `crates/editor/tests/bookmarks_and_repros.rs`, `crates/app/src/panels.rs` | `SL-005` (`#2165`), `VIEW-074`, `WDEF-022`, `WDEF-024`, `CON-19` | Tier A `bookmarks_and_repros` tests for v4 `TerrainBundle` / v3 `ReproBundle` metadata & older-format `None` |
| `SL-013` | Add Tier-A `docs/adr/README.md` inventory & status-prefix check in `xtask::repocheck` (`CON-23`, `SL-003` guard) | Tier 1 | `xtask/src/repocheck.rs` | `SL-003` (`#2170`, `#2172`), `CON-23`, `ADR 0078` | Tier A `cargo test -p xtask repocheck::` passing on `HEAD` and failing on synthetic drift |
