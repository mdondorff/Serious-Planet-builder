# S-GroundTex-7: the S-GroundTex-6 port, the shallow-water overlap, the material function's cost
Status: draft (lead, 2026-12-13; minimal, at the owner's request: Antigravity, the next lead, rewrites it before opening)
Opened: 2026-12-14   Closes by: 2026-12-20   Owner look: none   R&D lane: spikes
Objective: E1-E3's promoted levers and tone fix reach main inside REND-044's 2.5 ms, the shallow-water band is gone with one TEST-235 re-bless, and the material function's per-node pruning has its measured ceiling.
Out of scope:
- lighting, instancing, erosion O8; the resize freeze (open finding) and P1/P2 (`lanes/digest/sprints/S-GroundTex-6/e4-flight-replay-47911.md`) unless the next lead adds them.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O5] Port of S-GroundTex-6 E1-E3 (`spike/sgt6-e12-look`, `spike/e3-tone`) | X | the spill fix, the per-tile flag, the height blend at S1's cut and the tone fix (far_g in the uniform) in main | num: ground at most 2.5 ms at 12 of 13 poses (alpine-30m the named limit); num: REND-083 (c) at most 1 m, no pop at LOD 6.5-8; num: REND-087 on the rock-grass mix at most 2 %; func: flag on against off 0 px over 2/255 | lane-days 3 -> carried | next lead | open | - |
| E2 | [ground-textures O5] Shallow-water overlap | X | shore and seabed overlap across 0.0-1.0 m in the Earth preset; batched with E1 for one TEST-235 re-bless | look: TEST-235's shore view (the owner's /bless) | lane-days 1 -> carried | next lead | open | - |
| E3 | [ground-textures O5] Material function per-node pruning | P | on `spike/*`: CPU interval bounds mark dead entries, saturated responses and unused channels per node (`lanes/digest/sprints/S-GroundTex-6/sm-mean-cpu-note.md`); a ceiling variant first | num: alpine-30m at most 2.5 ms; func: pixel-identical to off at 13 poses | lane-days 2 -> park, record | next lead | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
## Changes
## Close
