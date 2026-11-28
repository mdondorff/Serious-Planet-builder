# E2: the two-grid river claims, checked on main (2026-11-29)
Exit: S-Erosion-1 E2. Source brief: the lead's `S-Erosion-1-two-grid-rivers-brief.md`. Checked against `origin/main` 8d870687b, ADR 0129, `docs/archive/P3/river-graph/`, SPIKE-108 and SPIKE-143.
Measured with `spike/erosion-input-sanity` (534f84ab9): `width_stats` (R1h, seed 14, margin 200).

| # | Claim | Result | Evidence (file:line on main) |
|---|---|---|---|
| 1 | H1 routes on the 814 m grid with D8 receivers and the 45/90-degree runs are burned into the 102 m grid | corrected: the runs exist in K5's solve before any burn | `route.rs:1` (jittered D8 receivers, MFD area); `region_bake.rs:262-300` (`region_front`: routing, channel graph, `channels_from_graph`); `channel_graph.rs:193`; SPIKE-108 (diagonal chords 1.2-4.7x and straight runs 2.3-10x the DEM; 97.4 % of the carved runs lay on lifted flats of the start surface); attribution-184w item 5 (F1: S0's valley is K5's straight D8 run) |
| 2 | Smoothing an 814 m route moves the water off the 102 m trench | holds, as arithmetic, not a measurement | a quadratic spline through the step midpoints moves a vertex by L sin(theta/2) / 4: 78 m at 45 degrees, 144 m at 90 degrees (L = 814 m), 0.8 to 1.4 local cells of 101.8 m; P3's KV and KC corridor stages were the answer to it (`docs/archive/P3/river-graph/`) |
| 3 | Widths floor at one 102 m cell, trunks reach 300-600 m | the floor holds; the trunk size does not on R1h | `k7.rs:471-479` (the one-cell line is always burnt, a disc only when the width exceeds one cell); `k7.rs:177` (`trench_width_cells`, capped at 32 cells); `k7.rs:163` (`a = 7.2`, `b = 0.5`); `river.rs:18-19` (`drawn_width_cells`, at least one cell). R1h: 11,349 channels, 42,747 km of line; share of channel length by width: under 25 m 78.6 %, 25-50 m 12.4 %, 50-102 m 6.5 %, 102-200 m 1.6 %, 200-300 m 1.0 %, over 300 m 0 %; under one cell: 97.5 % |
| 4a | The face-edge refusal comes only from the channel graph | corrected: the regional solve needs the margin inside one face as well | `region_bake.rs:31` (`FACE_EDGE_CELLS = 4`), `:127-131` (the refusal names the channel graph), `:134` (the margin must fit in the face), `:207` (`FaceSpec ... halo: 0`: the solve is per face); `river_gate.rs` example, the C1 read of the base meets 3 nodes below and 4 above the window (`examples/river_gate.rs`, the window check) |
| 4b | Baked trenches stop authors from drying, filling or rerouting a river | holds in design, not a measurement | the stored change L is K7's ground minus B and carries the burn (`river_gate.rs:1141-1175`, the store's ground B + L); `docs/design/rivers-after-erosion.md` |

## Other findings
- ADR 0129 point 4 requires the base to be signed off with rivers off; this record's claim 1 says K5's straight valleys survive rivers off, so that sign-off is on the base's flats and pits, not on the burn.
- Pending: the R1h valley crop with rivers on against off (needs `--rivers`, E1).
