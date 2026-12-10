# S-GroundTex-4 E4: E1 feeds M2 (spike/sgt4-e4, never merged)

Status: built, waiting for the RTX window (the owner's decision to run E4, 2026-12-10).

## What the branch holds
| Part | Source | Switch |
|---|---|---|
| SPIKE-161's spill-free surface material function, `sm_mean` generated from the body's table ((a)+(b)) | spike/sm-spillfree cceee5aab | `PLANET_SPIKE_SM_GEN=1` |
| M2 (the hex fetch) at E3's ladder level 11, replacing the ground detail | spike/e5-methods f1c21f5bc | `PLANET_SPIKE_E5=m2`, `PLANET_SPIKE_E5_LADDER=11` |
| E2's front-to-back draw order | spike/terrain-overdraw 6176171a3 | `PLANET_SPIKE_FRONT_TO_BACK=1` |
| E4: M2 takes E1's top two (slot, weight) | this branch | `PLANET_SPIKE_E4=1` |

## E4's definition
- E1's weights and break-up are the only ones (the owner, 2026-12-10). With E4 on, M2's `material_weights()` call and its slope break-up (`e5_noise` at 768 and 192 periods) are cut from the shader source.
- M2's macro tint noise (`e5_noise` at 2048 and 512) stays. It is a tint, not a break-up.
- The drivers are REND-080's: the entry's tile normal, height, liquid depth, climate, drivers, channels and GEN-222's break-up.
- Each slot's M2 set comes from the material's name (`e5lib::e4_set_of`):

  | Material | M2 set |
  |---|---|
  | rock | Rock030 |
  | scree | Gravel026 |
  | snow | Snow006 |
  | grass | Grass004 |
  | every other material | Ground037 |

- The set map follows the Earth preset's slot order (`e5lib::e4_sets_packed`, at most ten slots). A body with another table needs its own map.
- A slot's world colour is its look appearance (`mtab.appearance`). M2's albedo is the set's luminance ratio times that colour (`e5_colour`).
- Two top slots of one set are one sample, their colours mixed by weight.
- The lit multiplier is M2's tone over the climate albedo; E1's own mean is not drawn. Roughness is M2's.
- Without the table, or in a debug view, there is no ground detail.

## Checks (WARP)
| Check | What it holds |
|---|---|
| SM-O4, SM-O5 | the function |
| E5-O5 | M2 against its twin |
| E5-O5 run with `PLANET_SPIKE_E4=1` | the module, with E4's ground detail, compiles |
| overdraw O1 to O3 | the counter |
| `e4_sets_of_the_earth_presets_slots` | the slot-to-set map |

Bench still: three of E3's final-sheet poses (`poses-bench.toml`), L11 beside E4, against L11's sheet (`spikes/e5-methods/results/images/e3-final-sun30.jpg`).

## The 13-pose run (Rasierklinge, only in an RTX window the lead opens)
From the worktree root, with OPEN and CLOSED in `crusader-outbox.md`:

```
python C:/DEV/SeriousPlanetData/tmp/crusader-e4/e4_run.py
```

Per region, front to back, with the six switches (`PLANET_SPIKE_FRONT_TO_BACK=1`, `PLANET_SPIKE_SM=1`, `PLANET_SPIKE_SM_GEN=1`, `PLANET_SPIKE_E5=m2`, `PLANET_SPIKE_E5_LADDER=11`, `PLANET_SPIKE_E4=1`):

```
cargo xtask perf stream ground-baseline --seed 14 --regions C:/DEV/SeriousPlanetData/worlds/s9-bench-c1/regions.toml --rivers off --poses docs/tools/poses/ground-baseline/<region>.toml --look spikes/sgt4-e4/on.look.toml --out-dir target/e4/f2b/<region> --out target/e4/f2b/<region>.json
```

Each round times four variants, interleaved: today's product, the ground shading compiled out, E1 alone, E4.

The table (`target/e4/f2b/table.txt`), per pose, median / p95:

| Column | Definition | Line |
|---|---|---|
| no material | `terrain_no_material` | |
| E1 | E1's pass minus the compiled-out pass | |
| M2 | E4's pass minus E1's | |
| ground shading | E4's pass minus the compiled-out pass | REND-044, 2.0 ms |
| terrain pass | E4's pass | BUDG-002, 5.0 ms |

- E1 alone keeps its own mean albedo; inside E4 it does not. M2's column may therefore read a little low.
- Expected duration: about 30 min (four variants a round; SPIKE-161's three-variant run took about 21 min).
