# 0135 The one bake path stores the tiles' driver channels in a record kind of its own
Status: accepted (owner, 2026-12-06): area Q, moisture annual runoff, fill option (b) with its three guards; drafted by the explorer, 2026-12-06
Date: 2026-12-06
Source: S-Erosion-8 D2 (owner, 2026-12-05: deposit, drainage area, moisture; curvature none; lithology analytic at tile pack); landform-erosion O9; the probe `lanes/digest/o9-probe/results.md`; ADR 0076 (proposed: the driver block), 0101, 0104 point 3, 0110, 0111, 0112, 0115, 0119; GEN-110, GEN-111, GEN-119, GEN-120, GEN-126, GEN-129, STRM-072, STRM-075, STRM-076, STRM-082, STRM-083

## Context
- The region bake writes the L tiles (kind 13), the basin tables (19), the channel graph (20) and a commit, and none of the channels; only the legacy chain wrote them (kinds 14, 15, 17, 18), and it is to be removed.
- The ground materials read the channels as the tile's driver block (GEN-119, GEN-126, through STRM-075's reader); O8's store schema must carry them without a re-bake.
- K7 has the deposited depth per cell and drops it; the regional routing has its area and the climate's runoff per regional cell and frees them. The routing's area is the discharge Q (GEN-129 amended GEN-110): the quantity the channels and the lakes were made from.
- The deposit is not derivable from L, which carries the regional carve: 90.5 % of the cells with a deposit over 0.3 m have a net L below 0 (`o9-probe/deposit_vs_L.py`, `deposit-vs-L.txt`; the deposit there is a proxy). K5 has no deposition (ADR 0112): K7's sweep is the only one.
- Probe cost at Earth's land, four bench regions: deposit 3.0 GB, area 0.16 GB, moisture 0.02 GB; the bench is not Earth's mix.

## Options
Kind: sections in kind 13 (a code change re-keys L); one kind per channel (four keys for planes read together); **one kind per tile beside kind 13, named by the commit** (chosen).

Area plane (decided by the owner at acceptance):
| Meaning | Stored | Note |
|---|---|---|
| the discharge Q of the one weighted route (chosen) | the plane of Decision 2, 0.16 GB | an arid catchment reads dry; what made the channels and lakes; GEN-119's readers read discharge |
| the physical area, as a further plane | one more accumulation on the same filled surface and receivers (`route::mfd_area`), 0.16 GB more | climate-invariant, for a topographic wetness index; never a second route (at Earth's scale about 8 GB transient) |

Moisture (decided by the owner at acceptance):
| Definition | Stored | Note |
|---|---|---|
| annual runoff of the climate the hydrology ran with | regional plane, 0.02 GB | consistent with the hydrology; chosen |
| annual precipitation | regional plane | ignores evaporation and temperature |
| wetness index from the area plane (ADR 0076) | none, derived | reads Q; the ramp's cells need the body's regional cell area in m2 |

Fill (decided by the owner at acceptance). On a region-bake commit K7's closed pits show open: `CommitLayer` adds nothing back (STRM-083) and kind 19 covers only the regional basins. Crusader's alpine count is 98,402 cells, 1.05 % of land, p99 60 to 174 m.
| Option | Effect | Cost |
|---|---|---|
| (a) fill the pits into L by a region-level flood | no plane; GEN-120 amended; relief in basins lost | kind 13 changes |
| (b) a fill plane in kind 21 (another codec), the reader adds it back (chosen, with the three guards of Decision 5) | the filled look of ADR 0101 at the region's spill level, which is its planet-wide level only for a sea-bounded region (ADR 0112 point 1); needs a requirement in GEN-120's place | 0.011 to 0.048 B a land cell, 0.16 to 0.68 GB at Earth; `CommitLayer` gains the add-back |
| (c) the pits stay open | nothing stored | dry holes (p99 60 to 174 m, the probe's flood up to 277 m) unless a lake or playa reading covers them; no parking entry exists yet |

## Decision
1. Kind 21 `TileChannels`: one record per L tile, named in the commit beside it by an optional line at the same commit version (old commits read as before; an older build refuses a new commit; the reversal is a commit without the lines). A record under another key is refused naming both keys.
2. Planes: the deposit on the tile's local grid, the area and the moisture on its regional grid, 8-bit codes at scales that are constants of the format (GEN-208, STRM-088). The area plane is the discharge Q of the one weighted route, coded before the routing frees it.
3. The erosion depth is not stored: it is STRM-075's removal, derived from the deposit plane and the tile's decoded change (kind 13, before the coast fade and before overrides). Net lowering and a gross plane were considered and not chosen.
4. Producer: the region bake. K7 returns the deposit GEN-208 defines; the regional codes are made in the front. The deposit is as tiling-defined as L (GEN-182); the area and moisture are functions of the region's window alone.
5. Kind 17 (fill) is not dropped silently: option (b) is chosen. It is built after the three core planes, by its own change (GEN-213, STRM-089, TEST-202), with three guards: (i) lake water and bowl cells are excluded from the fill, so an underwater lake bed is never raised to the spill level; (ii) GEN-203's tight LOD bounds include the runtime add-back; (iii) GEN-205's smoothed read and the water halo are tested with the fill added back. It amends ADR 0101 points 2 and 3 (the fill as a stored channel and its runtime add-back). Kinds 14 and 15 are replaced by kind 21, and kind 18 has no reader without the fill post-pass; the numbers are never reused. GEN-110, GEN-111, GEN-120, STRM-072, STRM-076, STRM-077 and the legacy readers retire with the legacy chain (GEN-110, GEN-111, STRM-072 are scoped to it now).
6. Curvature is not stored; lithology stays analytic at tile pack unless profiling shows a need.

## Consequences
- Earth cost 3.2 GB for the three planes (7.4 GB if erosion were a plane), inside A3 section 10's row for L with its channels; G-STORE measures the real data.
- Named for amendment when a reader of kind 21 is built (nothing reads it yet; the change amends none of them): STRM-075 (the reader over kind 21), GEN-119 (the moisture code reads the stored plane), GEN-126 (the erosion slot reads STRM-075's removal; the fill slot follows the owner's option).
- Existing region commits still read (a commit without channel lines parses and gives no channels), but the region bake's stage version rises (the commit folder changes, WDEF-019): every region commit made before reads `stale` until it is rebaked, the owner's worlds too.
- K7 keeps one more f64 window per tile in flight and returns `tile x tile` f32; the front keeps two bytes a regional cell (BUDG-016: small, stated in the PR).
- ADR 0101 gets "points 2 and 3 amended by ADR 0135"; `docs/domain.md` gains the term; a log fragment records the ADR.
- Tests: TEST-197.

## Licences of adopted code or techniques
None.
