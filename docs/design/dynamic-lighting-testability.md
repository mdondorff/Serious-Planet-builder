# Dynamic lighting: components, oracles and seams
Status: proposed design concept, non-binding (cartographer, 2026-12-11, after Carbon's and Fable's reviews; moved into the repo 2026-12-18). Epic: `docs/epics/dynamic-lighting.md`.
Binding versions live in each OpenSpec change's design and tasks; current values live in the specs (ADR 0055). Rules P1-P5 as in `ground-textures-testability.md`. Numbers checked against main on 2026-12-18 (dbb16468a); re-check before a sprint takes a row.

## 1. Components
| # | Component | Interface | Oracle (cheapest tier) | Debug view | Outcome |
|---|---|---|---|---|---|
| LC1 | lighting bench | `test-render --scene lighting-bench`: furnace, canyon (V-valley), light grid, shore, night, 300 km-2 m descent | fixture hashes; a uniform-sky override carried by the plan (CON-03) | calibration overlay | O1 |
| LC2 | surface contract | albedo (no L folded in), REND-091's direct-light diffuse ratio, normal, roughness, f0, AO; ambient and GI never take the ratio; consumers: terrain, water, scale references (their sun term into `sun-direct`), instances (thin foliage), far layer | AO array round trip; the direct-light ratio equals REND-091's through the contract, ambient unchanged (B) | per channel | O3 |
| LC3 | BRDF | GGX + Lambert x (1 - F), sun and sky | furnace within 1 %; f64 twin via compute entries (REND-025) | direct, sky, specular | O3 |
| LC4 | sky visibility and bounce | clipmap heights, normal, albedo, irradiance table | CPU brute-force visibility (p99 < 0.1, A); bounce f64 twin; temporal within 1/255 (REND-050 form) | V, bounce | O5 |
| LC5 | light lists | plan lights in; clusters or per-node lists out | f64 reference: every assigned light present (extras allowed), overflow counted (A); cost at 4,000 lights | lights per cluster or node | O4 |
| LC6 | near-light terrain shadows | finite clipmap march toward the light (REND-049 DDA); a per-pixel cap on overlapping shadowed lights; terrain and max-height splats only | receivers within the clipmap's 1 m level-0 texel, visibility within 0.02 on a wall stamp and on splatted boxes (REND-049 pattern); a light beside a splat is not extinguished by its own splat (lights under overhangs wait for M12's local shadow atlas); the cap holds at a city crossing | per-light visibility, lights per pixel | O6 |
| LC7 | exposure and night | `pre_ev100` from the sun, moon and sky at the camera (never distant local lights), look-data limits; histogram; moon; starlight; pre-exposed atmosphere tables (`sky_view`, `ap_volume`, haze) | f16 round trip per regime, night EV100 -11.3 to +15.1 and day +1.3 to +17: no non-emitter write below 2^-14 in terrain targets or atmosphere tables, steps < 1 % (A); EV ramp monotone; the viewer's solar scaling kept | EV false colour | O2 |
| LC8 | world integration | plan-carried lights; the 4-region flight | 1 m altitude jitter < 0.25 px far from the origin (CON-11, C) | composite and perf overlay | O6 |

## 2. Design seeds
- Pre-exposure (Earth look data, proposal): `pre_ev100 = clamp(EV_white(E) - 6, -4, 12)`, `EV_white(E) = log2(8 E / pi)`, E from the directional lights and sky ambient at the camera; other bodies set their own offset and limits (ADR 0108); also full-moon ground EV100 -3.0 (0.25 lux), starlight 0.002 lux, `min_ev100 = -6`, histogram axis -14 to +20 (proposal, ADR 0108 look data).
- Bounds (`written = 2^(EV100 - pre) / 9.6`): f16 normal floor at pre - 10.74; flush to 0 below pre - 21.74; the 60,000 clamp at pre + 19.14. Floor -4 keeps the moon's disk (EV100 14.3) under the clamp; ceiling 12 keeps today's midday.
- Goldens and stills run `LitPlan::fixed`; only the viewer adapts.
- Night: the atmosphere tables are Rgba16Float in scene units (1.0 = 126,600 lux) and multiplied by the pre-exposure factor only in `sky-composite`; a moonlit sky (about 2e-8 to 1e-7) flushes or lands in a few subnormal steps, so O2 writes them pre-exposed; that also updates `sky-composite`'s debug views 3 and 4 and the atmosphere oracle.
- Moonlit terrain shadows: layer 1's march is idle at night; O2 points it at the moon; the switch at twilight resets the shadow's temporal history.
- Bounce `(1 - V) x albedo x E` with E and albedo from the surrounding sunlit ground, never the local albedo under unshadowed sun in a shadowed canyon; layer 2 cascades belong to the instancing epic; the F7 tower and block cast by a clipmap splat (ADR 0085 point 8).
- Light targets (proposal): 8 shadowed near lights (ceiling 32), 1,000 mid lights (stress 4,000), emissive far to 300 km.

## 3. Seams and costs to watch
- REND-020's fixed allowance is 32 MiB (LUTs about 0.5 MiB); O3's one delta reserves instancing O5's cascade bytes (est. 24 MiB) without waiting for O5.
- `cargo xtask shader-stats` (ADR 0142) gives each variant's registers before an RTX run; `fs_lit_atmo` is at 168 registers, 0 B local (REND-091 record).
- REND-094's per-tile one-material flag changes the ground's cost baseline that O1's budget ADR measures.
- O6's flights run through `flight-replay` (BUILD-094).
- Local shadows of objects and overhangs need a local shadow atlas (M12); the light description keeps a shadow-handle seam.
- Deferred retires `sun-direct` (8 B/px) and `shadow-apply`; a G-buffer of 8-12 B/px nets 0-4 B/px over the cap (est.).
- CPU clusters: naive est. 10-30 ms at 4,000 lights; range insertion est. 0.2-0.5 ms.
- Per-node lists: a 4 B offset and count in the node record (est.); rebuilt when lights or the node set change.
- Thin foliage needs a two-sided or transmission term in the contract before O3 fixes its layout (instancing O2 measures backlit blades).
- Overhangs, bridges and props get no clipmap sky visibility; screen-space AO is a later seam.

## 4. Open questions (2026-12-18)
| # | Question | Recommendation |
|---|---|---|
| Q1a | layer 1 over its budget | REND-052 1.5 -> 2.0 ms and BUDG-002 headroom 2.6 -> 2.1 ms by spec change; the rest by the march's quality ladder |
| Q1b | O1's budget ADR floors | objects >= 2.0 ms with a provisional vegetation reserve that instancing O2 locks before O3, headroom >= 1.0 ms, sky light <= 0.3 ms inside sky and weather |
| Q3 | hardware RT GI | parked with a trigger line in `docs/parking.md` |
| Q6 | golden rounds | at most three: O1 if a still changes, O2 (new night), O5 (every lit) |
| M2 | the layer-1 gate's poses | REND-052's own set and the non-alpine ground-baseline poses; alpine reported |
| M3 | light units | scene units in the plan, lumens in authoring (O4's ADR) |
| M4 | the night look | a numerical gate in O2; the look at O6 |
