## Why
- S-Instancing-2 side track S2 (lead, 2026-12-23): X1's low notes: `cover_density` on an empty kind table skipped the radius and table checks and read the height before the liquid; GEN-241/242 lacked three clauses; no test shows the kind-table hash reaching a repro bundle (CON-19).

## What changes
- `cover_density` runs the radius and table checks first (an empty table included) and reads the liquid before the height.
- GEN-241/242 state: a positive finite radius is required whatever the table holds, the cap is tested on the largest cell of the level, a height that is not finite gives no instance.
- Tier-A tests cite them; a test shows the kind-table hash in the cover cell keys of a terrain repro bundle's plan.

## Out of scope
- A kind-table hash field in the bundle (the bundles' struct literals sit in the editor's files); see the PR.

## Expected golden changes:
- none.

## Impact
- Specs: generator-pipeline (GEN-241, GEN-242). Code: `crates/generators/src/cover/place.rs`, `crates/app/src/coverfeed.rs` (a helper), tests.
