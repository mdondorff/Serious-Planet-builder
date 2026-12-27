## Why
- `WorldTerrain::set_surface_material_only` (#2127, WDEF-022) guards only `hash()` and `base_hash()`, assuming callers change nothing outside those two hashes (`docs/milestones/S-Instancing-3.md` side track `S1`, spec-guardian on #2127).
- Four non-surface-material fields sit outside `hash()` and `base_hash()`: a region's surface type (`Stamp::content_hash`, WDEF-012/WDEF-022), a mode-0 region's polygon points (`Stamp::content_hash`, WDEF-012/WDEF-022), every body's relief table (`WDEF-023`), and every body's cover kind table (`WDEF-024`, added in #2144).
- Accepting a swap that mutates any of those fields keeps stale `MaterialRules` tile caches, stale height fields or stale cover keys without moving `geometry_epoch` (CON-29).

## What changes
- `WorldTerrain::set_surface_material_only(def)` (`crates/app/src/worldfield.rs`): in addition to `base_hash()` and `hash()`, verifies that:
  - every body's `regions(body)` matches bit-for-bit (`ItemId`, layer, priority, and `Stamp` including region `surface_type` and mode-0 `points_bits`);
  - every body's relief table matches canonically (`relief_bodies` and `relief_canonical_bytes`, with zero-allocation `PartialEq` fast path);
  - every body's explicit cover kind table matches canonically (`cover_bodies` and `CoverKindTable::words`, with zero-allocation `PartialEq` fast path).
- Any mismatch returns an actionable `Err` naming the differing body and subsystem and leaves the live definition and `geometry_epoch` untouched.
- Tests (`crates/app/tests/material_drag.rs`): prove refusal with equal `hash()` and `base_hash()` for mode-0 region surface type, mode-0 region points, mode-2 region surface type, relief table add/edit/remove, and cover kind table add/edit/remove, plus acceptance of a pure surface-material swap when regions, relief and cover tables are present.

## Out of scope
- Any change in `core`, `generators`, `cache`, `render`, `frame`, `world-def`, shaders, goldens, stage manifest, sprint/status docs or spec requirements; no new requirement ID.

## Impact
- Specs: none (tests cite WDEF-012, WDEF-022, WDEF-023, WDEF-024, CON-29).
- Code: `crates/app/src/worldfield.rs`, `crates/app/tests/material_drag.rs`.
- Goldens: none.
- Numerics: none.
