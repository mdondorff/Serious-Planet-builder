## Why
The owner's F9 frame 27989 (2026-12-10) showed 8 to 10 km green, brown and tan squares across the inland ground with the surface material function on. The attribution (S-GroundTex-5 E2's follow-up, `lanes/digest/sprints/S-GroundTex-5/e2-f9/squares/`): each square is one node; the function's inputs are smooth except the climate, which the `--regions` world's fixture base (`FixtureLattice::at`) read from the coarse cell's corner, constant over each coarse cell (1,024 cells a face edge, about 9.8 km). The precipitation responses turned each cell into one material.

## What Changes
- GEN-223 (new): the fixture base blends the precipitation and the sea-level temperature bilinearly between the four coarse nodes, then takes the lapse of the node's own elevation (GEN-220); the elevation is unchanged bit for bit.
- Code: `FixtureLattice::at` (crates/app/src/fixturebase.rs).
- Declared test change (old rule -> new rule; reason: the F9 node-aligned plateaus): `fixturebase::tests::the_sea_level_temperature_of_the_fixture_is_the_coarse_nodes_inside_its_cell_whatever_the_exact_elevation` becomes `..._is_the_bilinear_blend_of_the_coarse_nodes_whatever_the_exact_elevation` (same nodes, the blended expectation). New: `the_climate_channels_are_bilinear_between_the_coarse_nodes_with_no_step_at_a_cell_edge_and_the_corners_kept`.
- Production stores are unchanged (`read_lattice` is bilinear in every channel).

Expected golden changes: none expected (no golden draws the `--regions` world; the run checks it).
