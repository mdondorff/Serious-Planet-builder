# SPIKE-165 results: material function per-node pruning (S-GroundTex-7 E3, ground-textures O5)

Opened: 2026-12-13
Exit: S-GroundTex-7 E3 (mode P, lane `slot-rd`, branch `spike/sgt7-e3-pruning` @ `20fa1614`)
Status: **parked** (early park approved by lead on 2026-12-13 after Phase 1 ceiling gate failed; pending owner `D3`)
Question: Does exact CPU interval per-node pruning of `sm_mean` and `sm_drivers` (`sm-mean-cpu-note.md`) bring `alpine-30m-midday` from `2.92-3.08 ms` to `<= 2.50 ms` at `<= 168 regs, 0 B local`?
Hypothesis: Pruning 9 Earth entries (~21 responses, 11 channels) down to alpine's 2-4 live entries and ~3 used channels saves `0.5-0.8 ms` (`sm-mean-cpu-note.md`, inferred from `PLANET_SPIKE_E1_ONE`'s `-1.12..-1.30 ms`).
Constraints: `REND-044` (`material_map <= 2.500 ms`), `BUILD-093` (`<= 168 regs, 0 B local`), `CON-14`/`CON-28` exact parity (`0 px > 2/255`), Mode P firewall (`spike/*` only).
Out of scope: Modifying `material_breakup` or M2's 2nd texture set sampling, production porting, lighting, instancing.
Evaluation (quantitative): `BUILD-093` `shader-stats` (`fs_lit_atmo`, `SURFACE_MATERIAL=1`) and `REND-077` 3-round RTX timing (`ground-baseline`, 1440p, `ground-1024`, RTX 3080 Ti) comparing `base-nohb` vs `ceil3-nohb` (and `base-hb` vs `ceil3-hb`).
Evaluation (visual): `sgt7_e3_look_viewer.html` (`960x540` lit M2 stills across 3 alpine poses comparing `base-nohb` vs `ceil3-nohb`, proving `ceil3` ran on GPU).
Falsifier: If a cheap static 3-entry alpine ceiling (`ceil3`: `{rock, scree, snow}`, 4 responses, 3 channels) cannot approach `<= 2.50 ms` at `0 B local`, park early without building exact runtime per-node masks.
Code location: `origin/spike/sgt7-e3-pruning` (`20fa1614`).
Finding: Static 3-entry pruning (`ceil3-nohb`, `168 regs, 0 B local`, `-3,712 B` ISA) saves only `-0.079 ms` (`-2.6%`) on `alpine-30m-midday` (`3.078 -> 2.999 ms`, `+0.499 ms` over budget). `PLANET_SPIKE_E1_ONE`'s `-1.30 ms` actually came from `material_breakup` (`-10,368 B`) and M2's 2nd set fetch (`-28,544 B`). Also caught `E2_HB`'s `+80 B local` (`+0.302 ms`) spill and Earth v4's `0/2,959` alpine flag drop.
Decision: reject (park): do not implement CPU interval per-node pruning of `sm_mean`; even an ideal static 3-entry ceiling saves only `-0.079 ms` at `0 B local` on `alpine-30m-midday`, leaving `2.999 ms` against the `2.500 ms` budget
Research-Review: READY 20fa1614 (re-verified on docs PR)

## Question, Hypothesis, and Falsifier
- **Question:** Does exact CPU interval per-node pruning of `sm_mean` and `sm_drivers` (dead entries, saturated responses, unused driver channels; `sm-mean-cpu-note.md`) bring `alpine-30m-midday` from `2.92–3.08 ms` to `<= 2.50 ms` at `<= 168 regs, 0 B local`?
- **Hypothesis (`sm-mean-cpu-note.md`):** Because `PLANET_SPIKE_E1_ONE` saved `1.12–1.30 ms` on alpine (`e1-ceilings.txt`), pruning 9 Earth entries (~21 responses, 11 channels) down to alpine's 2–4 live entries and ~3 used channels should save `0.5–0.8 ms` (`2.96 -> 2.2–2.5 ms`).
- **Phase 1 Ceiling Gate (falsifier, before any CPU interval work):** Evaluate a cheap static 3-entry ceiling (`ceil3`) keeping only alpine's 3 dominant entries (`rock`, `scree`, `snow`: 4 of 21 responses, 3 of 11 channels `{slope_cos, temperature_c, breakup}`, skipping `drv`, `chn`, `liquid`, `lake`) everywhere (wrong pixels on purpose). If even `ceil3` cannot beat `2.50 ms` (or comes nowhere close), park early instead of building exact per-node masks (which are strictly slower than a static 3-entry shader).

