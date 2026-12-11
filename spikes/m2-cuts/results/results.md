# M2 cuts (S-GroundTex-5 E5)
Status: measured (twin and RTX done 2026-12-11); the record closes with the lead's and the owner's decisions
Row: E5, P, spikes lane; branch `spike/e5-cuts` (from `spike/e5-methods` f1c21f5bc), never merged
Question: which of three cost cuts of M2 keep D2's bars, and what each saves on the ported path (E1 + E4 + E5 at most 2.5 ms at every pose)
Constraints: the twin (`ground_reqs`) for REND-081 to 087, level 11, BC7 off; the GPU cost only on E1's ported function (lead, 2026-12-11); park after 2 lane-days (2026-12-12 night) with this record

## The cuts (switch `PLANET_SPIKE_E5_CUT`, a comma list)
| Cut | Rule (twin, `e5.rs`) |
|---|---|
| `tap2` | a set under blend weight 0.5 reads its strongest hex tap alone; faded in over its weight 0.5 -> 0.4 (no step where two sets cross 0.5) |
| `biplanar` | the third plane's cosine becomes the plane weights' floor: at most two planes, each fading out continuously |
| `tile1` | a tile whose every point has a second material weight under 0.03 (level 11's fade) reads one set; exact by construction |

## The twin's bars (raw: `raw/<variant>-<bar>.txt`; base = level 11 as E3 left it, identical to E3's `e3-l11-*` files)
| Bar | base | `tap2` | `biplanar` |
|---|---|---|---|
| REND-081 stretch at 45 deg, worst plane / weighted mean | 1.560 / 1.446 | n/a (one set) | 1.505 / 1.432 (better) |
| REND-082 repetition | as E3 | n/a | identical |
| REND-084 crests, 24 M2 cases: share / max over 1.2 x / contrast | 0 / 5 / 0 | n/a | 0 / 5 / 0 |
| REND-085 bedding | as E3 | n/a | within 0.002 |
| REND-086 seam | as E3 | n/a | identical |
| REND-087 single sets, 30 deg, 1 km | rock +1.94, grass +1.01, scree +0.63, soil +0.63, snow +0.03 % | identical | identical |
| REND-087 rock + grass, shader rule (length-preserving), 1 km / 64 m | -0.45 / -3.65 % | identical | identical |
| REND-087 rock + grass, normalised with break-up, 1 km / 64 m | -5.71 / -9.80 % | -5.86 / -9.88 % | identical |
| `tap2`'s 2 mm step, p99.9 at grass 0.1 / 0.2 / 0.3 / 0.4 / 0.5 (relative) | 1.617 / 1.285 / 1.121 / 0.977 / 0.943 | 1.617 / 1.289 / 1.137 / 0.995 / 0.943 | identical |

- REND-083 reads the weights only: no cut changes it.
- `tap2`'s step tail grows at most 1.8 % (grass 0.4); the 2 mm step is mostly the textures' own micro-relief, so a hex-cell edge of the one-tap set is not seen above it.
- `tile1`'s share of one-material tiles (second weight under 0.03 at every 0.5 m point, break-up at a 0.5 m footprint):

| Ground | 8 m | 16 m | 32 m | 64 m |
|---|---|---|---|---|
| pad 5 deg | 1.00 | 1.00 | 1.00 | 1.00 |
| ramp 20 -> 50 deg over 200 m | 0.48 | 0.40 | 0.33 | 0 |

- Not a cut's effect: flat rock drifts +8.8 % at 1 km in every variant (E3's slope-0 row; E3's gate read the 30-degree rows).

## The RTX window (2026-12-11 04:52-06:25; `raw/rtx/`: table.txt, driver.txt, per variant and region JSON)
- Code: `spike/e5-cuts-gpu` 3dd6dd4c0 on crusader's `change/material-port` ba94aad7f (E1's port), `PLANET_SPIKE_E5_CUT` into m2.wgsl's `E5_CUT`; the default draws E1 unchanged (oracle_m2 passes; TEST-232's sources validate with every cut).
- Measure: crusader's E1 timing (`e1_run.py`): `cargo xtask perf stream ground-baseline`, the 13 baseline poses, the function on, the 1K pack (`library/packs/ground-1024`); `material_map` = the product frame minus the frame with the ground shading compiled out (REND-044's share). One pass a variant.
- `one` is tile1's upper bound: the port already skips the second set where its weight is 0 per fragment; a real per-tile flag needs a per-node bit from the plan (CPU), a design step, not a spike edit.

| Pose | e1 | tap2 | biplanar | one | tap2+biplanar |
|---|---|---|---|---|---|
| alpine-300m-midday | 2.40 | 2.60 | 2.57 | 2.19 | 2.58 |
| alpine-300m-sunset | 2.13 | 2.71 | 2.70 | 2.35 | 2.74 |
| alpine-30m-midday | 3.48 | 3.12 | 3.16 | 2.58 | 3.36 |
| hills-300m-midday | 2.08 | 2.00 | 2.16 | 1.87 | 2.15 |
| hills-300m-sunset | 2.04 | 2.04 | 2.14 | 1.89 | 2.19 |
| hills-30m-midday | 1.99 | 2.05 | 1.97 | 1.78 | 2.09 |
| piedmont-300m-midday | 1.94 | 1.95 | 1.92 | 1.80 | 2.06 |
| piedmont-300m-sunset | 1.87 | 1.91 | 1.98 | 1.78 | 2.04 |
| piedmont-30m-midday | 2.30 | 2.09 | 2.35 | 1.96 | 2.33 |
| coast-300m-midday | 2.00 | 2.01 | 2.07 | 1.78 | 2.02 |
| coast-300m-sunset | 1.92 | 2.04 | 2.14 | 1.86 | 1.99 |
| coast-30m-midday | 2.03 | 1.88 | 1.94 | 1.68 | 1.89 |
| coast-300m-west | 2.01 | 1.95 | 2.17 | 1.77 | 1.99 |

