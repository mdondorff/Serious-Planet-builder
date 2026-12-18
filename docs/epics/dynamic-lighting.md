# Epic: Dynamic lighting and practical GI
Created: 2026-12-11
Status: draft (cartographer, after Carbon's and Fable's reviews; for the owner)
Vision: the planet reads physically from noon to night and around local lights, with occluded sky light and one bounce, inside BUDG-002; one surface contract lights terrain, water and objects.
Unlocks: night play, game lights, lit rocks and plants, settlement night lights (M12).
Directions:
- lighting reads the surface outputs (diffuse albedo with L, REND-087; normal; roughness; f0), never the material function; AO is a fourth BC4 array of the pack, built here (REND-090);
- presentation data (ADR 0035); lights are plan data, camera-relative f32 in shaders (CON-03, CON-11);
- pre-exposure is a CPU function of the plan's lights (ADR 0048), never read back; moon, starlight and EV limits are body look data (ADR 0108);
- sky light: an irradiance table by altitude and sun angle, diffuse and roughness-filtered specular, times clipmap sky visibility (ADR 0085) and AO;
- water and the scale references (REND-036) receive the ground's terms; tower and block cast by a clipmap splat (ADR 0085);
- component-tested (P1-P5; `docs/design/dynamic-lighting-testability.md`).
Non-goals: hardware RT as the product path; layer 2 cascades (instancing epic); a radiance bounce; clouds; reflections; lightmaps; light placement (M12); post effects.
Exit signal: noon, sunset, twilight and night on the bench and the 4-region flight with 1,000 lights; no pop from orbit glow to near lights; no f16 underflow at night; BUDG-002 met on Rasierklinge; the owner's look.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | Bench, baseline, layer 1 in budget | layer 1 runs 1.6-5.4 ms on 8 of 13 poses | `lighting-bench` (furnace, canyon, light grid, shore, night, 300 km-2 m descent); layer 1 within REND-052 at every pose; budget ADR (GPU, CPU, frame-target bytes) | open |
| O2 | Night and exposure | fixed pre-exposure EV100 12: moonlight subnormal, starlight 0 | `pre_ev100 = clamp(EV_white - 6, -4, 12)` from the plan's lights; tier A: non-emitter writes normal in f16 over EV100 -11.3 to 17; the moon a second directional light, also in the sky passes | open |
| O3 | Architecture, BRDF, AO | unexecuted code cost 0.9-1.5 ms (REND-080); frame targets at 40 B/px (REND-020) | RTX spike: forward+ (clusters or per-node lists), deferred, hybrid, by terrain-to-lighting ms and net bytes, with instancing O2's load and foliage needs; ADR with one REND-020 delta incl. instancing O5; GGX + Lambert furnace within 1 %; AO array; REND-087 within 2 % | open |
| O4 | Local lights | camps to cities, ground to orbit | binning: 0 missed against f64, capped overflow, <= 0.5 ms on 1 thread at 1,000 (stress 4,000) lights; LOD near, mid, emissive far to 300 km, radiance across a handover within 5 %; water lit | open |
| O5 | Sky light and bounce | valleys read flat; dark sunset ambient (parking) | SPIKE-96's measures plus a horizon-pyramid candidate; irradiance table; bounce `(1 - V) x albedo x E`; sky specular | open |
| O6 | Near-light shadows, world, sign-off | the stack on real terrain | 8 (to 32) shadowed near lights by a finite clipmap march; 4-region flights at four times of day; BUDG-002; debug views; the owner's look | open |

## Open tensions and guardrails
- No lighting pass lands before layer 1 meets REND-052 at every pose; a shortfall comes out of headroom first.
- Budget ADR floors: objects >= 2.0 ms, headroom >= 1.0 ms; sky light in sky's 3.0 ms.
- No new frame target before O3's ADR amends REND-020.
- GPU binning needs a CON-03 amendment.
- Instancing O1-O2 run beside O1-O2; its O2 sets the budget ADR's vegetation line before O3.
- Golden rounds: O1 if a still changes, O2 (new night), O5 (every lit).
- Lights come from the plan and bench until M12.

## Sprint steering log
- 2026-12-11 | draft | Carbon's proposal, refined by the cartographer
- 2026-12-11 | revised | Carbon's and Fable's reviews; Fable's question round
- 2026-12-11 | revised | instancing O2 before O3
