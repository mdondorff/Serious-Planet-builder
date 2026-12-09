## Why
S-GroundTex-3 E1 [ground-textures O3] (lead order #226; S-GroundTex-2 close). The fine-channel atlas of STRM-090 (S-GroundTex-2 E4) works, and three things of its first form cost more than they must or leave paths out:
- the lit fragment entries call `tile_drivers` and `tile_channels`, and each made its own atlas read: 16 texel loads per fragment in the level-11 band, 8 elsewhere; the quadrant was read at morph 0, where it carries no weight, and the own cells at morph 1;
- the slot images are built on the frame thread in `AtlasSlots::plan`: on the fixture commit a slot costs about 1.2 ms (36 slots in 43.5 ms), so up to 16 builds can take a frame (CON-22: streaming never blocks a frame);
- the stills and `test-render` paths build no atlas, so a sheet of a pose with `--channels on` shows the blocks where the window shows the atlas.

## What Changes
- REND-079 (added): one atlas read per fragment, given to the driver and the channel reads; the quadrant read only inside the morph band, the own cells not at morph 1; at most 8 loads per fragment for a blending node, 4 for any other (a static count of the module); bit-equal to the first form except at morph 1, where a blending node shows the quadrant alone.
- STRM-090 (modified): the slot images are built as `Prefetch` jobs of the terrain share in the window (a node reads its blocks until its image is ready, a pending node holds no slot); the plan's time on the frame thread has a tier-B bound for a settled frame and a reported p99 on the reference machine; the stills scenes of `test-render` build the atlas with `--channels on` and log each pose's atlas nodes by level.
- REND-074 (modified): `tile_drivers` and `tile_channels` take the fragment's atlas read; the twin at morph 1 is the quadrant's read; the frozen first form in the probe module is REND-079's reference.
- TEST-225 (added): the tests.

## Impact
- Specs: renderer (REND-079, REND-074), streaming-cache (STRM-090), testing (TEST-225). Code: `crates/render/src/{compact,terrain,atmosphere,reference,ground_probe}.rs`, `crates/cache/src/channel_atlas.rs` (`AtlasSlots::plan_with`, `Built`, `AtlasPlanned`), `crates/app/src/{atlasplan,window,litperf,stills,lib}.rs`.
- Goldens: none expected. No golden view runs with `--channels on`; without it every node has no slot word and `atlas_cells` returns before any load, as before.
- Stage versions: none (no stored format, no key).
- Not in this change: the atlas fill's cost share (S-GroundTex-3 out of scope), the levels other than 11 to 13, a flight script over the regions (the window holds its start pose over the region).
