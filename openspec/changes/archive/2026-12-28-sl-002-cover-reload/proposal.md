## Why
- `worldload::classify_world_change` (`crates/app/src/worldload.rs`) compares only `base_hash`, `surface_material`, and `relief_canonical_bytes`, returning `WorldChange::Unchanged` when `[cover.<body>]` (`WDEF-024`, added in `#2144`) changes on disk (`docs/sidelane/backlog.md` `SL-002`).
- `CoverFeed::plan` already reads `def.cover(BodyId::PLANET)` dynamically and keys placement cells on `CoverKindTable::content_hash()` (`WDEF-024`), so a live `[cover.<body>]` hot-reload needs zero height-field rebuild or tile re-bake.

## What changes
- `WorldChange` and `classify_world_change` (`crates/app/src/worldload.rs`):
  - Compare `current.cover(body).words() != loaded.cover(body).words()` (an explicit barren table matches an absent table as `Unchanged`, mirroring `surface_material`).
  - Add `WorldChange::CoverChanged { surface_material_changed: bool }` and add `cover_changed: bool` to `WorldChange::ReliefChanged`.
  - Add `apply_cover_preserving_items(current, table, body)` validating `set_cover` and asserting `base_hash`/`hash` invariance.
- `WorldTerrain::set_cover_and_surface_material_only` (`crates/app/src/worldfield.rs`):
  - Parameterizes `non_surface_material_difference(..., allow_cover: bool)` so `set_surface_material_only` keeps refusing cover mutations (`SL-001` / `#2160`), while `set_cover_and_surface_material_only` allows `[cover.*]` (and `[surface_material.*]`) hot-swaps while still refusing `hash`, `base_hash`, region, and relief mutations with zero field rebuild and unchanged `geometry_epoch`.
- `window::reload_world` (`crates/app/src/window.rs`):
  - Handles `WorldChange::CoverChanged` and `ReliefChanged { cover_changed: true, .. }`, applying `[surface_material]` before `[cover]` so cross-table material references validate cleanly, and falls back to `set_cover_and_surface_material_only` if a simultaneous `[relief]` edit is refused or removed.
- Tests (`crates/app/src/worldload.rs`, `crates/app/tests/material_drag.rs`): Tier-A/B unit and integration tests covering `WDEF-024`, `WDEF-022`, `WDEF-023`, and `CON-29`.

## Out of scope
- Any change in `core`, `generators`, `cache`, `render`, `frame`, `world-def`, shaders, goldens, stage manifest, or spec requirements; no new requirement ID.

## Impact
- Specs: none (tests cite `WDEF-022`, `WDEF-023`, `WDEF-024`, `CON-29`).
- Code: `crates/app/src/{worldload,worldfield,window}.rs`, `crates/app/tests/material_drag.rs`.
- Goldens: none.
- Numerics: none.
