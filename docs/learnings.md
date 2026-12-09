# Learnings

Added with `/learning`. Each entry names its scope, the assumption it changes, the follow-up and when it becomes obsolete. A learning is promoted (a spec line, a `CLAUDE.md` line or a test that cites it), kept while still active and surprising, or archived with its milestone (ADR 0075). Cap: 20 KB. Archives: `docs/archive/M0-M3/learnings.md`, `docs/archive/M7/learnings.md`, `docs/archive/M9/learnings.md`, `docs/archive/P3/learnings.md`. The M4 and M6 learnings archives were deleted on 2026-11-27 (owner, D5); they are in git history at commit f666371d6.

## 2026-10-15 GPU milliseconds depend on how long the GPU has been loaded
Scope: project (perf comparisons)
- The same renderer measured 2.85 to 6.0 ms at ground-1m across 14 processes, by GPU clock state; same-process ratios were stable.
- Compare in the same process (A/B), or record the GPU clock per run.

## 2026-10-16 WARP crashes in its own code with several devices in one process
Scope: project (tests on the software adapter)
- About 1 in 3 plain `cargo test` runs with 5 WARP devices end in an access violation inside `d3d10warp.dll`; rare under nextest (one process per test): 2 of 177 aborted in `test gpu` on 2026-10-30, after the Windows update; never on the RTX. Details: `spikes/warp-crash/results/results.md`.
- Keep nextest isolation; plain `cargo test` needs `--test-threads=2` or less; share one device per test binary.
- 2026-10-30 (explorer): the local rate is 2 aborts in 3 full `test gpu` runs (about 1 test in 90; the aborted test differs per run: `gpu_skeleton::the_draw_flag...` at 99 s, `gpu_world_field::a_world_bundle_replays...` at 56 s) and 0 in a fourth. Targeted stress of both crashing test groups (12 tests, nextest, one process each) at `-j 1`, 8 and 20: 132 runs, 0 aborts: not reproduced outside the full mix. `cargo xtask test*` names such an abort as `WARP crash (d3d10warp), CI judges`; the step still fails.
- Obsolete when: a Windows WARP passes `spikes/warp-crash` level 7 with 6 threads in 100 runs.

## 2026-10-16 Reviewing goldens needs CI's WARP, and nextest overwrites its JUnit report
Scope: project (golden-review)
- The local WARP (10.0.26100.9711) differs from CI's (.33438): WARP candidates come from CI's `review-Windows` artifact.
- Each `cargo xtask test*` run overwrites `target/nextest/default/junit.xml`; copy it aside before the next run when `golden-review --tests` needs it.
- Obsolete when: the local and CI WARP agree.

## 2026-10-29 A still-frame detector must assert content
Scope: project (tier C detectors, TEST-068 to TEST-070)
- Two TEST-069 cases passed on black frames: an "identical pixels" check holds trivially for an empty image.
- Every still-frame or flicker detector also asserts that the frame draws terrain (a minimum of non-sky, non-black pixels).

## 2026-10-30 Window presentation on the RTX needs an unlocked desktop
Scope: project (real-GPU window tests, the real-store gate, acceptance)
- While the Windows session is locked or in modern standby, present stalls 1.3 to 2.7 s or the device is lost; unlocked, the same test passes in 26 s. A remote unlock (Chrome Remote Desktop) counts.
- Headless scenes, the software adapter and CI are unaffected. Window checks report NOT RUN when locked (TEST-073).

## 2026-11-01 nextest runs each test in its own process: an in-memory fixture shares nothing
Scope: tests (nextest; SPIKE-84 fix 2)
- SPIKE-84 proposed a `OnceLock` fixture to build the `concurrent_source` store once per binary. Under nextest every test is a process of its own, so a static is built once per test, as before.
- A fixture worth sharing lives on disk (`CARGO_TARGET_TMPDIR`), named by the test binary, built into a private directory and renamed into place (`crates/cache/tests/support/concurrent_source.rs`).
- Obsolete if the tests move to a runner that shares one process per binary.

