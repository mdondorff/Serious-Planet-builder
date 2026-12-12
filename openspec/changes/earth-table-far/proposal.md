## Why
- D2's far look (S-GroundTex-5): with the material function on, the far ground lost today's climate zones; the attribution (lanes/digest/sprints/S-GroundTex-5/d2-far/attribution.md) traced it to the Earth preset's rule, not the far fade, the liquid term or the pack.
- The preset has no forest material and switches sand to grass over 200-500 mm a year; today's climate albedo (ADR 0039, REND-026) blends desert to vegetation over 250-900 mm and darkens to forest over 1000-2200 mm.
- The owner chose option 3 (the rule fixed at the source) as side track S5 (owner, 2026-12-11).

## What changes
- WDEF-021's Earth preset: grass and sand on today's 250-900 mm ramp, grass falling over 1000-2200 mm, a forest substrate (id 10) rising over 1000-2200 mm, and snow's overlay on today's line (from -1 C, full at -8 C; the owner, 2026-12-12) with today's slope response (`slope_cos` [0.55, 0.80, inf, inf]).
- WDEF-002: schema version 4; the step from 3 writes the version-3 preset into every body of the file that has no table (WDEF-021's rule for a preset change), so a version-3 world keeps its look.
- LOOK-015: the forest default appearance (today's forest albedo 0.045, 0.075, 0.03; grass's roughness); sand's default albedo moved half way toward today's desert (0.58, 0.50, 0.36 -> 0.48, 0.39, 0.27; the owner, 2026-12-12).
- LOOK-016: forest's default set is `Grass004` (the pack has no forest set: near the camera forest draws Grass004's luminance and normals in forest's colour).
- TEST-224: the world-def tests cover both presets, the step from 3 and the version-4 fixture.
- REND-091 (option (b), if the owner takes it; the lead 2026-12-12): the second set's fade over [0.32, 0.35] of its blend share (was [0.03, 0.06]). The version-4 ramps mix sand and grass over wide areas, so two sets were sampled almost everywhere there: ground shading at hills-30m-midday 1.92 ms (main), 2.55 ms (S5), 2.11 ms with the cut, past E1's 2.5 ms gate without it (`lanes/digest/sprints/S-GroundTex-5/s5-cost/variants.md`). The CPU twin's `FADE_LO`/`FADE_HI` follow; a tier-A test ties the shader's literals to them; TEST-232's derived bounds follow the fade's slope (`w2 f'` at most 17.5: the derivative term 56 in place of 12, the own-sums bound 3e-6 in place of 1e-6).
- Repro bundles record WDEF-022's material hash: a bundle recorded on a seed-built world before this change reports the moved hash on replay (CON-19); no store or cache key holds it, so stores open as before.
- No look schema bump: the look file gains no key (LOOK-002's rule raises the version for keys and tables); a look file that does not list sand or forest takes the new defaults.
- `crates/app/data/m9r2.world.toml` (the bundled world the editor opens) is rewritten as version 4 without a table, so it takes the new preset (the owner's choice); its definition and base hashes do not move (the table is beside the nodes), so it still opens its store.

## Expected golden changes:
- none on main's goldens (no golden draws the material function with the Earth preset on; S-GroundTex-5 D2 golden dry list); TEST-235's pending first goldens are rendered after this change (the lead, 2026-12-11).

## Impact
- crates/world-def (preset, schema 4, migration step, tests, a v4 fixture), crates/frame (look defaults), crates/app/data/m9r2.world.toml, specs world-definition, look, renderer and testing.
- Cost: the generated `sm_mean` gains a 10th entry: REND-077's non-alpine cost of at most 2.5 ms is checked (shader stats, then one paired run in a window from the lead).
