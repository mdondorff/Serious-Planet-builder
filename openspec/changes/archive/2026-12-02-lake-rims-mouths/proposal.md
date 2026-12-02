## Why
E2's lake rim read (TEST-183) fails main on every bench region. E3's K7 rows change the channels that enter the lakes, so the cells under their level on a K7 channel (a river mouth) need to be told apart from a lowered rim. The lead (2026-12-02) ordered the split as a reported column only.

## What Changes
- `planet_cache::lake_rims`: `ChannelReach` (a cell is on a channel within one cell and half the burn's trench width of a segment), `lake_rims_with` (the read with a predicate), `under_on_channel` in each violation and `RimReport::under_on_channel()`; `commit_rims` builds the reach from the commit's channel graph. The definition of a rim cell and the bar stay on all cells.
- `CommitLakes::store()`; the `lake_rims` example prints the split per region.
- TEST-183 modified: the sentence, the reach definition and the bench numbers rivers off and rivers on. The earlier bench numbers were baked with rivers off (the default), which has no channels.

## Impact
- Specs: TEST-183 modified.
- Code: `crates/cache/src/lake_rims.rs`, `crates/cache/src/lake_read.rs`, `crates/cache/examples/lake_rims.rs`, `crates/cache/tests/lake_rims.rs`.
- E2's "main passes it" clause stays not met; the row stays open for the owner's D1 line.
- The graph branch of `commit_rims` (the reach from the commit's channels) is exercised by the region-bake fixture without a lake rim to count; its count of cells on a channel is read on the bench only.
