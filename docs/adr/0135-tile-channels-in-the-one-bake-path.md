# 0135 The one bake path stores the tiles' driver channels in a record kind of its own
Status: proposed (explorer, 2026-12-06; the lead runs `/challenge-adr`, the owner accepts: a store format decision)
Date: 2026-12-06
Source: S-Erosion-8 E2 and D2 (owner, 2026-12-05: `erosion_depth`, `deposit`, `drainage_area`, `moisture`; curvature none; lithology analytic at tile pack); landform-erosion O9 and its channel-producer addendum (`lanes/digest/epic-drafts/o9-channel-producer-addendum.md`); the probe `lanes/digest/o9-probe/results.md`; ADR 0076 (driver maps), ADR 0115 (the 40 GB store), GEN-110, GEN-111, STRM-065, STRM-072, STRM-082

## Context
- The region bake writes the L tiles (kind 13), the basin tables (kind 19), the channel graph (kind 20) and a commit; it writes none of the channels that GEN-110 and GEN-111 define. Only the legacy `bake_layer` chain wrote them (kinds 14, 15, 17), and E3 removes that chain.
- O8's store schema must carry the channels without a re-bake; the ground-materials epic reads them as the tile's driver block (ADR 0076; `ChannelSample`).
- K7 has the deposited depth at the tile's cells and drops it; the regional routing has the drainage area and the climate's runoff at the regional (H1) cells; the area is dropped after hydrology.
- The channels' Earth cost (probe, four bench regions, u8 planes, the kind 13 stream): erosion 4.2 GB, deposit 3.0 GB on the local grid, area 0.16 GB and moisture 0.02 GB on the regional grid; kind 13 is 11.8 GB. A3 section 10 holds 16 to 24 GB for L with its channels.
- The net lowering `max(0, -L)` is exact from kind 13; only a gross erosion (net lowering plus what the cell got back) would need a plane.

## Options
1. Sections inside the kind 13 record (as the lake water section): one record, but every change of a channel's code changes the L record's key and bytes.
2. One record kind per tile beside kind 13, named by the commit (chosen): a channel's code or definition changes only its own records.
3. One kind per channel: four keys a tile in the commit for planes that are always read together.

## Decision
1. Kind 21 `TileChannels`, one record per L tile, filed under the L tile's id and named in the commit beside it. A commit that names none reads as before (the channels are absent, neutral values as today). A record under another key is refused naming both keys, never mixed (STRM-072).
2. Planes of the record: `deposit` (u8, GEN-111's square-root code, `round(12 sqrt(m))`) on the local grid of the tile; `drainage_area` (u8, `round(6 (log2(area in m2) - 10))`, six steps an octave from 1,024 m2 to 2^52.5 m2; the codes are fixed in the spec) and `moisture` (u8) on the regional grid of the tile (`tile / 8` cells a side). The scales are constants of the format, not of the region or planet (CON-30).
3. `erosion_depth` is a reader function of kind 13 (`max(0, -L)`, within the step of L), not a plane. A gross erosion plane is added only on a decision that names what reads it.
4. `moisture` is the annual runoff of the climate that the region's hydrology ran with, in mm a year over 0 to 3,000 (a proxy until the owner names the driver; the definition lives in the spec and is a key parameter).
5. The producer is the region bake: K7 gives the deposited depth of the core (the rise of the final surface over the carved one; the change's bits stay the same), the front gives the regional area and runoff as codes before the routing frees them. Every channel is a pure function of the tile's window and the regional fields, equal on any thread count and across tilings (CON-14, CON-30).
6. Curvature is not stored (derived at fixed scales later); lithology stays analytic at tile pack and is not stored per cell unless profiling shows a need.
7. The keys carry the channels' version and the codes' scales; kinds 14, 15, 17 and 18 retire with the legacy chain (E3).

## Consequences
- Earth cost: deposit, area and moisture 3.2 GB; with erosion as a plane 7.4 GB. L with the channels stays inside the 16 to 24 GB row; the measurement on real serialized data is G-STORE's.
- The deposited depth needs a result field in K7 (bits of the change unchanged); the regional area is kept as codes through the front (1 byte a cell instead of the f64 array, BUDG-016).
- Reading channels is a new decode per tile at pack time; no runtime term of the surface (A3 section 3.1: nothing adds height).
- Reversal: drop kind 21 from the commit; the L tiles are unchanged.
- Tests: GEN-208 (the producer), STRM-088 (the record), TEST-197 (channels equal across tilings, round trip, old commits read).

## Licences of adopted code or techniques
None.
