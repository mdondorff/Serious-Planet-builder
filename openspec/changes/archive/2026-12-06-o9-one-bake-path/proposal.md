## Why
S-Erosion-8 E3 part 1 (O9, one bake path): the K1-K8 wiring audit (`lanes/digest/o9-probe/k1-k8-wiring-audit.md`) found values the production region bake takes from literals or `Default`: the body word of H1's identities (`HydroParams::default().body = 0`), the sea level `0.0` at seven sites and in `K7Params::standard`, the Earth height bounds under a bare name, and the wrappers that default K5's drivers under the names `solve_rounds` and `gather`.

## What Changes
- `RegionSpec` gains `body` and `sea_level_m`; the sites of the region bake read them (the outlets of the rounds and of H1, the rounds' carve (`region_carve_params`), the land tests, K7); `RegionSpec::of_definition` takes them from the definition (the planet's body, its sea); `RegionSpec::hydro_params()` is the one place H1's parameters are made (`HydroParams::EARTH`, `earth_of_body`).
- `HEIGHT_BOUNDS` becomes `EARTH_HEIGHT_BOUNDS`, a named preset value (ADR 0108).
- `solve_rounds` and `gather` become `solve_rounds_uniform` and `gather_uniform`; BUILD-088's scan fails when a production source outside a short list names a silent default.
- The default bake keeps its bytes: the planet's body is 0 and the datum 0 m; no stage version moves. A commit baked from a definition with a sea other than 0 read the sea as 0 before this change and reads `ready` until rebaked (accepted: the stage version stays so that the default's commits stay ready).
- A body other than the planet is refused by `RegionSpec::check`: the commit spec records no body and the readers (`lake_read`, `graph_feed`) rebuild the basin key with body 0.
- GEN-212, TEST-198 and BUILD-088 (added); GEN-175's wording: the heights are above the datum of the base.

## Impact
- Specs: GEN-212 (generator-pipeline), TEST-198 (testing), BUILD-088 (build-tooling); GEN-177 unchanged.
- Code: `generators` (`bake::hydro`, `bake::round`, callers), `cache` (`region_bake`, `regions_file`), `xtask` (`silentdefault`), the `RegionSpec` literals of `app`, tests and examples.
- Not changed: K5's drivers on the region path (S-Erosion-8 E1, GEN-211), the legacy chain's removal (E3 part 2, after E2, E1 and the owner's fill decision).
- Whether two bodies can share keys today: no. The world's body is in every key (`StoreParams.body`, `body_params_hash128`) and the planet is the only body a region bake takes; the latent defect was that a bake of another body would have hashed the ids of its lakes and segments with the planet's word 0.
