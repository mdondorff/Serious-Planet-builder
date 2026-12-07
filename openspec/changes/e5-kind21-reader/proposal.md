## Why
S-GroundTex-1 E5 [ground-textures O2] (lead, 2026-12-08): the bench's kind 21 channels (deposit, drainage area, moisture, fill: GEN-208, STRM-088, ADR 0135) are written by the region bake and never reach the GPU: nothing implements `ChannelSource` over a commit, the driver block of the compact tile stays neutral, and VIEW-066 refuses `--channels on` over a commit. The ground-texture sprint (E4's bleed check, O3) needs the bench's channels in the tile's driver block.

## What Changes
- STRM-075 (modified, planned -> active): the reader of the kind 21 channels, `CommitChannels` (`crates/cache/src/commit_channels.rs`), implements `ChannelSource` over one commit: bilinear reads of the deposit, the area, the moisture and the fill in each plane's own grid, the erosion depth from the layer's own decoded tile; a byte-bounded cache decodes a tile once; a missing or damaged record is an error naming the tile and the commit.
- GEN-119 (modified): the moisture code is the stored moisture where the source gives one (`ChannelSource::moisture`, the annual runoff over 3,000 mm, ADR 0135's consequence for GEN-119), the area ramp where it does not; `DRIVER_MAP_VERSION` 2.
- VIEW-066 (modified): `--channels on` is read from a commit of the new chain (`--erosion on`, `--commit`, `--regions`) that names kind 21 channels; refused naming the folder when it names none; without a commit it is refused as before. The default look does not change.
- TEST-215 (new): tier A, the decoded codes at every cell centre of a baked fixture equal the stored codes; one decode per tile under a bounded cache; refusals; continuity across a tile edge.
- Plain read only (E4 picks the filter later): bilinear in the plane's own grid, clamped at a face's edge (no cross-fade across a cube edge).

## Impact
- Specs: streaming-cache (STRM-075), generator-pipeline (GEN-119), viewer (VIEW-066), testing (TEST-215). Code: `crates/cache/src/commit_channels.rs` (new), `crates/cache/src/l_layer.rs`, `crates/generators/src/{channels,drivers}.rs`, `crates/app/src/{lib,worldfield,multiregion}.rs`.
- Fields without channels keep every key (the default look, `--channels off`): no golden changes. A field that reads channels folds `DRIVER_MAP_VERSION` 2 and the commit's channel identity into its version word: the mesh keys of `--channels on` runs are new.
- Not in this change: the GPU's use of the block beyond today's driver and channel block words, the filter (E4), cross-fade across a cube edge, the fill's add-back (STRM-089, done).
