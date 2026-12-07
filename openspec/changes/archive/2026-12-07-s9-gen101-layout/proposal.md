## Why
S-Erosion-9 S1 (the lead's side track): GEN-101 said the second pass works in tiles of 3,072 x 3,072 core cells with a 128-cell halo, while the production layout (`RegionLayout::PRODUCTION`, `crates/cache/src/regions_file.rs`; the world-definition spec's production box check) has 768-cell L tiles (128 a face edge) and a halo of 64 (the halo GEN-209's lake pockets need). `docs/design/adr-a3-earth-audit.md` carried the mismatch as an open reconciliation.

## What Changes
- GEN-101's tile statement: the layout's tile and halo, in the production layout 768 x 768 core cells with a 64-cell halo; SPIKE-61's 3,072 / 128 named as the design sizes the code does not use.
- Text only: no code, test, version or store changes.

## Impact
- Nothing goes stale. The audit row for the mismatch (`adr-a3-earth-audit.md`, section 3) is marked recorded.
