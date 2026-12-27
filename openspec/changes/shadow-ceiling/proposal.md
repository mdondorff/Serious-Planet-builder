## Why
The shadow march was the largest GPU pass of the owner's flight of 2026-12-11 (5.2 ms, `docs/parking.md`; the budget of layer 1 is 1.5 ms, REND-052). A ray ends only above the highest terrain the world can have, 11,245 m there, where the clipmap's highest ground is 2,667 m: with the sun at 25 degrees it walks 24 km where 4 km are enough.

Counted with a CPU model of the march over the baked alpine region (seed 14), at the place of frame 47911, 30 m above the ground, 161,000 rays:

| Sun | Steps a ray, main | This change | Rays whose visibility changes |
|---|---|---|---|
| 60 degrees | 26.5 | 15.1 | 0 |
| 25 degrees | 38.7 | 27.0 | 0 |
| 6 degrees | 55.8 | 47.2 | 0 |
| 2 degrees | 63.1 | 62.9 | 0 |

## What Changes
- A ray ends above the highest ground it can meet (REND-049): the clipmap's top mips, bounded below by what can stand outside the clipmap. The shader reads the top mips once a workgroup.
- During an edit's preview and two frames after it the old end stays, so the history of rays across lowered ground is still rejected.
- TEST-258: the shader's steps against a CPU twin and a limit per sun.

## Impact
- Specs: REND-049 modified, TEST-258 added.
- Code: `crates/render/src/{march,shadow_path}.rs`, `crates/render/tests/{gpu_march_steps,support/march_twin}.rs`.
- Look: none intended. Goldens: none expected.
- Time: not measured. Fewer steps do not promise the same share of time; `perf stream shadow-layer1` on the reference machine decides.

## Not covered
- At a sun of 2 degrees almost nothing is saved.
- Two further savings the model shows (larger jumps, no return to a refused cell) are separate changes; the larger jumps touch the changed-cell flag of REND-050.
