## Design notes
- `CommitChannels` (cache crate) holds the store, the world, the commit and an `Arc<CommitLayer>` (the layer's own decoded tiles give the stored change plus the fill, which is the `change + pit` of `erosion_depth_m`). `CommitLayer::channels(self: &Arc<Self>, bytes)` builds it; it errors when the commit names no channels.
- Cache: decoded `TileChannels` in a byte-bounded LRU (the pattern of `CommitLayer::built` and `RiverReader`: one lock per tile in flight, decode once). Bytes of a tile: `3 t^2 + 2 (t / ratio)^2`.
- Read: the point's own face plane (`atan(u / w) / (pi / 4)`, as `ErosionLayer::read_face`), the plane's grid coordinates `x = (s + 1) / 2 * m - 0.5` with `m` plane cells to the face edge, bilinear over the four cells clamped to the face; each cell's value comes from its tile's record; absent tiles fall back to the nearest present cell of the four.
- Units: area as log2 of pass 1's cells (`PASS1_CELL_M2`, the legacy unit of `ChannelSource`; the moisture no longer reads it); moisture `code / 255`.
- Driver block: `ChannelSample::moisture` (new, `ChannelSource::moisture` defaults to `Ok(None)`); `apply_channels` writes it where present. The channel block (fill, erosion) is unchanged.
- App: `use_commit`, `open_commit_in_memory` and the regions path take `channels: bool`; the multi-commit path joins one reader per commit (`MultiChannels`, as `MultiLayer`); `lib.rs` lets `--channels on` through with `--erosion on`, `--commit` or `--regions`.
- Not done: cross-fade at a cube edge, a smoother filter (E4).
