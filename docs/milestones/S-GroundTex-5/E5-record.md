# S-GroundTex-5 E5 record: M2 cuts (parked)
Row: E5 [ground-textures O5], mode P, lane spikes (order #243)
Final state: parked (owner, 2026-12-11: alpine option A; tap2 and biplanar dropped)
Research package: `spikes/m2-cuts/results/results.md` on `spike/e5-cuts` 3bcde64ee (the twin and the record); GPU cuts on `spike/e5-cuts-gpu` 3dd6dd4c0 (on E1's port)
## Criteria (the sprint's gate, set at the sprint's opening, 2026-12-10)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| E1 + E4 + E5 cost | num | all ground shading at most 2.5 ms at every pose (2026-12-10) | E1 alone 1.87-2.40 ms at 12 poses, alpine-30m 3.48; best cut (`one`) alpine-30m 2.58 before E4's share (RTX, 2026-12-11) | fail at alpine |
| D2's bars | num | REND-081 to 087 no worse on the twin (2026-12-10) | all three cuts keep them; biplanar improves REND-081 at 45 deg (worst plane 1.56 -> 1.505) | pass |

## The cuts on the RTX (paired deltas against E1, 13 baseline poses, one pass a variant, ground shading over the compiled-out frame, ms)
| Cut | Mean | Median | Range | 30 m poses | Over 2.5 ms |
|---|---|---|---|---|---|
| tap2 (a set under weight 0.5 reads its strongest tap) | +0.01 | +0.01 | -0.36 to +0.58 | -0.16 | 3 of 13 |
| biplanar (at most two planes) | +0.08 | +0.07 | -0.33 to +0.57 | -0.10 | 3 of 13 |
| one (tile1's upper bound: the second set never read) | -0.22 | -0.21 | -0.90 to +0.22 | -0.45 | 1 of 13 |
| tap2 + biplanar | +0.10 | +0.07 | -0.14 to +0.61 | -0.03 | 3 of 13 |

- tap2 and biplanar: no measurable gain (within the single-pass spread of about +-0.3 to 0.6 ms); dropped.
- `one` is the only lever; its product form is the per-tile one-material flag.

## The per-tile flag: next sprint's design (owner's direction, 2026-12-11)
- A one-material bit and the material index in free bits of the per-frame node word (`tile_refs[node].w`), not in the compact tile slot.
- Set by the plan on the CPU, conservatively: a tile is one-material only when no point of it can carry a second material weight over level 11's fade (0.03), so a mixed tile never loses a transition.
- Where the bit is set the shader skips `sm_mean` and the second set.
- Its saving re-measured with the full three-round interleaved REND-077 protocol (this record's `one` is one pass and an upper bound).
- The twin's share of one-material tiles: a 5-degree pad 100 % at 8 to 64 m tiles; REND-083's 20-50-degree ramp 48, 40, 33, 0 % at 8, 16, 32, 64 m.

## Owner's decision (2026-12-11)
- Alpine option A: REND-044 stays 2.5 ms; the alpine poses stay over until the per-tile flag (next sprint).
- tap2 and biplanar dropped.

## Found on the way
- E3's REND-087 on the decoded 1K pack failed with g = AO_mip x L (rock +2.76, scree +5.33 %); the attribution on the twin led to AO out of g (#2000; texture-pack design 5b).
- Flat rock drifts +8.8 % at 1 km in every variant (slope 0, outside REND-087's 30-degree bar): an input for E4's meso and macro layers.

## What stays on the branches
- `spike/e5-cuts` 3bcde64ee: the twin's switches (`PLANET_SPIKE_E5_CUT`, `PLANET_SPIKE_E5_PACK` for a decoded pack, `PLANET_SPIKE_E5_CLAMP` and `PLANET_SPIKE_E5_AO` for the REND-087 attribution), `ground_reqs e5-cuts`, the raw files and the RTX table (`spikes/m2-cuts/results/raw/`).
- `spike/e5-cuts-gpu` 3dd6dd4c0 (local branch on E1's port): `E5_CUT` in `m2.wgsl` from `PLANET_SPIKE_E5_CUT`.
- `spike/pack-ao` a18b40de8 (local): `PACK_AO_MODE=none|fold` in `pack-assets`, the attribution's packs.
- Not built: the per-tile flag.
