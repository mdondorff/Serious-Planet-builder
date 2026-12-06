# S-Erosion-8 E5 record: E1's halo cost
Parked (owner, 2026-12-06): "E5 stop at 10.8 s; LOD-aware halo to S-Erosion-9; gate read as 1.5 x the plain read (7.1 s). Re-measure E5's alpine pose right after Q4's valley-floor fix lands before adding any non-same-bits halo shortcut."

## Criteria
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| ready-to-stable lag at the owner's alpine pose, n >= 3, real window | num | 1.5 x the plain read on the same commit = 7.1 s (owner, 2026-12-06; was +7.5 s against 554944c1c) | 10.8 s (main before E5: 14.4 s; plain read 4.7 s) | unmet |
| same bits | num | the falsifier, 0 differing samples (GEN-205) | 0 of 524,288 per region, four regions | met |

## Runs (real RTX window, the owner's alpine pose, e4e commits, lag = stable minus ready, s)
| Build | Runs | Mean |
|---|---|---|
| main bea6b8ed3, window 1 | 13.2, 13.1, 15.2 | 13.8 |
| main bea6b8ed3, window 2 | 18.3, 13.2, 13.1 | 14.9 |
| + stencil-cached base read, dense probe grid | 11.1, 11.1, 15.2 | 12.5 |
| + memo of the pose's blocks (#1869) | 11.2, 11.1, 10.1 | 10.8 |
| plain read reference (`PLANET_PLAIN_READ`, halo off) | 5.0, 4.1, 5.0 | 4.7 |
- Script `lanes/digest/look-S-Erosion-7-E1/stream-timing.ps1` under `cargo xtask heavy`, other lanes held; window 1 at about 07:30, window 2 at about 08:15 (2026-12-06), as crusader reported them to the lead; the run lists are copied here, the run logs stayed in the lane's scratch.
- The 14.4 s headline is main's mean over both windows (6 runs).

## What moved the lag (#1869, same bits)
- The base read and the probes through the stencil cache and a dense grid: 14.4 -> 12.5 s.
- A memo holding the pose's blocks (512 a shard, about 135 MB when full, a full shard cleared whole): 12.5 -> 10.8 s; blocks made 29,297 -> 10,722 for 10,416 distinct.

## What did not (all bit-identical; patches kept outside the repo)
- A per-core dry certificate: no core near the pose certifies.
- A per-thread tile cache and hoisted constants: -3 %, inside the 0.3 s noise.
- A rigorous patch certificate: settles 8.3 % of cells and costs more than it saves (3.8-4.0 s against 3.0-3.2 s); inland (hills plateau, alpine mountains) no gain either.

## Why
- The halo costs about 2 probes and 7,000 cycles of logic a cell on about 10 M cells; probes are 51 % of a core, per-cell logic 49 %.
- At the pose the valley floor lies within metres of the sea, because K5 grades inland valleys to the sea level (spikes, `lanes/digest/look-S-Erosion-8-valley-floors/valley-floors.md`): no certificate settles those cells.

## What stays and what follows
- Main keeps #1869. The lane's patches and profiling tools are listed in `lanes/crusader-outbox.md` ("07:45 E5 record").
- S-Erosion-9: re-measure the alpine pose after the valley-floor fix, before any shortcut that changes bits; then a LOD-aware halo (weights only for the blocks and levels the view needs; a GEN-205 amendment).