## 2026-11-01 An edit re-keys coarse tiles far beyond its reach
Scope: project (editor refresh find; WDEF-008, STRM-070, ADR 0045 point 7)
- A coarse tile (levels 0-5 at Earth's radius) that holds an item reads its region summary over its cells and `margin_rings` rings of cells, sized for the 40 km maximum reach plus whole cells: about 13 rings (450-500 km) at level 5, the whole body at levels 0-2. Any edit anchored there re-keys it, whatever its own reach.
- The editor's find named a tile only when the edit's reach touched it, so such tiles were never marked stale and stayed on their old version (the `gpu_edit_perf` flake: 8 substituted nodes, nothing pending). The find now walks `neighbors8` from the anchor cells and compares with the rings (edit-stale-diagnostics).
- ADR 0045 point 7 meant about one coarse tile per level per edit; today's margins re-key more (a Tracked architect item).
- Obsolete when the summary margins are sized from the reaches present, or coarse keys stop reading margins.

## 2026-11-03 Edit finds must cover in-flight tiles
Scope: project (editor refresh find; STRM-026, STRM-071)
What happened: `gpu_edit_perf` did not settle at 5 tile workers ("kind Stale, substituted 2-6, unfinished jobs 0, pending 0"; #1117's default share on Rasierklinge) and passed at 6 and 18. The stuck tiles were resident level-14 tiles with another mesh key than the plan's, with the streamer reporting them not stale, not held, not queued. Every find (window.rs, editperf.rs, the coupled-lens refresh) ran over `managed.resident()` only. A tile whose job was in flight when `set_definition` swapped the field had read the old field, landed after the edit with the old key, and nothing ever marked it stale. A larger pool finished those jobs first: timing, not a thread-count-dependent result (CON-14 holds).
Assumption it changes: STRM-026's "the footprint find of the edit" named resident tiles only; the earlier "did not settle under load" failures of `gpu_edit_perf` were blamed on load. The stale-find entry above (region summary rings, `neighbors8`, edit-stale-diagnostics) is a different gap: resident tiles the reach missed.
Proposed follow-up: none; `ManagedLoop::edit_candidates` (resident plus in flight) is the find's input (STRM-071, tier A in `crates/frame/tests/managed.rs`). A request still queued needs no name: a job reads the field when it starts, and one handed to the spawner is already in flight.
Obsolete when: tile jobs carry the field version they read and the streamer drops a result whose version is older than the current one.

## 2026-11-03 Background shell children outlive TaskStop and their session; check for strays before a perf slot
Scope: project (agent tooling; perf windows)
- SPIKE-90 window 2 (11-02): TaskStop reported success but the script's `bash.exe` kept launching perf runs for 7 min. A root-wide `find` moved to the background (11-02 22:09) outlived its session as an orphan, held one core for about 10 h and failed the next perf slot (7 of 7 preflights).
- Assumption it changes: TaskStop ends the whole process tree; a quiet machine needs only idle lanes.
- Follow-up: after TaskStop on a script runner, find it by command line and `Stop-Process` it; no search from a drive root; check `tasklist` for stray `find.exe`, `bash.exe`, `planet.exe`, `xtask.exe` before a slot's first step; the owner stops them.
- Obsolete when: TaskStop ends Git Bash children and background commands end with their session, or perf runners are an xtask command and a hook refuses root searches.

## 2026-11-03 Count partitions balance test counts, not time
Scope: project (CI partitions; BUILD-018, BUILD-036)
What happened: nextest `count:N/K` gave tier A+B parts of 535 s and 209 s, and tier C a part of 22 min beside two of 15 min: slow tests cluster by name order. A replay of measured durations on each scheme's real membership predicted the jobs exactly.
Assumption it changes: that equal test counts give equal job times.
Proposed follow-up: none; A+B runs `hash:N/3` (stable when tests are added); check a split by replaying recorded durations before changing it.
Obsolete when: CI splits by recorded durations.

## 2026-11-09 The plain flood's FIFO inflates pits with scale
Scope: project (GEN-159, GEN-141, A3 6.4)
What happened: the sediment pass flooded with the plain `priority_flood` (FIFO for flats) while the rounds and H1 use the canonical flood; its pit count was 1.0 times H1's at 3,072 cells, 2.2 times at 6,144 and 18.5 times at 12,288 on one surface. A fixture shows the FIFO overtaking a lower heap entry on a flat chain; that it captures a whole valley is inferred from the scale trend. With the canonical flood the definitions agree (0.26 % and 0.35 % pits after the pass at k = 1 and 2).
Assumption it changes: that the two floods differ only by tie order at epsilon scale; a statistic or sweep on the plain flood (K7, `deposit_on_own_route`, `fill_depth`) can be inflated on large flats.
Obsolete when: the plain flood has no caller.

## 2026-11-10 H1 without the runoff returns areas, not discharges
Scope: project (GEN-165, GEN-145, A3 5.5)
What happened: `hydrology(.., runoff None, ..)` makes `Q` and `Q_w` true areas in m2 (every local term is 1); `k7_region` called it that way and passed `hy.qw` to the width law `w = 7.2 Q^0.5` (m3/s), which cut trenches of tens to hundreds of km and 95,820,316 lowerings; the G-SURF-I bisect (ea6b1b2b..760bf0e7) found the first commit, 59a7deaa. With the runoff in m/s the widest channel of the prototype tile is 93.5 m (0.92 cells), the burn count is 4,631 again and the G-SURF-I numbers equal the old row.
Assumption it changes: that a `Q` read from H1 is a discharge. `Hydro.q_unit` records which it is; the width law (`burn_channels_wide`) refuses a channel whose `q_unit` is an area.
Obsolete when: H1 has no path without the runoff.

## 2026-11-12 The carve amplifies sub-millimetre differences at large relief
Scope: project (GEN-175, GEN-166)
What happened: on a synthetic 60 km world (40 km cone, 384 x 384 cells of 800 m, 4 rounds) f64 at flood epsilon 1.95e-3 m against 1e-3 m differs by a p99 of 77 m, and a 0.2 mm random perturbation of the f64 start by 1,400 m (p50 3.6 m; 4 km control: p99 104 m); a midpoint datum (f32 about 20 km) made f32 differ from f64 by a p99 of 75 m after 4 rounds because it coarsened the rounding grid near the sea (1 mm instead of 1e-7 m), where the ties are; in the sea frame f32 against f64 at the same epsilon is within 0.011 m (p99) after 4 rounds. Differences between runs grow from round 3 as cascades of breach and flat routes.
Assumption it changes: that an f32 against f64 difference over several rounds measures the rounding; it measures the carve's sensitivity. Compare one round, or a perturbation control.
Obsolete when: the carve is stable under start-surface noise.

## 2026-11-12 A flat grade narrowed to f32 collapses at any epsilon near the spacing
Scope: project (GEN-173, GEN-175)
What happened: GEN-173 grades a flat by `epsilon d / sqrt 2` and the receiver is the steepest jittered slope, so neighbouring cells of a flat can differ by a small fraction of epsilon; on a 60 km world (spacing 3.9e-3 m at 40 km) a fill narrowed to f32 collapses at `epsilon_w` (40 lifted cells of a crater floor are not above their receiver), and no factor on the spacing guarantees strictness. H1 floods in f64 and the plan stores no f32 fill; pass 2 does store its heights as f32 (tile.rs), with incise chains of `hr + epsilon`.
Assumption it changes: that `epsilon >= spacing` keeps every flood step strict after narrowing; it holds for the carved epsilon chains, not for the flat grade.
Obsolete when: a stored or narrowed copy of a filled surface exists (re-flood it in f64 or grade it by a full epsilon) or the grade steps by a full epsilon.
## 2026-11-12 K7's halo sets its result; it is not a performance setting
Scope: K7 (ADR 0119)
What happened: one region, two tilings. At halo 128, 0.57 % of non-line cells differ (p99 1.1 mm, max 0.31 m); at halo 64, 2.29 % (max 3.59 m, all at the seam). River line cells are bit-identical at both.
Assumption it changes: that the halo is a margin that only has to be wide enough. Tile size and halo are inputs of K7's result and part of its key.
Obsolete when: K7 reads region-wide inflow at the halo border.

## 2026-11-13 A push is gated on the prepush in the same command
Scope: project
- A push to PR 1482 went out after a failed prepush (a separate statement; again PR 1651: `prepush | tail && git push` returned tail's status). Run `set -o pipefail; cargo xtask prepush && git push`, no pipe before `&&`. Obsolete when a git pre-push hook runs the prepush.

## 2026-11-15 GLO-30 is a surface model: its basins and flat-ground relief are canopy
Scope: project (the GLO-30 benchmark, SPIKE-108's frozen pools, P3 E1)
- Against USGS 3DEP bare earth on 4 tiles (SPIKE-119): GLO-30 stands 0.8-9.7 m above it at p50; basins on river length 1.3-2.9x (Appalachians 64.9 % against 22.1 %); floodplain relief over 10 x 10 cells 15.2 m against 4.7 m.
- GLO-30 basin shares are an upper bound; low-gradient windows are judged against a DTM. Steep ground agrees within 2 % relief.
- Obsolete when: the benchmark uses a bare-earth source for every tile.

## 2026-11-17 River-graph markers: own uniqueness class, walked through
Scope: project (river graph, GEN-189)
- A marker shares a cell only with its reach's up node (contract reading 1); validators follow a chain through a marker's reach, or cycles and outlet-less chains through junctions go unseen.
- Obsolete when: never.

## 2026-11-26 River-graph fixes ran only downstream; S0, the base and the climate were treated as fixed
Scope: project (any pipeline gated on a look or on bars measured against a stage's own input)
- G2 to G3 (2026-11-22 to 11-26): at least 10 fix rows moved a defect to another stage. The attribution then traced 88-93 % of the residual look to S0 (K5 and the base), which no row changed.
- Causes: S0 was every bar's reference; the plan held the base and climate fixed; G3 allowed only output-neutral main changes; the lead widened an owner remark about M1 to every parked item; kept lakes came from a geometric rule, not water balance (ADR 0111 point 5), so precipitation was never a suspect.
- Follow-up: routing rule 10. Obsolete when: never.

## 2026-11-26 A gate closed with its own criteria unmet turns later gates into renegotiation
Scope: project (gates, process)
- G2 (2026-11-22) closed with cost, tile-locality, the edit, widths and the owner's flight unmet; G3 then added seven bars and withdrew five within two days. Close a gate only on its own criteria, or record the miss as a stated exception (record: `docs/archive/P3/river-graph/`).
- Obsolete when: never.

## 2026-11-26 A decision adopted before its row runs is reopened within two days
Scope: project (owner decisions)
- The 10 m col cap (adopted 11-23) flooded both windows by 11-25; step 1 (11-23) failed the owner's look on 11-25; the look bars (11-24) failed calibration on 11-26. Adopt a rule after its row, not before.
- Obsolete when: never.

## 2026-11-26 An authority at 814 m drawn at 101.8 m crosses ridges only the fine grid sees
Scope: project (hand-over between grids; H1, K5)
- RG's trunks crossed 3,771 (R1h) and 7,087 (F1) cols over 10 m. Routing H1 on the fine passes needs the erosion re-solved on the same passes: K6' on today's K5 raised bed rises 44 to 902, and K5' sills failed 8/18.
- Obsolete when: H1 and K5 route on the same sills.

## 2026-11-26 Whole-cube allocation is the memory, not the landmass
Scope: project (planet bake memory; GEN-147, GEN-192)
- Wave 1's kernels allocated for the whole cube, 7.2x the landmass: 72-89 GB. The compact grid, capped K5 catchments and lean K6 buffers took the full count (1.489e8 land cells) to 9.26 GB peak RSS, about 61 B a cell, bit-identical.
- Obsolete when: never.

## 2026-11-26 The editor's budgets are checked by arithmetic before a below-erosion stage is designed
Scope: project (editor; BUDG-003, BUDG-005, ADR 0112, 0113)
- Wave 1 alone takes 4.4 h and 9.26 GB at 16 threads on one landmass, against a 4.0 GB terrain share and 6 threads in the editor. A landmass re-solve is a bake, not an edit.
- Obsolete when: an ADR decides the edit model below erosion.

## 2026-11-26 Three autonomous lanes outrun one part-time owner
Scope: project (lane process; routing rules 11-13)
- 95 lead orders in four days (11-22 to 11-26), eight open owner decisions at once, three planned flights unflown. Cap the queue to the owner's review rate, not the lanes' speed.
- Obsolete when: never.

## 2026-11-26 Window-edge rules inside a stage make the result depend on where the window is cut
Scope: project (window and region stages; CON-30)
- Moving R1h by 200 cells turned a 691 km2 lake into 191 km2 (spikes #153). Edges as outlets, exits or seeds belong to the partition layer, never to a stage's rule.
- Obsolete when: never.

## 2026-11-28 The in-memory preview bake is another terrain than the region bake's base
Scope: project (viewer bases; VIEW-052, VIEW-069)
- The legacy `GlobalCoarseGenerator` bake differed from the class source's B by p95 1.3 km at a commit's margin (seed 14, grt-4x4). A base outside a region must be the same world, coarser: correct at each resolution, a step at the edge is fine.
- Obsolete when: the legacy generator is retired.

## 2026-11-29 Process gotchas from S-Erosion-1's side track
Scope: process
- The firewall (`plan --pr`) refused fixes that touched nothing the sprint measured: a code PR could only name an exit, so blocked lanes held finished branches until the close. The route landed (BUILD-086, #1752, 2026-11-30): rule 17.
- A file list is no measure of interference: a change high in the pipeline reaches every later stage. Rule 17 checks outputs (version bumps, the stage manifest, goldens) instead (owner, 2026-11-29).
- `gh run rerun` replays the original event: a PR body edited after the run still fails the rerun; rerun the run that the `edited` event started.
- A process rule written as an ADR costs an ADR, a spec delta and code for one paragraph; process now lives in `docs/routing.md` (owner, 2026-11-29).
- pr-gate asks for a `Numerics:` line on any change under `crates/core/`, also a comment-only citation change (S9, #1766): run the numerics-reviewer or keep citation moves out of core in one PR.

Scope: metric calibration (TEST-155, TEST-177)
- A curvature-orientation metric (the lattice pull) separates staircase floors from smooth valleys on flat and fBm but not on S0: S0's own relief puts its smooth readings at -0.13 to 0.13. A metric must be calibrated on S0 before it is trusted on a real surface.
- An absolute share of channel chords near 0, 45, 90 and 135 degrees cannot be angle-invariant on one valley (a smooth valley along a lattice direction reads 1); it measures a population of valleys.
- A channel path cannot tell a smooth valley from a D8 staircase one: the steepest-descent path of a smooth valley is the staircase's cells. Read the surface.
- A lattice excess over a zone that holds a straight valley reads the valley, not the lattice (a valley along x puts all its kink energy on one y phase): read outside the zone.

## 2026-12-01 Gate statistics need a check that removing a defect cannot worsen them, on the surface they gate
Scope: generators (spike gates)
- A p95 over closed-basin cells rose when shallow basins went (main 584 m, r4e 722 m; r4e's mean fill depth over land 64.5 -> 25.1 m). Read basins over all land (TEST-181).
- X8 reads a smooth valley field registered to the 814 m lattice at 0.93-1.88, so X8 is read by sign (convex 0.30, concave 0.19, TEST-181).
- Calibrated on S0, X8 by sign and a one-cell trench read do not carry to B + L or real terrain: a 4 m facet shows on GLO-30 only from 16 m (TEST-182, 2026-12-02). Calibrate a read on the surface it gates.
- A 2D Hann window's energy is (3/8)^2, not 3/8: S-Erosion-3 E1's absolute rib figures read 1.633 times too low; its ratios hold.

## 2026-12-03 Plan height bounds outlive an edit
Scope: frame water plan (REND-065)
- An edit may change tiles not resident to be named: `forget_heights` drops all bounds. Obsolete when the memo keys by field revision.

## 2026-12-05 Judge a lake-shore change against the last good build
Scope: frame water plan and replays (REND-065, REND-070)
- #1818 dropped the lake bowl and tinted against the lake's level: green land was cut along node edges; its replays compared only the flood. Judge against the bench render of the last good build, candidates built on the change's code.

## 2026-12-09 A pixel-pair seam statistic needs a control at the same distance
Scope: ground shading LOD seam (REND-078, TEST-219; S-GroundTex-2 E2)
- SPIKE-158's CPU twin read 0 % of boundary pairs over 2/255 at m = 1 against the coarse neighbour; on the GPU at 960 x 540 the same bench shows 25 % at the pair 11-12, and the interior pairs of the whole picture (8 %) are no control: far rows jump more than near rows. Compare a boundary pair with the interior pairs of the same axis within 8 rows.
- With that control the fix leaves +1.3 and -2.1 points at the pairs 13-14 and 14-15 (baseline +7.9 and +11.5) and +7.5 and +5.4 at 11-12 and 12-13 (baseline +10.4 and +8.0). A blend factor of 2 or 4 times the morph factor changes none of them: the residual is not the morph band's width; cause unattributed.
- The morph factor on the fine side of a boundary is 1 where the edge faces a coarser tile along the view (the far edge) and between 0 and 1 along lateral edges (about half of the lateral boundary pixels).
- The tile build asks 357 more heights for the parent block (+29 %); the spike estimated +12 % (144) and did not measure it.
