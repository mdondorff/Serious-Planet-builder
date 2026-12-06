## Why
S-Erosion-8 E5 (E1's halo cost, owner's frame-34611 pose): the water halo (GEN-205) makes a block's weights from the wet flags of its 3 x 3 blocks; the first look at the owner's pose after E1 showed a ready-to-stable lag of 13.8 s against 5.0 s for the S-Erosion-7 commits' reading (554944c1c). Target: lag at most 1.5 x the plain-read reference (7.1 s) or the absolute +7.5 s (lead reading, pending the owner). Runtime only, same bits (CON-28 to CON-30), no store field, `WATER_HALO_VERSION` stays 4.

Profile (main `bea6b8ed3`, counters in a scratch build, `PLANET_HALO_STATS`; owner's pose, real RTX, 150 s runs under `cargo xtask heavy`; counters in `lanes/digest/look-S-Erosion-7-E1/stream-e5-*`):

| | main | + cached base read, dense probe grid (commit 1) | + memo 512 a shard (commit 2) |
|---|---|---|---|
| weight blocks made (distinct blocks read: about 10,400) | 29,297 | 37,197 | 10,722 |
| memo shard clears | 288 | 369 | 0 |
| block thread time (all threads) | 120.6 s | 95.1 s | 45.9 s |
| of it the wet cores | 109.7 s | 83.1 s | 43.7 s |
| probes made (each a base read and a layer read) | 40.8 M (77 s) | 53.1 M for 37 k blocks (53 s) | 27.8 M (28.3 s) |
| of it the base read | 28.4 s | 13.4 s | 7.3 s |

Finding: at 96 blocks a shard (3,072 in all) the pose's about 10,400 distinct blocks (10,414 and 10,416 in two counter runs) were made 2.8 times each (the memo cleared whole shards 288 times); the cores of the wet flags (4 x as many entries) went the same way.

Lag (stable minus ready, e4e commits, owner's pose, n = 3, whole seconds as the one-line-a-second title log gives them), alternating the order of the builds:

| build | runs | mean |
|---|---|---|
| main `bea6b8ed3` (window 1 and 2, 6 runs) | 13.2, 13.1, 15.2, 18.3, 13.2, 13.1 | 14.4 |
| commit 1 (cached base read, dense probe grid) | 11.1, 11.1, 15.2 | 12.5 |
| commit 1 + memo 512 a shard | 11.2, 11.1, 10.1 | 10.8 |
| plain read reference (`PLANET_PLAIN_READ`, halo off; scratch switch, not committed) | 5.0, 4.1, 5.0 | 4.7 |

The gate (1.5 x 4.7 = 7.1 s, or +7.5 s) is not met: 10.8 s. This change banks the gain (main 14.4 to 10.8, the re-makes gone); the core path (about 2,000 probes a core) is the next cut.

## What Changes
- `ErosionField::halo_probe` reads the base through the thread's stencil cache (`base_via_c`, the same bits as the plain read, GEN-107) and `halo_block_carve` reads the gradient through it; the probes of a block's wet tests lie in a dense array over the half-cell square the block's window reads (`ProbeGrid`), the points past it (a face edge's clamp) in a map. A point is made once; the answers are those of the map they replace.
- `water_halo::SHARD_BLOCKS` 96 to 512: the memo holds at most 16,384 weight blocks (4 KB each) and 65,536 wet cores (1 KB each), about 135 MB when full (CON-21 viewer budget 8 GB: 1.7 %). A shard that fills is cleared whole (eviction), so a long flight never grows it past that; the pose reads 10,416 distinct blocks, 326 a shard on average, so it never clears there. A block made again has the same bits (GEN-205).
- GEN-205 Detail: the memo size line (96 to 512 a shard; the memory when full; the clear when a shard fills).
- Tests changed (CON-31: no assertion deleted or loosened): `water_halo::a_full_memo_starts_a_shard_over_and_every_block_is_made_again_with_the_same_bits` fills the memo with a block count derived from `SHARDS * SHARD_BLOCKS` (was a literal for 96 a shard); every assertion in it is as before.

## Impact
- Same bits: the tier-A halo tests (water_halo, smoothed_shore, the halo's weights and memo, TEST-189) pass unchanged; the falsifier `crates/app/examples/e1_bars.rs` (wet by a direct read with a halo weight over 0: 0) on alpine, hills, piedmont and coast of the e4e bench.
- Memory: about 135 MB more when the memo is full (the owner's pose holds about 55 MB of it: 10.4 k weight blocks and 13.5 k cores).
- `WATER_HALO_VERSION` stays 4 (the weights are the same bits); no store field, no key change.
- Not in this change: cuts on the core path (batched probes, a slope-bound certificate); the gate stays unmet at 10.8 s against 7.1 s.

Expected golden changes:
- none (same bits: the lit goldens read no halo difference).
