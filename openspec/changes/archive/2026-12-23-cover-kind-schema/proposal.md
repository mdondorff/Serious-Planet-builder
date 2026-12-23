## Why
- S-Instancing-2 row X1, schema step (lead, 2026-12-23): ADR 0147 (accepted by the owner 2026-12-23, amends ADR 0145 point 3) puts the kind table into the world definition with the distribution terms of the clustering model, and `place(cell)` evaluates them.
- ADR 0145 point 4: the kind table is world data per body and per preset; a body without one places nothing (CON-10: a schema version, a migration, a fixture).

## What changes
- `planet_world_def::cover` (WDEF-024): the kind table moves here from `planet_generators::cover::kinds` (which names it again), with the distribution terms per kind (gain, mask source, affinity ring, scale marks), the group masks, the refusals of ADR 0147, `M_tier`, the canonical words and the Earth preset (today's X2 values plus SPIKE-168's retuned terms). `WorldDefinition::{set_cover, explicit_cover, cover, cover_bodies}`; the table enters no node, definition or base hash.
- Schema version 6 (WDEF-002, WDEF-024): `[cover.<body>]` in the file, the step from 5 writes the Earth cover table into bodies whose material table names its materials, a v6 fixture, the pinned texts and versions of the older tests.
- `place(cell)` and `cover_density(d)` (GEN-240 to GEN-242): the committed blue-noise table v2 (65,536 points, FNV-1a `0xeb547811795cef16`) as the stencil with the rank-dependent border rule and the `(rank, cell id)` tie-break; the clump masks (`mask.rs`), the affinity ring and the footprint-share normaliser from the higher tiers' lattice, suppression summed over the higher tiers, the `M_tier` ceiling (candidates `M_tier` times the neutral count; keep iff `rank < S' / M_tier`), the cover marks (scale; the instance's footprint follows it), every refusal; `PLACE_VERSION` 2, implementation id `cover-place-v2`, the key words fold the stencil's hash and the border factor. `distribution_factor` and `BORDER_SPACING_FRACTION` go; `CoverDensity` gains `m_tier`.
- The app's cover feed reads the body's table through `WorldTerrain::with_cover_inputs` (the temporary Earth-only table is gone); a body without a table draws nothing.
- Measurements recorded in TEST-254: the production ensemble per kind with two and three tiers, grass over evenly spaced rocks (open, not loosened), the cost of a cell and of a cold `cover_density` with three tiers.

## Deviations from ADR 0147's spec delta
- Footprint moments are derived from the constant `footprint_m`; the border factor is a placement constant in the key words; the effective-`phi` floor of 0.05 applies to kinds with `g > 0` only (a neutral kind never reads `phi`).
- Grass over evenly spaced rocks stays outside the 0.05 bound (1.0736 in production); it is a recorded measurement, the owner's open case in ADR 0147.

## Out of scope
- Hot reload of the table (world authoring), the slope-aspect and curvature orientation, parent-offspring clusters, elongated blobs (ADR 0147 point 10), the drawn scale of the marks beyond the footprint (the feed already sizes a mesh by the footprint), a compensated border rule, the look of the result (the owner's look at the maps and flight).

## Expected golden changes:
- none: the cover pass is off by default (`--cover on`); the plan text of every recorded plan is what it was; `cargo xtask test gpu` gives no candidate.

## Impact
- Specs: world-definition (WDEF-002, WDEF-023 wording, WDEF-024), generator-pipeline (GEN-240, GEN-241, GEN-242), testing (TEST-254).
- Code: `crates/world-def/src/{cover,cover_io,lib,toml_io}.rs`, `crates/generators/src/cover/{blue,mask,kinds,mod,place}.rs` and `data/blue_table_v2.bin` (256 KB), `crates/app/src/{coverfeed,worldfield}.rs`, tests and fixtures.
- Numerics: new f64 code with `libm`, integer hashes only, no new transcendental outside `libm`; reviewed for CON-14 and CON-30.
