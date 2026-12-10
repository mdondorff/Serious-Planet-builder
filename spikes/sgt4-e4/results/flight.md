# E4 flight: E1 feeds M2, the four regions (owner, spike/sgt4-e4 47f74f2e3: the roughness fix)

Status: ready for the owner.

The binary is 47f74f2e3 (2026-12-10 20:00). M2's roughness now takes the look's appearance roughness as its level; before it, Grass004's map, 0.26 against the look's 0.75, made the grass glossy. The earlier binary `planet_e4_93091617f.exe` is kept for comparison.

Dry run 2026-12-10 18:10 on 93091617f (the same start-up path), crusader, RTX, `--no-vsync --size 1280x720`, 75 s (`dryrun.log`, `dryrun/`):

| What | Result |
|---|---|
| The four regions | opened in 2.0 to 3.1 s |
| The base | computed in memory, 45.7 s on 10 threads before the first frame |
| Stall reports | two, the window went on: the first frame 4.3 s (render submit 3.0 s, the material and M2 pipelines made); a present of 7.3 s 13 s later |
| Crashes | none |
| Interactive look | not done by crusader (no input automation) |

## The command (Git Bash, an unlocked desktop)
```
PLANET_SPIKE_E5=m2 PLANET_SPIKE_E5_LADDER=11 PLANET_SPIKE_E4=1 PLANET_SPIKE_SM_GEN=1 PLANET_SPIKE_FRONT_TO_BACK=1 C:/DEV/SeriousPlanetData/lanes/digest/sprints/S-GroundTex-4/e4-flight/bin/planet_e4_47f74f2e3.exe editor --seed 14 --regions C:/DEV/SeriousPlanetData/worlds/s9-bench-c1/regions.toml --rivers off --look C:/DEV/SeriousPlanetData/lanes/digest/sprints/S-GroundTex-4/e4-flight/on.look.toml
```
- The editor opens the four regions (alpine, hills, piedmont, coast) of the 13-pose world and starts at alpine.
- `--site LAT,LON` starts at a place from about 26 km.
- Press F1 for the keys. Fly low (30 to 300 m) over each region; the globe (G) and a click on a region marker move between regions.

## What it draws
- The ground: M2's textures, chosen and coloured by E1, the surface material function. The two strongest materials per pixel select M2's sets:

  | Material | M2 set |
  |---|---|
  | rock | Rock030 |
  | scree | Gravel026 |
  | snow | Snow006 |
  | grass | Grass004 |
  | soil, sand, shore, seabed, wet | Ground037 |

- A material's colour is its Earth look appearance.
- The draws are front to back (SPIKE-162's spike order).

## Its cost
The 13-pose RTX run (2026-12-10 17:34; table `../e4-cost/table.txt`):

| Pass | Median | Line |
|---|---|---|
| ground shading | 2.11 to 3.39 ms | REND-044's 2.0 ms: over at all 13 poses |
| whole terrain pass | 3.65 to 5.63 ms | BUDG-002's 5.0 ms: alpine-30m over |

## What to look for
- Repetition, grid or cell outlines.
- Swirls.
- Seams at cube edges and at LOD steps.
- Pink or odd hues.
- Bumps lit from the wrong side.
- Whether the materials sit where the function puts them: rock on steep ground, snow high, grass and soil elsewhere.
