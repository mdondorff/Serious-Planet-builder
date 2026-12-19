## ADDED Requirements

### Requirement: LOD-015 Band-limited morph target and level-edge continuity
A compact tile (`GEN-025`, `MESH_VERSION = 13`) SHALL store its parent band's quantized heights (`parent_heights`) for its `(cells / 2 + 1)^2` even vertices beside `parent_words`. At morph factor 1 (including stitched level edges), even vertices SHALL morph to their `parent_heights` position and height and odd vertices to the midpoints of their adjacent even `parent_heights` vertices, so a fully morphed tile draws its parent tile's surface with no step across `L`/`L + 1` edges and equal shared vertices across tile and cube-face edges.

Verify: A, C
Status: planned
Source: ADR 0144 point 8 (accepted, owner 2026-12-17), S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), GEN-025, GEN-236, LOD-004, LOD-008, REND-078, TEST-247
Detail:
- `h_origin` and `CompactTile::origin` stay the unfiltered `HeightField::height(centre)` (`LOD-009`), matching `TerrainPlan`'s node origins bit for bit so tile-local offsets align across `L`/`L + 1` and same-level edges;
- `CompactTile::shade_vertex` (CPU mirror) and `COMPACT_VERTEX` (`crates/render/src/compact.rs`) both compute `coarse` from `parent_rel_height(i, j)` at `PARENT_HEIGHT_WORD`;
- `parent_words` (parent normals at morph 1) are computed from the parent-band (`2 s`) heights of the parent quadrant and its 1-cell border ring;
- on non-band-limited fields, render-floor tiles (`L == COMPACT_MIN_LEVEL`) and fine levels where own equals parent, `parent_heights` equals the even `texels` height step counts bit for bit.

#### Scenario: Full morph matches parent surface and shared edges agree
- **WHEN** a child tile at level `L + 1` is evaluated at morph factor 1 against its parent tile at level `L`, and two sibling or cross-face tiles of level `L` share a border vertex
- **THEN** child even vertices match the parent tile's vertices within quantisation error plus biquadratic base model error (`GEN-019`), child odd vertices lie on the parent tile's edges, and shared same-level border vertices have bit-identical heights and normals

### Requirement: LOD-016 Presentation versus field split and LOD-012 preservation
Filtered tile vertex heights SHALL be presentation only (ADR 0144 point 8, CON-07): picking, camera clearance and pose, collision, placement, anchors, ruler profiles and horizon bakes SHALL read `HeightField::height(dir)`, never tile vertex heights. A tier-A test SHALL fail if any CPU production module outside the audited presentation, cache and debug allowlist reads `CompactTile` or `TileData` vertex heights. With local-relief recipes enabled, `LOD-012` selection over nested bounds SHALL produce zero held-back regressions against `main`.

Verify: A
Status: planned
Source: ADR 0144 point 8, owner D1 decision (2026-12-17), `sprints/S-Erosion-10/cpu-callers.md`, S-Erosion-10 E2, CON-07, LOD-012, TEST-247
Detail:
- audited allowlist of modules permitted to read tile vertex heights (`cpu-callers.md`): `crates/generators/src/{height,compact,mesh,dump,manifest}.rs`, `crates/cache/src/{codec,tiles,meshpack}.rs`, `crates/frame/src/one_material.rs`, `crates/render/src/{exec,reference,terrain}.rs`, `crates/app/src/{worldfield,skeleton,globalperf,matplan,materialbench}.rs`;
- `LOD-012` held-back check: run standard-view and low-altitude selections with recipes on and assert zero held-back tile regressions against `main` (if wide `GEN-203` per-cap bounds cause regressions, tighten the per-cap bound before tuning).

#### Scenario: CPU field systems never read tile vertices
- **WHEN** the tier-A CPU-caller guard recursively scans `crates/*/src/**/*.rs` for `CompactTile` and `TileData` height reads outside the allowlist, and `LOD-012` selection runs with recipes enabled
- **THEN** zero unauthorized callers exist (an injected read in `crates/frame/src/pick.rs` fails the guard), and held-back tiles show zero regressions against `main`
