## Why
- SPIKE-167's look comparisons drew every variant over the owner's ground pack through a throwaway option; the real tool had none (S-Instancing-1 side track S4, owner 2026-12-22).

## What changes
- `cargo xtask look-compare --ground-pack DIR`: every variant's stills bind that pack (`test-render --ground-pack DIR`); `variants.txt` records it and `index.md` names it, or `none`.

## Out of scope
- Any stage version, golden or `docs/tools/stages/manifest.txt`; the engine.

## Impact
- Specs: build-tooling (BUILD-085 modified); testing (TEST-175 coverage line).
- Code: `xtask/src/{lookcompare,main}.rs`, `crates/cache/src/look_compare.rs`, `crates/cache/examples/look_compare.rs`.
- Numerics: none.