## Shader-Stats Attribution (`BUILD-093`, `fs_lit_atmo`, `SURFACE_MATERIAL=1`)
Measured on `NVIDIA GeForce RTX 3080 Ti Laptop GPU` (vendor `0x10de`, driver `621.01`, Vulkan `1.4.357`, `naga 30.0.1`, SPIR-V `1.6` as `wgpu-hal 30`; VS constant at `116 regs, 0 B local, 0 B stack, 42,112 B`). Full table in `shader-stats.txt`.

| Variant | Hash | Regs | Local B | Binary B | Delta vs `base-nohb` | What changes |
|---|---|---:|---:|---:|---:|---|
| `base-nohb` | `a2d251b1a43197a2` | 168 | 0 | 180,096 | 0 | E1 spill fix + flag, `E2_HB` off (9 entries, 21 responses, 11 ch) |
| `ceil3-nohb` | `3613c9102d7e09f8` | 168 | 0 | 176,384 | **-3,712** | 3 alpine entries `{rock,scree,snow}`, 4 responses, 3 ch (`drv`/`chn`/`liquid`/`lake` omitted) |
| `ceil3-nodrv` | `faad26efbef1f776` | 168 | 0 | 176,640 | -3,456 | `ceil3` + explicit lazy `drv`/`chn` guard (proves driver already sinks `drv`/`chn`) |
| `ceil3-nobr` | `8c18cfb6d7f075fb` | 168 | 0 | 166,016 | **-14,080** | `ceil3` + `material_breakup = 0.5` (**break-up alone = `-10,368 B`**) |
| `oneset` | `f8ce8fa8765c8d02` | 168 | 0 | 151,552 | **-28,544** | Full `sm_mean` + break-up, M2 2nd set `e5_sample_f(b.second)` compiled out |
| `one-nohb` | `37f213187a2efe7f` | 168 | 0 | 164,608 | **-15,488** | `E1_ONE` (`E2_HB` off): no `sm_mean`/`breakup`, M2 2nd set skipped at runtime |
| `base-hb` | `51c6f315a7311299` | 168 | **80** | 182,272 | +2,176 | E1 fix + flag + `E2_HB=1` (`sa: E5Sample` live across 2nd `e5_sample_f` spills 80 B) |
| `ceil3-hb` | `fd1c5b69167fb77f` | 168 | **80** | 178,560 | -1,536 | `E1 + E2_HB=1 + ceil3` (`-3,712 B` vs `base-hb`) |

## REND-077 RTX Timing (`ground-baseline`, 2560×1440, `ground-1024`, 3 rounds × 41 frames)
Full tables in `rtx-timing.txt`. Budget: `material_map <= 2.500 ms` (`REND-044`).

### 1. Clean `0 B local` pair (`alpine-30m-midday`, `E2_HB` off, 0 flagged spreads)
| Variant | `terrain` med | `terrain_no_material` med | `material_map` med (p95 / spread) | Delta vs `base-nohb` |
|---|---:|---:|---:|---:|
| `base-nohb` (`0 B local`) | 5.303 ms (4.3%) | 2.212 ms (1.7%) | **3.078 ms** (3.261 / 6.6%) | 0.000 ms |
| `ceil3-nohb` (`0 B local`) | 5.192 ms (2.0%) | 2.222 ms (2.5%) | **2.999 ms** (3.186 / 4.3%) | **-0.079 ms (-2.6%)** |

### 2. E1 + `E2_HB=1` pair (`80 B local` spill, all 3 alpine poses)
| Pose | `base-hb` `material_map` | `ceil3-hb` `material_map` | Delta | `terrain` (`base -> ceil3`) |
|---|---:|---:|---:|---:|
| `alpine-300m-midday` | 2.674 ms (3.4%) | 2.598 ms (1.1%) | **-0.076 ms** | 4.560 -> 4.550 ms |
| `alpine-300m-sunset` | 2.651 ms (2.9%) | 2.628 ms (4.2%) | **-0.023 ms** | 4.568 -> 4.646 ms |
| `alpine-30m-midday` | 3.380 ms (8.1%) | 3.440 ms (16.9% *) | **+0.060 ms** | 5.643 -> 5.730 ms |

