## Why
S-Erosion-5 moves K5's b121 onto the surface the lakes are made from, so the lakes and K7 must see one surface. A lake whose rim lies under its level (a cut lake, a floating shore: REND-069's family) is the failure that move can cause or cure, and no read named it. E3 needs a read to call on any `B + L` and its lakes.

## What Changes
- `planet_cache::lake_rims` (new): `lake_rims` over a grid of `B + L` and a lake label per cell; `rim_lakes` (the spill H1 cell of `spill_id`, only for a lake that overflows); `RimReport::check` (lake id, cell, depth below the level); `commit_rims` for a commit's box. `CommitLakes::l_tile` and `l_spec` read the stored change.
- `crates/cache/examples/lake_rims.rs`: the read of baked region commits (the bench).
- TEST-183 with the bench baseline of main.

## Impact
- Specs: TEST-183 added.
- Code: `crates/cache/src/lake_rims.rs`, `crates/cache/src/lake_read.rs`, `crates/cache/src/lib.rs`, `crates/cache/examples/lake_rims.rs`, `crates/cache/tests/lake_rims.rs`.
- No pixels, no stage versions.

## Not met
- E2's clause "main passes it on the 4-region bench" does not hold: main fails on every region (numbers in TEST-183 and `docs/status.md` Tracked). Only the owner changes the clause (lead's D1, by 2026-12-03); the lead's recommendation is E3's lake bar "no region worse than main in cells under and worst depth, and no lake under its level that main does not have". The row stays open until the owner's line.
- The tests are synthetic; none pins main's bench counts.
