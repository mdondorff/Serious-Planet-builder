# Sidelane done (recent changes)

Completed sidelane tasks, newest first, recording the merged PR number, merge commit SHA, and any routed follow-ups. Other sessions (lead, lanes, companions) read this file to see recent sidelane landings.
Active status: `docs/sidelane/in-progress.md`. Queue: `docs/sidelane/backlog.md`. Workflow: `.claude/skills/sidelane/SKILL.md`.

## Completed
| Date | ID | Title | Tier | Work PR | Merge SHA | Summary / Follow-ups |
|---|---|---|---|---|---|---|
| 2026-12-28 | `SL-002` | Classify `[cover.*]` edits in `worldload::classify_world_change` (`WDEF-024` hot-reload parity) | Tier 1 | `#2163` | `ab1e580` | Added `WorldChange::CoverChanged`, `ReliefChanged { cover_changed }`, `apply_cover_preserving_items`, `WorldTerrain::set_cover_and_surface_material_only`, and live zero-rebake `[cover]` reload in `window::reload_world` with Tier-A/B tests; verifier follow-up (`EditWindow` cover sync on live reload) routed to `docs/parking.md` under `## Sidelane findings`. |
| 2026-12-27 | `SL-001` | Tighten `WorldTerrain::set_surface_material_only` guard (`S-Instancing-3` side track `S1`: regions, relief, cover) | Tier 1 | `#2160` | `1815dd3` | Guarded region `surface_type`/mode-0 `points_bits` (`WDEF-012`/`022`), relief (`WDEF-023`), and cover (`WDEF-024`) with Tier-B tests; follow-up `[cover.*]` hot-reload queued as `SL-002`. |
