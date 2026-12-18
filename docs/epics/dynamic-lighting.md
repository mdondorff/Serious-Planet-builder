# Epic: Dynamic lighting and practical GI
Created: 2026-12-11
Status: draft (cartographer, 2026-12-18)
Vision: the planet reads physically from noon to night and around local lights, with occluded sky light and one bounce, inside BUDG-002; one surface contract lights terrain, water and objects.
Unlocks: night play, game lights, lit rocks and plants, settlement night lights (M12).
Directions:
- lighting reads the surface outputs (albedo, normal, roughness, f0, AO; REND-091's diffuse ratio on direct sun only), never the material function; AO is a fourth BC4 array of the pack (REND-090);
- presentation data (ADR 0035); lights are plan data, camera-relative f32 in shaders (CON-03, CON-11);
- pre-exposure is a CPU function of the sun, moon and sky at the camera (ADR 0048), never read back; its limits are body look data (ADR 0108); atmosphere tables are written pre-exposed;
- sky light: an irradiance table times clipmap sky visibility (ADR 0085) and AO;
- water and the scale references (REND-036) receive the ground's terms; tower and block cast by a clipmap splat;
- component-tested (P1-P5; `docs/design/dynamic-lighting-testability.md`).
Non-goals: hardware RT as the product path; layer 2 cascades (instancing epic); local shadows of objects and overhangs (M12); a radiance bounce; clouds; reflections; light placement (M12).
Exit signal: noon, sunset, twilight and night on the bench and the 4-region flight with 1,000 lights; no pop from orbit glow to near lights; no f16 underflow at night; BUDG-002 met on Rasierklinge; the owner's look.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | Bench, layer 1 in budget | layer 1 over REND-052 at 8 of 13 poses | `lighting-bench`; layer 1 within REND-052 at every pose; budget ADR with a provisional vegetation reserve | open |
| O2 | Night and exposure | pre-exposure fixed at EV100 12: moonlit sky and starlight underflow f16 | pre-exposure from look data; tier A: terrain and atmosphere writes normal in f16 over the night and day ranges; the moon a directional light in every pass, layer 1 marching toward it | open |
| O3 | Architecture, BRDF, AO | dead code costs 0.9-1.5 ms (REND-080); targets at 40 B/px (REND-020) | spike: forward+ (clusters or per-node lists), deferred, hybrid, with instancing O2's load and foliage needs; `shader-stats` before RTX runs; ADR with one REND-020 delta reserving instancing O5's bytes; furnace within 1 %; AO array | open |
| O4 | Local lights | camps to cities, ground to orbit | binning: 0 missed against f64, capped overflow, <= 0.5 ms on 1 thread at 1,000 (stress 4,000); LOD to 300 km, a handover within 5 %; water lit | open |
| O5 | Sky light and bounce | valleys read flat | sky visibility measures; irradiance table; bounce from surrounding sunlit albedo; sky specular | open |
| O6 | Near-light shadows, sign-off | the stack on real terrain | 8 (to 32) shadowed lights on terrain and splats, capped per pixel, in a GPU budget; flights at four times of day (`flight-replay`); BUDG-002; the owner's look | open |

## Open tensions and guardrails
- No lighting pass lands before layer 1 meets REND-052; a shortfall comes out of headroom first.
- Budget ADR floors: objects >= 2.0 ms, headroom >= 1.0 ms; instancing O2 locks the vegetation line before O3.
- No new frame target before O3's ADR; GPU binning needs a CON-03 amendment.
- One lane at a time (lead model, 2026-12-16); instancing O1-O2 before O3.
- Golden rounds: O1 if a still changes, O2, O5.

## Sprint steering log
- 2026-12-11 | draft | Carbon's proposal, refined by the cartographer
- 2026-12-18 | revised | Fable's and Carbon's reviews; instancing order
