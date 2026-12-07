## Why
S-Erosion-9 S1 (the lead's side track): GEN-101 said the second pass works in tiles of 3,072 x 3,072 core cells with a 128-cell halo, while the production layout (`RegionLayout::PRODUCTION`, `crates/cache/src/regions_file.rs`; the world-definition spec's production box check) has 768-cell L tiles (128 a face edge) and a halo of 64 (the halo GEN-209's lake pockets need). `docs/design/adr-a3-earth-audit.md` carried the mismatch as an open reconciliation.

## What Changes
- GEN-101's tile statement: the layout's tile and halo, in the production layout 768 x 768 core cells with a 64-cell halo; SPIKE-61's 3,072 / 128 named as the design sizes the code does not use.
- Text only: no code, test, version or store changes.

## Impact
- No stored value or version goes stale. The audit row for the mismatch (`adr-a3-earth-audit.md`, section 3) is marked recorded.
- Left as found: the module doc of `crates/generators/src/bake/tile.rs` (lines 4-5) still names 3,072 / 128 (a comment; fixed with the next change that touches `crates/generators`); GEN-173/GEN-174's "production profile's halo, 128 cells" is the grade profile's own constant (`FLAT_BOUND + 1`), not the layout's halo.
