## Why
- `SL-005` (`#2165`, merged `bc41efd`) bumped `TerrainBundle` to format 4 and `ReproBundle` to format 3 to carry `cover_hash` (`WDEF-024`, `ADR 0145` point 7) and compact alphanumeric `build_hash` (`< 16` ASCII alphanumeric chars, `VIEW-085`, `CON-19`), and updated `repro_shelf.rs` to dispatch any `planet-repro ` header. Spec-Guardian and Verifier noted two non-blocking wording follow-ups (`SL-011`).

## What changes
- `openspec/specs/world-definition/spec.md`:
  - Clarified `WDEF-022` Detail (`format 3+` / `format 2+`).
  - Documented `cover_hash` bundle recording, older-format `None` loading, and older-header refusal in `WDEF-024` Detail and `Scenario: Bundles` (`ADR 0145` point 7, `SL-005` `#2165`).
- `openspec/specs/viewer/spec.md`:
  - Updated `VIEW-074` supported bundle headers to `planet-terrain-repro` `v1..v4` and `planet-repro` `v1..v3`.
  - Documented `build_hash` (`< 16` ASCII alphanumeric chars, `buildinfo::short_hash`) on format 4 `TerrainBundle` / format 3 `ReproBundle` in `VIEW-085` Detail.
- `crates/app/src/coverfeed.rs`:
  - Refreshed the stale comment at line 481 (`cover_hash: None` in the synthetic test bundle).

## Out of scope
- Any behavioural code change, schema bump, golden change, or new requirement ID.

## Impact
- Specs: `openspec/specs/world-definition/spec.md` (`WDEF-022`, `WDEF-024`), `openspec/specs/viewer/spec.md` (`VIEW-074`, `VIEW-085`).
- Code: comment-only update in `crates/app/src/coverfeed.rs`.
- Goldens: none.
- Numerics: none.
