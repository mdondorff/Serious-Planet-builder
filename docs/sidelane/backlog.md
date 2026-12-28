# Sidelane backlog

Queued laptop-free / non-GPU tasks for remote and GitHub-coordinated sidelane sessions (companion route `ag2/*`, `Sprint: companion`, `BUILD-087`).
Active status: `docs/sidelane/in-progress.md`. Recent completed changes: `docs/sidelane/done.md`. Workflow: `.claude/skills/sidelane/SKILL.md`.

## Rules
- Target queue size: at least **6** open items. Every claim PR (`PR1`) removes the claimed row to `docs/sidelane/in-progress.md` and adds **1** fresh laptop-free item here (checked against `HEAD`, active `docs/milestones/<M>.md`, `docs/status.md`, `docs/parking.md`, and `docs/sidelane/in-progress.md`).
- Keep `docs/parking.md` untouched when sourcing a candidate from it (cite it in `Source`).
- **Active parallel exclusions (do not pick or replenish):** pyramid / grid-artifact erosion fixes and river / hydrology features (parallel work in progress).
- **PR tiers:** `Tier 1` (cold zone: `crates/{app,editor}`, `xtask/`, `docs/`, `.agents/`, `.claude/`) self-merges on green CI; `Tier 2` (hot crates `core`/`generators`/`cache`/`render`/`frame`, `*.wgsl`, ADRs, schemas, looks) opens as a **Draft PR** for owner review.
- Never touch `docs/status.md`, `docs/milestones/<M>.md`, or `docs/epics/*.md` (reference epic IDs only).

## Queue (`SL-003`..`SL-008`)
| ID | Title | Tier | Primary paths | Source / Epic ref | Verification (cheapest tier) |
|---|---|---|---|---|---|
| `SL-003` | ADR `0001..0134` `README.md` status/amendment sync and M4 moved-link fixes (`0031`, `0033`; no erosion/hydrology overlap) | Tier 1 | `docs/adr/README.md`, `docs/adr/003{1,3}-*.md` | `docs/design/adr-a3-earth-audit.md` §2.1–§2.2 (`CON-23`, `ADR 0078`) | `cargo xtask spec-lint`, `cargo test -p xtask repocheck::` (docs-only) |
| `SL-004` | Near-limit test and `windows (WARP) A+B` shard timing audit (`BUILD-014` 16 min cap) | Tier 1 | `xtask/`, `.config/nextest.toml`, analysis doc | `docs/status.md` Tracked (`ci-stats`, near-limit 180 s kills) | Tier A `xtask` unit tests + CI duration table (`CON-31`: no weakened limits) |
| `SL-005` | Add `cover_hash` and short `build_hash` (`< 16` alphanumeric chars) to `TerrainBundle` and `ReproBundle` | Tier 2 (Draft) | `crates/frame/src/{terrain_text,repro}.rs`, `crates/app/src/{buildinfo,window,editwin}.rs` | `docs/status.md` Tracked (`CON-19`, `ADR 0145` point 7, `instancing O1`) + owner 2026-12-28 | Tier A bundle round-trip, short-hash format, and legacy backward-compat tests (`WDEF-024`, `CON-19`) |
| `SL-006` | Exclude post-bake authored items from `region_inputs_id` (`WDEF-019` false-stale fix) | Tier 2 (Draft) | `crates/cache/src/regions_file.rs`, `openspec/specs/world-definition/` | `docs/epics/world-authoring.md` O3, `docs/design/world-authoring.md` §3–§5 | Tier A invariance test: post-bake item edit leaves baked commit fresh |
| `SL-007` | Plumb explicit `global::landform_lattice` and `class_inputs` caches instead of static memos | Tier 2 (Draft) | `crates/generators/`, `crates/cache/` | `docs/status.md` Tracked (`CON-06`, `#1219`, ~18 call sites) | Tier A+B bit-exact parity + `repocheck::no_new_static_oncelock` |
| `SL-008` | Audit `docs/parking.md` against `HEAD` for resolved/stale entries (e.g. `WDEF-021` v5 shallow-water overlap & forest rule) | Tier 1 | `docs/parking.md` | `docs/parking.md` lines 134, 147–148 vs `openspec/specs/world-definition/spec.md` `WDEF-021` v5 | `cargo xtask spec-lint`, `cargo test -p xtask repocheck::` (docs-only) |