## Root-Cause Attribution (Why the Hypothesis Failed)
1. **`e1-ceilings.txt` (`PLANET_SPIKE_E1_ONE`, `-1.12..-1.30 ms`) conflated three separate costs:** setting `ms.l0 = vec4(1,0,0,0)` skipped (a) `sm_mean` + driver reads, (b) `material_breakup` (24 hashes across 3 planes × 2 octaves, **`-10,368 B`**), and (c) M2's second texture set fetch (`e5_sample_f(b.second)`, **`-28,544 B`** at runtime because `b.wb == 0`).
2. **Pruning `sm_mean` + unused drivers alone is a small lever:** cutting 6 of 9 entries, 17 of 21 responses, and 8 of 11 channels (with the driver already sinking `atlas_cells`/`tile_drivers`/`tile_channels`, verified by `ceil3-nodrv`) saves only **`-3,712 B`** of ISA and **`-0.079 ms` (`-2.6%`)** on `alpine-30m-midday` at `0 B local` (`-0.023` to `-0.076 ms` at 300 m). Exact runtime-masked per-node pruning adds mask loads and branches on top of `ceil3`, so its real saving is strictly smaller than `0.08 ms` and cannot reach `<= 2.50 ms`.
3. **Earth v4 (`SCHEMA_VERSION = 4`) dropped alpine one-material flag coverage to `0%`:** on `earth_v4`, `flagbits.rs` flagged **`0 of 2,959`** nodes on `alpine-30m-midday` and **`0 of 2,082`** at 300 m (down from `429 of 2,959` = 14.5% on Earth v3 in S-GroundTex-6 before S1 added `snow` `slope_cos [0.55, 0.80]` and the `grass`/`forest` precipitation split `[1000, 2200]`).
4. **`E2_HB` spill finding (`+0.302 ms`):** on `spike/sgt6-e12-look`, turning `E2_HB_ON` on re-introduced **`80 B local`** memory because `ground_sets` kept `sa: E5Sample` (8 floats) live across the second `e5_sample_f(b.second)` call, adding **`+0.302 ms`** on `alpine-30m-midday` (`3.078 -> 3.380 ms`). This finding was handed to `slot-a` (`E1+E2` port) to fix before `main`.

## Next Real Levers for `alpine-30m <= 2.5 ms` (Future Sprint)
- **`material_breakup` (`-10,368 B`, 24 hashes/px):** every alpine entry (`rock`, `scree`, `snow`) uses break-up, so entry pruning never skips it. Reducing break-up cost (e.g. dominant-plane / single-octave far LOD, or sharing hash work with M2's hex/macro noise) attacks `~3×` more code than `sm_mean` pruning.
- **M2 second texture set (`-28,544 B`) and layer-level one-set flag:** on mixed rock+scree+snow tiles, M2 runs two full hex fetches; a per-node or per-pixel single-layer fast path (or cheaper 2nd-set tap count / tighter S1 cut) attacks the largest remaining cost in `fs_lit_atmo`.
- **Visual diff artifact:** `sgt7_e3_look_viewer.html` (Antigravity `UserFacing` artifact at `C:/Users/matth/.gemini/antigravity/brain/a685e4f4-b69d-4d54-b5f4-d4a2a7ed96bd/sgt7_e3_look_viewer.html`, `234.9 KB`) compares lit M2 `base-nohb` vs `ceil3-nohb` across all 3 alpine poses (`capture-stills`, `960x540`, `ground-1024`), proving `ceil3` genuinely ran on the GPU and dropped grass/forest to fallback soil (`alpine-30m-midday`: `516,273/518,400` = `99.59%` px `> 2/255`, max `121/255`; `alpine-300m-midday`: `99.49%`, max `40/255`; `alpine-300m-sunset`: `99.49%`, max `37/255`) while saving only `-0.079 ms` (`-2.6%`).
