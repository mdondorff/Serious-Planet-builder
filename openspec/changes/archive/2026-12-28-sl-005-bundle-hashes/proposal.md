## Why
- `TerrainBundle` (`crates/frame/src/terrain_text.rs`) and `ReproBundle` (`crates/frame/src/repro.rs`) record `definition_hash` and `material_hash`, but omit the cover kind table hash (`WDEF-024`, `ADR 0145` point 7(a), `CON-19`, `docs/status.md` Tracked) and omit a compact short build hash (`< 16` alphanumeric chars; owner 2026-12-28, `docs/sidelane/backlog.md` `SL-005`).

## What changes
- `crates/frame/src/repro.rs` (`ReproBundle`, format version `2 -> 3`):
  - Adds `is_valid_short_build_hash(s: &str) -> bool` (`1..16` ASCII alphanumeric chars).
  - Adds `cover_hash: Option<u64>` (`cover_hash <16-hex>`) and `build_hash: Option<String>` (`build_hash <short-alnum>`), accepted on format `>= 3` (`None` on v1/v2; refused on older headers or invalid `build_hash`).
- `crates/frame/src/terrain_text.rs` (`TerrainBundle`, format version `3 -> 4`):
  - Adds `cover_hash: Option<u64>` and `build_hash: Option<String>`, accepted on format `>= 4` (`None` on v1..v3; refused on older headers or invalid `build_hash`).
- `crates/app/src/buildinfo.rs`:
  - Adds `short_hash_of(commit: &str) -> String` and `short_hash() -> String` producing `12`-char hex prefix when clean, `13`-char `<12-hex>d` when dirty, or `"unknown"` (always `< 16` ASCII alphanumeric chars).
- `crates/app/src/{window,skeleton}.rs`:
  - Populates `cover_hash: Some(def.cover(BodyId::PLANET).content_hash())` and `build_hash: Some(buildinfo::short_hash())` on emitted `TerrainBundle` and `ReproBundle`.
- `crates/editor/src/repro_shelf.rs`:
  - Accepts any `planet-repro <v>` header by delegating version validation to `ReproBundle::from_text` (matching `planet-terrain-repro `).
- Tests (`crates/frame/tests/{plan,terrain}.rs`, `crates/app/src/buildinfo.rs`, `crates/editor/tests/bookmarks_and_repros.rs`, `crates/app/tests/{flight_replay,gpu_skeleton,gpu_world_field}.rs`): Tier-A round-trip, short-hash format/refusal, and backward-compatibility coverage.

## Out of scope
- Any change to `core`, `generators`, `cache`, `render`, shaders, goldens, stage manifest, or `docs/status.md`; no new requirement ID.
- Tier-2 Draft PR (`crates/frame` hot crate): held as Draft for owner review.

## Impact
- Specs: none (tests cite `WDEF-024`, `VIEW-085`, `TEST-008`, `CON-19`).
- Code: `crates/frame/`, `crates/editor/`, `crates/app/`.
- Goldens: none.
- Numerics: none.
