# 0135 The one bake path stores the tiles' driver channels in a record kind of its own
Status: proposed (explorer, 2026-12-06; the lead runs `/challenge-adr`; the owner accepts, and with it decides erosion_depth and the moisture definition: a store format decision)
Date: 2026-12-06
Source: S-Erosion-8 E2 and D2 (owner, 2026-12-05: `erosion_depth`, `deposit`, `drainage_area`, `moisture`; curvature none; lithology analytic at tile pack); landform-erosion O9 and its channel-producer addendum (`lanes/digest/epic-drafts/o9-channel-producer-addendum.md`); the probe `lanes/digest/o9-probe/results.md`; ADR 0076, ADR 0101, ADR 0112, ADR 0115; GEN-110, GEN-111, STRM-065, STRM-072, STRM-076, STRM-082

## Context
- The region bake writes the L tiles (kind 13), the basin tables (kind 19), the channel graph (kind 20) and a commit; it writes none of the channels. Only the legacy `bake_layer` chain wrote them: drainage area (kind 14, GEN-110), deposit (kind 15, GEN-111), fill (kind 17, STRM-076); E3 removes that chain.
- O8's store schema must carry the channels without a re-bake; the ground materials read them as the tile's driver block (ADR 0076).
- K7 has the deposited depth per cell and drops it. The regional routing has the drainage area and the climate's runoff per regional (H1) cell; the area is freed after hydrology.
- The deposit is not derivable from L. L is the net change against B, and it holds the regional carve: on the probe's bench, 90.5 % of the cells with a deposit over 0.3 m have a net L below 0 (mean -257 m), and only 4.1 % of the cells with L over 0.3 m have such a deposit. K5 has no deposition (ADR 0112: it is K7's sweep), so no other deposit exists.
- Fill is not neutral to drop. GEN-120 keeps K7's pits on purpose and shows the filled look from the fill depth (kind 17, STRM-076, ADR 0101, owner 2026-11-05); only the legacy chain wrote it. By code reading (no bake, no render): `CommitLayer` reads kind 13 with no fill and no add-back (STRM-083: "a basin is a lake, not a depth"); lakes exist only for the regional (H1) basins (`lakes_from_hydro`, kind 19); the L record only counts the pits left (`pit_cells`, p50, p99, max). So on a region-bake commit the pits K7 leaves open are shown open unless an H1 lake covers them; crusader's alpine count is 98,402 closed pit cells (1.05 % of land, p99 60 to 174 m, deepest 177 m).
- Cost (probe, four bench regions, u8 planes in the kind 13 stream, Earth = 1.49e8 km2 land): erosion plane 4.2 GB, deposit 3.0 GB (local grid); drainage area 0.16 GB, moisture 0.02 GB (regional grid). Per region type the four planes cost 5.1 GB (coast) to 9.5 GB (alpine); the bench is not Earth's mix (alpine and piedmont are the dearest). Kind 13 is 11.8 GB; A3 section 10 holds 16 to 24 GB for L with its channels.

## Options
1. Sections inside the kind 13 record: one record, but a change of a channel's code changes the L record's key and bytes.
2. One kind per tile beside kind 13, named by the commit (chosen): a channel's code changes only its records.
3. One kind per channel: four keys a tile for planes always read together.

Fill (decided by the owner at acceptance):
| Option | Effect | Cost |
|---|---|---|
| (a) K7's pits are filled into L by the region bake | no plane; L holds the filled look; GEN-120 amended; a window cannot know a basin wider than its halo, so the fill is a region-level flood of the stitched tiles | L's relief in basins is lost for good; kind 13 bytes change |
| (b) a fill plane in kind 21 (u16, 0.25 m codes, GEN-120's code), the reader adds it back (recommended) | the owner's accepted behaviour (ADR 0101) holds on region-bake commits; L keeps the pits | a plane mostly zero: probe on the four bench regions (a region-level flood of the stitched final heights, 0.25 m codes) 0.011 to 0.048 B a land cell, 0.16 (coast) to 0.68 GB (piedmont) at Earth, 0.39 GB for the four together; cells filled 0.9 to 3.5 % of land (all cells under a spill level, not only the pit bottoms of crusader's count); `CommitLayer` gains the add-back; the producer is a region-level flood of the final heights |
| (c) the pits stay open | nothing stored | dry holes up to 177 m deep unless a lake or playa reading covers them (E4's) |

Moisture (decided by the owner at acceptance; the draft assumes the recommendation):
| Definition | Stored | Note |
|---|---|---|
| annual runoff of the climate H1 ran with (mm a year, 0 to 3,000) | regional plane, 0.02 GB | consistent with the hydrology's input; smooth; recommended |
| annual precipitation | regional plane | ignores evaporation and temperature |
| wetness index from the drainage area (`wetness_of_area_log2`, ADR 0076) | none: derived from `drainage_area` | local, no climate; a rule's input, not a stored channel. The stored area is the H1 routing's on the filled surface: K7's local pits do not change it, so a pit cell reads its H1 cell's area, not its own catchment, under (a), (b) and (c) alike |

## Decision
1. Kind 21 `TileChannels`, one record per L tile under the L tile's id, named in the commit beside it. A commit that names none reads as before (neutral channels). A record under another key is refused naming both keys (STRM-072).
2. Planes: `deposit` (u8, GEN-111's code `round(12 sqrt(m))`, the K7 sweep's rise and thermal's gain) on the tile's local grid; `drainage_area` (u8, `round(6 (log2(area in m2) - 10))`) and `moisture` (u8) on the regional grid of the tile (`tile / 8` cells a side). Scales are constants of the format, not of the region or planet (CON-30).
3. `erosion_depth` is the net lowering, `max(0, -L)`, a reader function of kind 13: zero bytes. A cell that eroded and got material back shows as deposit (exposed rock against sediment). Gross erosion is considered and not chosen; adding it later is a new kind, not a format break. The owner confirms this at acceptance.
4. Legacy kinds: kinds 14 and 15 are replaced by kind 21 and retire with E3. Kind 15's deposit code is kept (GEN-111); kind 14's code (cells of the face's own area, GEN-110) is replaced by the physical one. Kind 17 (fill) is not dropped silently: the draft takes option (b), a `fill` plane in kind 21, until the owner decides; kind 18 (the final heights, the fill post-pass's scratch, STRM-077) retires with the legacy pass, and the region's own flood replaces it. GEN-120's pass-1 and pass-2 keep-pits paths and STRM-077 retire with the legacy chain.
5. Producer: the region bake. K7 returns the deposited depth of the core (the bits of `change` unchanged); the front keeps the regional area and runoff as codes before the routing frees them. Every plane is a pure function of the tile's window and the regional fields, equal on any thread count and across tilings (CON-14, CON-30).
6. Curvature is not stored; lithology stays analytic at tile pack, not stored per cell unless profiling shows a need.
7. The keys carry the channels' version and the codes' scales.

## Consequences
- Earth cost 3.2 GB for the three stored planes (7.4 GB if erosion were a plane); L with the channels stays inside the 16 to 24 GB row. The measurement on real serialized data is G-STORE's.
- K7 gets a result field; the front keeps one byte a regional cell instead of the f64 area (BUDG-016).
- The channels are pack-time inputs of the tile's driver block, not a term of the surface (A3 section 3.1).
- Reversal: drop kind 21 from the commit; the L tiles are unchanged.
- Tests: GEN-208 (the producer), STRM-088 (the record), TEST-197 (planes equal across tilings, round trip, old commits read).

## Licences of adopted code or techniques
None.
