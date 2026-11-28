## Why
S-Erosion-1 E1 (lead, 2026-11-28; parking item, review F5):
- `REGION_BAKE_VERSION` was bumped by hand for K5, K7 and H1 changes; an erosion sprint changes K7 and would leave stale commits reading `ready`.
- Region bakes need a rivers-off mode (no H1 trench burn) for the mountain-base work (E2), without deleting river code (ADR 0129 point 3).

## What Changes
- `region_inputs_id` hashes the version constants of the stages (`region_stage_versions`: K5 `BAKE_KERNEL_VERSION`, H1 `H1_HYDRO_VERSION` (new, 1), the lakes, K7 `PASS2_KERNEL_VERSION`, `REGION_FRONT_VERSION` (new, the bake's own glue), `GRAPH_BUILD_VERSION` (new, the graph's construction), the graph layout and channel lines, C1 reader, coarse generator, L codec, commit format, `REGION_LATTICE_VERSION`). `REGION_BAKE_VERSION` is removed.
- `RegionSpec::rivers` and `bake-region --rivers on|off` (default `on`, `RIVERS_DEFAULT`): off gives K7 no channels and writes no graph; the ocean, lakes and basin tables stay. Off adds a word to `effective_inputs_id`; on adds nothing, so a bake with rivers is byte-equal to before (the fixture's commit folder was measured equal on 60a29ef48 and here). A tier-A tripwire pins the fixture's bytes with the versions: bytes that move while every version is as measured fail, naming the need to raise one.
- `H1_HYDRO_VERSION` and `GRAPH_BUILD_VERSION` have `pipeline_catalog` pins.
- `region_state_for(.., rivers)`; `region_state` and the editor use the default mode, so an off commit reads `stale` in the editor until E4 flips the default.
- The 4-region bench `digest/sprints/S-Erosion-1-regions.toml` (outside the repo).

## Impact
- Specs: GEN-177, WDEF-019, BUILD-078 modified; TEST-168 added.
- Code: `crates/cache/src/{region_bake,regions_file}.rs`, `crates/cache/examples/bake_regions.rs`, `crates/generators/src/bake/hydro.rs` (a constant), `crates/app/src/regionedit.rs`; tier-A tests in `crates/cache/tests/{region_bake,regions_file}.rs`.
