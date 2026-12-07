## MODIFIED Requirements

### Requirement: GEN-119 The driver block from the baked channels
A field MAY give the tile builder baked channels at the 81 texels of a driver block (`HeightField::driver_channels`). The builder SHALL then write, at each texel that has them, the deposited depth as the soil code and the moisture as the moisture code; the insolation and a texel without a channel stay neutral. A field without channels gives the neutral block; every wrapper SHALL forward them. A field that reads channels SHALL fold `DRIVER_MAP_VERSION` and the channels' identity into its climate version word.

Verify: A, C
Status: active
Source: planner inbox #65 (2026-11-05), ground-channels-2b decision 1, STRM-075, GEN-074, ADR 0076 (proposed, for M10), ADR 0086; note (S-Erosion-8 E3): the legacy `LayerChannels` is retired; lead 2026-12-07 (S-GroundTex-1 E5): the reader of the kind 21 channels (STRM-075) gives the stored moisture, as ADR 0135's consequences name for GEN-119
Detail:
- the moisture code is the stored moisture where the source gives one (`ChannelSample::moisture`, the annual runoff over 3,000 mm, GEN-208), else the drainage area as a linear ramp of its log2 in cells (0 at 0 and 1 at 10); a sample with a moisture and an area takes the moisture;
- `DRIVER_MAP_VERSION` is 2 (the mapping changed: a stored moisture overrides the ramp; the pinned channel word changes with it);
- the mesh keys of a field with channels differ from those without and between channel identities; no other field's key changes, and no mesh version bump (GEN-018).

#### Scenario: Channels in the block
- **WHEN** compact tiles are built over a field that gives channels, over the same field without them, and over fields wrapping one, and the driver views of the tiles are drawn with the default look
- **THEN** each texel holds the soil and moisture codes of its channels with the insolation of the neutral block, the field without them has the neutral block and its old keys, the keys with channels differ from those without and between channel identities, every wrapper forwards both, the soil and moisture views show the channels, and the lit picture is the one it was

#### Scenario: A stored moisture
- **WHEN** a sample holds a moisture and an area
- **THEN** the moisture code is the code of the stored moisture, and a sample with an area alone keeps the ramp's code
