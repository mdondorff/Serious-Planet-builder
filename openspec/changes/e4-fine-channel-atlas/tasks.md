## 1. The CPU atlas
- [ ] 1.1 `CommitChannels`: a public per-tile accessor for the cells of a plane; tests first (the slot's cells equal `read_over` at the cell centres)
- [ ] 1.2 the slot image (codes, border, the parent's block quadrant, the slot word): a module in `crates/cache` with the scales; tier A
## 2. The blocks at levels 10 and coarser
- [ ] 2.1 the footprint mean in `driver_channels` for the depths and the soil code; `CHANNEL_BLOCK_VERSION` 2; known answers; tier A
## 3. The plan and the renderer
- [ ] 3.1 the plan's atlas part (slots, pixels, stats), the atlas texture and `tile_refs.y`, the viewer's fill with the LRU
- [ ] 3.2 the shader reads (`tile_channels`, `tile_drivers`, the level-11 blend), `probe_atlas` and the tier B oracle
## 4. The gate
- [ ] 4.1 the stored commit with cell detail for tier A; the example binary on the real alpine commit; the steps recorded
## 5. Close
- [ ] 5.1 spec-guardian, numerics-reviewer, verifier, prepush, golden-review, PR, archive PR
