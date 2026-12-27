## Why
The shadow march was the largest GPU pass of the owner's flight of 2026-12-11 (5.2 ms, `docs/parking.md`; the budget of layer 1 is 1.5 ms, REND-052). A ray ends only above the highest terrain the world can have, 11,245 m there, where the clipmap's highest ground is 2,667 m: with the sun at 25 degrees it walks 24 km where 4 km are enough.

Counted with a CPU model of the march that is not in the repository (a lab port, held against the shader by TEST-258's twin on other ground), over the baked alpine region (seed 14), at the place of frame 47911, 30 m above the ground, 161,000 rays:

| Sun | Steps a ray, main | This change | Rays whose visibility changes |
|---|---|---|---|
| 60 degrees | 26.5 | 15.1 | 0 |
| 25 degrees | 38.7 | 27.0 | 0 |
| 6 degrees | 55.8 | 47.3 | 0 |
| 2 degrees | 63.1 | 62.9 | 0 |

## What Changes
- A ray ends above the highest ground it can meet (REND-049): the clipmap's top mips, bounded below by what can stand outside the clipmap. The top mips are copied to a buffer each frame and read once a workgroup.
- The buffer holds three frames, so a ray still meets ground that came down and its history is rejected (REND-050); this covers edits, streaming and scrolling.
- TEST-258: the shader's steps against a CPU twin and a limit per sun.

## Impact
- Specs: REND-049 modified, TEST-258 added.
- Code: `crates/render/src/{march,shadow,shadow_path,resolve}.rs`, `crates/render/tests/{gpu_march_steps,support/march_twin}.rs`.
- Look: none intended. A ray above all ground it can meet is no longer stopped by the cube's coarse maxima, which could only shade too much. Goldens: none expected.
- Time: not measured. Fewer steps do not promise the same share of time; `perf stream shadow-layer1` on the reference machine decides.

## Not covered
- At a sun of 2 degrees almost nothing is saved.
- Two further savings the model shows (larger jumps, no return to a refused cell) are separate changes; the larger jumps touch the changed-cell flag of REND-050.
