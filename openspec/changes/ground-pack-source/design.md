## Decisions
- The source (owner, 2026-12-11, via the lead): the CLI option `--ground-pack DIR` alone.
  - Not a look key: the look names sets (LOOK-016), the pack is an asset location on one machine; a look or repro file stays portable.
  - Not an environment variable: CON-04's inputs are the command line and the files it names.
- The renderer takes `Option<GroundPack>` at creation (`TerrainRenderer::with_pools_and_ground`); the existing constructors pass none. The pack is fixed for the renderer's life, so the pipelines' choice (`material && pack`) never changes under a frame.
- An explicit folder that fails to load refuses the run (the user asked for it); no silent fallback.
- Default: none, until D2 switches the material on.
- Every renderer that draws the lit plan binds the pack, the `perf stream` lit scenes included; the unlit debug paths (edit and envelope perf, the pipelined script) bind none and say so in REND-091.
- The pack is loaded twice per run: once in `run()` to refuse a bad folder before any device opens, once at the renderer's site. Kept: a few tens of MB at start; a manifest-only check waits for a measurement that shows a cost (spec-guardian note, 2026-12-11).

## The owner's direction after D2 (not built here)
- Once D2 switches the material on, the default pack is discovered under `SeriousPlanetData/library/packs/`.
- `--ground-pack DIR` overrides the discovered one.
- With no pack found, the run falls back gracefully: REND-091 off, today's ground detail, a one-line notice.

## Order of work
1. Tier-A test of the option (parse, refusal); the renderer constructor with the pack.
2. The app's sites take the option; `env_pack` and the variable removed.
3. TEST-232's bench test passes the option; prepush.
