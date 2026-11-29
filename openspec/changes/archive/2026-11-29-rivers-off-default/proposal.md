## Why
ADR 0132 (accepted, owner 2026-11-29) makes B's rivers off by default: the two-grid limits are structural, and the owner's E3 look (2026-11-29) keeps the base with rivers off and lakes on. D2 (promote) decides E4: the default flips; `--rivers on` stays compiled and tested (ADR 0129 point 3). The base is unchanged: no `CLASS_SOURCE_VERSION` or `EROSION_VERSION` bump, no pin change.

## What Changes
- `RIVERS_DEFAULT` (`crates/cache/src/regions_file.rs`) becomes false: `bake-region`, `bake_entry`, the editor's `--rivers` and `WorldArgs` take rivers off when no mode is named. A regions file has no `rivers` key, so its boxes take the default.
- The open line (`BakeArgs::open_command`, the editor's per-box Open) names `--rivers on` and no other mode.
- GEN-193 (the default), TEST-169 (its tests); GEN-177, BUILD-078, VIEW-079 and TEST-168 say off where they said on.

## Identity (`region_inputs_id`)
- `region_inputs_id` does not change: the rivers flag is in the spec's `effective_inputs_id`, not in it.
- A bake that names no mode now has the `norivers` word in its effective identity. Commits baked before with no mode (rivers on) read `stale` for a command that names none, and are `ready` under `--rivers on`. Commits baked with `--rivers off` (the E3 benches) stay `ready`. No commit is written to or deleted (owner, 2026-11-05).

## Impact
- Specs: GEN-193 and TEST-169 (new), GEN-177, BUILD-078, VIEW-079, TEST-168 (modified).
- Code: `crates/cache/src/regions_file.rs` (one constant and its comment); tests in `crates/cache/tests/regions_file.rs`, `crates/app/src/lib.rs`, `crates/app/src/regionedit.rs`.
- No change in `crates/generators`, the shaders, the stores' formats or any pin; the G-RT fixture (`examples/bake_region.rs`, `region_bake.rs` fixtures) names `rivers: true` and is untouched.
