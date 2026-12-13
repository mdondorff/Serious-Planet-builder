# S-GroundTex-7 E3 record: material per-node pruning (SPIKE-165, parked)
Row: E3 [ground-textures O5], mode P, lane `slot-rd`
Final state: parked (lead early-park approval, 2026-12-13: Phase 1 static 3-entry ceiling saves only `-0.079 ms` at `0 B local`, leaving `alpine-30m` at `2.999 ms` vs `2.500 ms`; pending owner `D3`)
Branch & package: `spike/sgt7-e3-pruning` (`20fa1614`); results in `spikes/sm-node-pruning/results/results.md`; visual diff in `sgt7_e3_look_viewer.html` (artifact `a685e4f4.../sgt7_e3_look_viewer.html`)

## Criteria (set at S-GroundTex-7 open, 2026-12-13)
| Criterion | Class | Value | Result | Verdict |
|---|---|---|---|---|
| Cost | num | `alpine-30m <= 2.5 ms` (`REND-077`, 2026-12-13) | static 3-entry ceiling at `0 B local`: `3.078 -> 2.999 ms` (`-0.079 ms`, `-2.6%`); with `E2_HB` (`80 B local`): `3.380 -> 3.440 ms` (`+0.060 ms`, 300 m `-0.023..-0.076 ms`) | fail (early park) |
| Shader counts | num | `BUILD-093 <= 168 regs, 0 B local` (2026-12-13) | `base-nohb` and `ceil3-nohb`: `168 regs, 0 B local, 0 B stack` (`180,096 -> 176,384 B`, `-3,712 B`); `E2_HB=1` adds `+80 B local` (`sa: E5Sample` live across 2nd `e5_sample_f`) | pass (`nohb`) |
| Parity + fuzz + viewer | func | `0 px > 2/255` (13 poses) + CPU fuzz + `look-viewer` HTML diff | Phase 2 CPU interval pruning skipped on Phase 1 gate fail; `sgt7_e3_look_viewer.html` built comparing `base-nohb` vs `ceil3-nohb` (3 alpine poses) | parked (Phase 1 gate) |

## Phase 1 `shader-stats` Attribution (`fs_lit_atmo`, `SURFACE_MATERIAL=1`, RTX 3080 Ti, driver 621.01, naga 30.0.1)
| Variant | Hash | Regs | Local B | Binary B | Delta vs `base-nohb` |
|---|---|---:|---:|---:|---:|
| `base-nohb` (E1 fix+flag, `E2_HB` off) | `a2d251b1a43197a2` | 168 | 0 | 180,096 | 0 |
| `ceil3-nohb` (3 entries `{rock,scree,snow}`, 3 ch) | `3613c9102d7e09f8` | 168 | 0 | 176,384 | `-3,712` |
| `ceil3-nodrv` (+ explicit lazy `drv`/`chn` guard) | `faad26efbef1f776` | 168 | 0 | 176,640 | `-3,456` |
| `ceil3-nobr` (`ceil3` + `material_breakup = 0.5`) | `8c18cfb6d7f075fb` | 168 | 0 | 166,016 | `-14,080` |
| `oneset` (full `sm_mean`, M2 2nd set removed) | `f8ce8fa8765c8d02` | 168 | 0 | 151,552 | `-28,544` |
| `one-nohb` (`E1_ONE`, `E2_HB` off) | `37f213187a2efe7f` | 168 | 0 | 164,608 | `-15,488` |
| `base-hb` (E1 fix+flag + `E2_HB=1`) | `51c6f315a7311299` | 168 | 80 | 182,272 | `+2,176` |

## Findings
- **Why `sm-mean-cpu-note.md` overestimated the lever (`0.5–0.8 ms`):** `e1-ceilings.txt` (`PLANET_SPIKE_E1_ONE`, `-1.12..-1.30 ms`) set `ms.l0 = vec4(1,0,0,0)`, simultaneously dropping `sm_mean`, `material_breakup` (`-10,368 B`), and M2's second texture set fetch (`-28,544 B` at runtime). Pruning 6 of 9 entries, 17 of 21 responses, and 8 of 11 channels alone drops only `-3,712 B` (the driver already sinks `atlas_cells`/`tile_drivers`/`tile_channels`, verified by `ceil3-nodrv`) and saves `-0.079 ms` on `alpine-30m-midday`. Runtime per-node masks are strictly slower than static `ceil3` and cannot close the `0.50 ms` gap.
- **Earth v4 flag drop:** under `SCHEMA_VERSION = 4` (`snow` `slope_cos [0.55, 0.80]`, `grass`/`forest` split), the one-material flag covers `0 of 2,959` alpine-30m nodes (down from `429/2,959` on v3).
- **`E2_HB` spill quantified and handed to `slot-a`:** `E2_HB=1` on `spike/sgt6-e12-look` added `+80 B local` and `+0.302 ms` on `alpine-30m-midday` (`3.078 -> 3.380 ms`); `slot-a` refactored `ground_sets` to eliminate it.

## Recommendation for `D3` & Next Levers
- **Decision (`D3`):** keep per-node `sm_mean` pruning parked; do not port.
- **Next levers to attack `alpine-30m <= 2.5 ms`:** (1) `material_breakup` (`-10,368 B`, 24 hashes/px, used by all 3 alpine materials so never pruned by entry masks); (2) M2's second texture set (`-28,544 B`, single-layer flag or cheaper 2nd-set sampling).
- Owner's look: `sgt7_e3_look_viewer.html` (visual confirmation that `ceil3` drops valley materials while barely moving GPU time).
