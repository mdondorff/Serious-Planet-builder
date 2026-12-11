## Why
- E3's task 4.3 (spec-guardian, 2026-12-10): the product renderer reads `PLANET_GROUND_PACK` from the environment, outside CON-04's inputs.
- The lead, with the owner's approval (2026-12-11, #244): name the pack with a CLI option, with no look key, so repro and look files stay portable.

## What changes
- `--ground-pack DIR` on `planet editor`, the viewer, `planet test-render` and `cargo xtask perf`: the app loads the pack (REND-090) and passes it to the terrain renderer at creation.
- `PLANET_GROUND_PACK` is removed; without the option no pack is bound (REND-091 off), until D2.
- An option naming a folder that holds no loadable pack refuses the run, naming the folder and the cause.
- REND-091 (MODIFIED): the pack's source.

## Impact
- `crates/render`: `TerrainRenderer` takes the pack at creation (`groundpack::env_pack` removed).
- `crates/app`: the option, its parsing and the renderer sites (editor, viewer, test-render, stills, perf scenes).
- Tests: TEST-232's tier-C bench draws with the option; a tier-A test of the option's parsing and refusal.
- `.config/nextest.toml` (the lead, 2026-12-11): TEST-232's tier-C bench runs one at a time (`warp-heavy`) with a 450 s limit: 80 s alone, cut off at 300 s under a full parallel tier C.
- No golden moves: without the option nothing is bound, as today without the variable.

Expected golden changes: none.

## The owner's direction after D2 (not built here; owner, 2026-12-11, via the lead)
- Once D2 switches the material on, the default pack is discovered under `SeriousPlanetData/library/packs/`.
- `--ground-pack DIR` overrides the discovered one.
- With no pack found, the run falls back gracefully: REND-091 off, today's ground detail, a one-line notice.
