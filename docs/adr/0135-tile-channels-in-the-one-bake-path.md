# 0135 The one bake path stores the tiles' driver channels in a record kind of its own
Status: proposed (explorer, 2026-12-06; the owner accepts, and decides the moisture definition and the fill option: a store format decision)
Date: 2026-12-06
Source: S-Erosion-8 D2 (owner, 2026-12-05: deposit, drainage area, moisture; curvature none; lithology analytic at tile pack); landform-erosion O9; the probe `lanes/digest/o9-probe/results.md`; ADR 0076 (proposed: the driver block), 0101, 0110, 0111, 0112, 0115, 0119; GEN-110, GEN-111, GEN-119, GEN-120, GEN-126, STRM-072, STRM-075, STRM-076, STRM-082, STRM-083

## Context
- The region bake writes the L tiles (kind 13), the basin tables (19), the channel graph (20) and a commit, and none of the channels; only the legacy chain wrote them (kinds 14, 15, 17, 18), and it is to be removed.
- The ground materials read the channels as the tile's driver block (GEN-119, GEN-126, through STRM-075's reader); O8's store schema must carry them without a re-bake.
- K7 has the deposited depth per cell and drops it; the regional routing has the drainage area and the climate's runoff per regional cell and frees them.
- The deposit is not derivable from L, which carries the regional carve: 90.5 % of the cells with a deposit over 0.3 m have a net L below 0 (mean -257 m), and 4.1 % of the cells with L over 0.3 m have one (`o9-probe/deposit-vs-L.py` and `.txt`; there the deposit is a proxy, the rise of the final surface over the carved one). K5 has no deposition (ADR 0112): K7's sweep is the only one.
- Probe cost at Earth's land, four bench regions: deposit 3.0 GB, area 0.16 GB, moisture 0.02 GB (5.1 to 9.5 GB a region type with an erosion plane); the bench is not Earth's mix.

## Options
Kind: sections in kind 13 (a code change re-keys L); one kind per channel (four keys for planes read together); **one kind per tile beside kind 13, named by the commit** (chosen).

Moisture (the owner decides at acceptance):
| Definition | Stored | Note |
|---|---|---|
| annual runoff of the climate the hydrology ran with | regional plane, 0.02 GB | consistent with the hydrology; recommended |
| annual precipitation | regional plane | ignores evaporation and temperature |
| wetness index from the drainage area (ADR 0076) | none, derived | needs the body's regional cell area to meet the ramp's cells; no climate |

Fill (the owner decides at acceptance). On a region-bake commit K7's closed pits show open: `CommitLayer` adds nothing back (STRM-083) and kind 19 covers only the regional basins. Crusader's alpine count is 98,402 cells, 1.05 % of land, p99 60 to 174 m.
| Option | Effect | Cost |
|---|---|---|
| (a) fill the pits into L by a region-level flood | no plane; GEN-120 amended; relief in basins lost | kind 13 changes |
| (b) a fill plane in kind 21 (another codec), the reader adds it back (recommended) | ADR 0101's accepted behaviour holds | 0.011 to 0.048 B a land cell, 0.16 to 0.68 GB at Earth; a flood of the region's final heights; `CommitLayer` gains the add-back |
| (c) the pits stay open | nothing stored | dry holes up to 177 m deep unless a lake or playa reading covers them (parking entry) |

## Decision
1. Kind 21 `TileChannels`: one record per L tile, named in the commit beside it by an optional line at the same commit version (old commits read as before; an older build refuses a new commit; the reversal is a commit without the lines). A record under another key is refused naming both keys.
2. Planes: the deposit on the tile's local grid, the drainage area and the moisture on its regional grid, 8-bit codes at scales that are constants of the format (GEN-208, STRM-088). The area is the physical area, not the runoff-weighted discharge.
3. The erosion depth is not stored: it is STRM-075's removal, derived from the deposit plane and the tile's stored change after the coast fade (GEN-113). Net lowering and a gross plane were considered and not chosen.
4. Producer: the region bake. K7's deposit is read after thermal and the sweep; the regional codes are made in the front before the routing frees its area. The deposit is as tiling-defined as L (GEN-182); the area and moisture are functions of the region's window alone.
5. Kind 17 (fill) is not dropped silently: the draft takes option (b) until the owner decides. This amends ADR 0101 points 2 and 3 (the fill as a stored channel and its runtime add-back). Kinds 14 and 15 are replaced by kind 21, and kind 18 has no reader without the fill post-pass; the numbers are never reused. GEN-120, STRM-076, STRM-077 and the legacy readers retire with the legacy chain.
6. Curvature is not stored; lithology stays analytic at tile pack unless profiling shows a need.

## Consequences
- Earth cost 3.2 GB for the three planes (7.4 GB if erosion were a plane), inside A3 section 10's row for L with its channels; G-STORE measures the real data.
- Named for amendment when a reader of kind 21 is built (nothing reads it yet; the change amends none of them): STRM-075 (the reader over kind 21), GEN-119 (the moisture code reads the stored plane), GEN-126 (the erosion slot reads STRM-075's removal; the fill slot follows the owner's option), GEN-110 (its code is replaced for the new chain). The ground-materials epic reads them.
- K7 gains a result field; the front keeps two bytes a regional cell (BUDG-016: small, stated in the PR).
- ADR 0101 gets "points 2 and 3 amended by ADR 0135"; `docs/domain.md` gains the term; a log fragment records the ADR.
- Tests: TEST-197.

## Licences of adopted code or techniques
None.
