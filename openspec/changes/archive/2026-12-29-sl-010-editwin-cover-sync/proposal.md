## Why
- When a `world.toml` `[cover.*]` edit reloaded live (`SL-002`, `#2163`), `window::reload_world` applied the new cover table to `WorldTerrain` without syncing an open `EditRuntime` (`crates/app/src/editwin.rs`), so any subsequent stamp publish via `set_definition` overwrote the live cover table with the editor's pre-reload table (`docs/parking.md` `## Sidelane findings`, `SL-010`).

## What changes
- `crates/editor/src/commands.rs`:
  - Added `Editor::set_cover(&mut self, body: BodyId, table: CoverKindTable) -> Result<(), String>` beside `set_surface_material` and `set_relief`, preserving authored items and undo/redo history (`WDEF-024`).
- `crates/app/src/editwin.rs`:
  - Added `EditRuntime::sync_external_cover(&mut self, table: CoverKindTable) -> Result<(), String>` matching `sync_external_surface_material` / `sync_external_relief` (updates `session.editor_mut()` without forcing a tile refresh when synced, preserves pending publishes when dirty).
  - Added Tier-A unit test `sync_external_cover_updates_definition_without_republish_and_preserves_cover_across_stamp_edits`.
- `crates/app/src/window.rs`:
  - Wired `e.sync_external_cover(...)` (always ordered after `e.sync_external_surface_material(...)` when both change) across all four live `[cover.*]` reload branches in `reload_world`.

## Out of scope
- Any change to `core`, `generators`, `cache`, `render`, `frame`, shaders, goldens, `docs/status.md`, or `openspec/specs/`.

## Impact
- Specs: none (tests cite `WDEF-024`, `WDEF-022`, `CON-19`).
- Code: `crates/editor/src/commands.rs`, `crates/app/src/editwin.rs`, `crates/app/src/window.rs`.
- Goldens: none.
- Numerics: none.
