## Why
- S-Instancing-2 row X1 (lead, 2026-12-22): the cover placement field in production, for rocks and ground cover, per ADR 0145 (accepted, owner 2026-12-22, slope option (d)).
- The X2 spike (`spike/instancing-patch` 848076396) lived in `crates/editor` with closures for every read; placement is a CPU field (CON-28), so it belongs in `generators`.

## What changes
- `crates/generators/src/cover/`: `kinds.rs` (the in-memory kind table: classes, tiers, kinds, validation, hash; no schema step, no TOML) and `place.rs` (`place(cell)`, `cover_density(d)`, the stencil, the shared-border lattice, point-evaluated class rank, the cell-edge rule, `CoverInputs` with the production `Gen221Inputs`).
- Class rank rock > shrub > ground cover (a coarser sub-tier above a finer), footprint suppression by point evaluation; per-stencil `max(S_tier, 1)`; equal-area candidate count; the cell-edge rule (a neighbour's stencil only).
- The slope (ADR 0145 point 5, option (d), owner 2026-12-22): the suitability keeps GEN-221's slope through `CoverInputs::slope_cos` (default `surface_material::slope_cos_at`, the helper `driver_vector` now shares); the candidate cutoff is physical: the slope of the authoritative height over `CUTOFF_BASELINE_M` (1.5 m) at the candidate's direction against the kind's `slope_max_k`; `cover_density(d)` applies the same test.
- `material_agreement`: a diagnostic of instances on an incompatible drawn material, per class and range bin (never a gate).
- The distribution hook is `distribution_factor`, exactly 1.
- Specs: GEN-240 (kind table, suitability), GEN-241 (`place`), GEN-242 (`cover_density`, the one slope read), TEST-254 (oracles, census, timing). Active: ADR 0145 is accepted.

## Out of scope
- Clustering and marks (P2); the WorldDefinition schema step (waits on D2); draw, residency, the runtime cell cache and the far tint (X2); trees; shrubs beyond the table's class.

## Expected golden changes:
- none: no render, shader or golden-producing crate changes.

## Impact
- Specs: generator-pipeline (GEN-240 to GEN-242 added), testing (TEST-254 added).
- Code: `crates/generators/src/{cover/,surface_material.rs,lib.rs}` (`driver_vector` is refactored to share `lattice_slope_cos`, same bits), `crates/generators/tests/{cover_place,it}.rs`.
- Numerics: new f64 code in generators (CON-14, CON-30); the reviewer's findings are in the PR.