| Variant | Mean delta vs e1 | Median | Range | At the 30 m poses | Over 2.5 ms |
|---|---|---|---|---|---|
| e1 | - | - | - | - | 1 of 13 |
| tap2 | +0.01 | +0.01 | -0.36 to +0.58 | -0.16 | 3 of 13 |
| biplanar | +0.08 | +0.07 | -0.33 to +0.57 | -0.10 | 3 of 13 |
| one | -0.22 | -0.21 | -0.90 to +0.22 | -0.45 | 1 of 13 |
| tap2+biplanar | +0.10 | +0.07 | -0.14 to +0.61 | -0.03 | 3 of 13 |

- tap2 and biplanar: no measurable gain (within the single-pass spread of about +-0.3 to 0.6 ms).
- `one`: the only lever (-0.22 ms mean, -0.45 ms at the 30 m poses); its product form is the per-node one-material flag (the design step above).
- The gate (E1 + E4 + E5 at most 2.5 ms at every pose) misses at alpine: alpine-30m 3.48 ms with E1, 2.58 ms with `one`, before E4's up to 0.4 ms; alpine-300m-midday 2.40 ms + E4. The other 11 poses: e1 1.87-2.30 ms. The miss goes to the owner as a decision (lead, 2026-12-11).
- M2 against L11 (E3's gate row): E1's port 1.87-3.48 ms of all ground shading over the compiled-out frame; L11 (S-GroundTex-4 E3) M2 alone 2.52-5.98 ms over the function-off frame: no slower, on different bases.

## E3's REND-087 on the decoded 1K pack, and its attribution (2026-12-11; the twin, 30 deg, 30,000 points; `raw/pack1024-*`, `raw/attr-*`)
- The twin reads a BUILD-092 pack (`PLANET_SPIKE_E5_PACK`): BC7 albedo, BC5 normal (stereographic) x g, BC5 roughness; every level decoded with bcdec_rs as the GPU reads it.
- Attribution switches on the PNG twin: the mip-0 unit clamp (`PLANET_SPIKE_E5_CLAMP=1`), AO folded into the vector at mip 0 (`PLANET_SPIKE_E5_AO=1`), the pack's per-level g = AO_mip x L (`=2`); pack variants from `pack-assets` with `PACK_AO_MODE=none|fold` (spike branch `spike/pack-ao`, not product).

| 1 km, % | PNG twin (L11) | + clamp | + AO at mip 0 | + clamp + pack's g | pack (product) | pack, AO out of g | pack, AO folded |
|---|---|---|---|---|---|---|---|
| Rock030 | 1.94 | 1.87 | 2.41 | 2.61 | 2.76 | 1.78 | 2.07 |
| Gravel026 | 0.63 | 0.62 | 1.81 | 5.30 | 5.33 | 1.05 | 1.83 |
| Grass004 | 1.01 | 1.01 | 1.85 | 2.84 | 1.98 | -0.70 | 1.38 |
| Ground037 | 0.63 | 0.63 | 1.03 | 1.00 | 1.02 | 0.76 | 1.01 |
| Snow006 | 0.03 | 0.03 | 0.13 | 0.21 | -0.41 | -0.43 | -0.40 |
| rock + grass, shader rule | -0.45 | -0.47 | -0.50 | +1.04 | -0.98 | -0.97 | -1.11 |

- The cause: the pack's g = AO_mip x L (each level's mean AO times its normals' length). The mip-0 clamp is neutral; BC compression adds +0.15 (rock) and +0.03 (scree) points.
- Fails REND-087 (at most 2 %): the product pack (rock, scree) and AO folded (rock +2.07). AO out of g (g = L) passes every set at 1 km and at 64 m (rock +1.92 %).
- Proposed (REND-090, for the lead and the owner): g = L, AO kept out of the normal's length; the look change (no AO near) needs the owner's look.

## Decisions (owner, 2026-12-11) and the per-tile flag's design note
- tap2 and biplanar dropped (no measurable gain); alpine: option A (REND-044 stays 2.5 ms; alpine over until the per-tile flag, next sprint).
- AO out of g (REND-090, E3): `rough_ao` BC5 with g = L (texture-pack design 5b).
- The per-tile one-material flag (the owner's direction): a one-material bit and the material index in free bits of the per-frame node word (`tile_refs[node].w`), not in the compact tile slot; set by the plan on the CPU, conservatively (one-material only when no point of the tile can carry a second material weight over level 11's fade of 0.03), so a mixed tile never loses a transition; where the bit is set the shader skips `sm_mean` and the second set; its saving re-measured with the full three-round interleaved REND-077 protocol (this window's `one` is one pass and an upper bound).

## Reading
- All three cuts keep D2's bars on the twin; `biplanar` slightly improves REND-081.
- On the RTX only `one` pays; tap2 and biplanar show no measurable gain.
