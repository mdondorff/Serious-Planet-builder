# Step 8: can an edit be solved alone?

For branch `proto/terrain-rivers`. Spec v23 is attached. The owner has accepted G6 (2027-01-01). Self-contained. It can be done by more than one tool, one after the other (part 9).

## 1. Why this comes first
Editing could stop the whole solution. The river graph is proven (SPIKE-170), and main's square grid can re-solve an edit with equal bits (SPIKE-112, `spikes/region-edit`). Nobody has shown either for the mesh, for a whole landmass, or through to the finished ground.

**No polish from here on.** Only what this test needs, or what puts the method in doubt. Anything about looks goes into a list in `findings.md` for the later rebuild.

## 2. What counts as what
| Level | What the author gets | Time |
|---|---|---|
| Preview | lines only: the new course, which rivers gain or lose water, how deep it cuts. The ground does not change yet | 1 s |
| Ground in view | the stored ground around the camera is new; the rest follows | about 1 min (aim) |
| Finished | every stored height (102 m) and river equals a fresh bake. Finer tiles are made when viewed, as always | 10 min at most (owner), aim 2 min |
| Detail edit | a bend, width or depth; no neighbour changes | 10 s (trial) |

The times are for the owner's machine, which is not available. Judge by C1: measure here, give processor time and ratios, then scale.

## 3. What the lab found
- Window of 677 x 677 km at 814 m, a river of about 1,000 km2 led across a divide, on F1 and n2. Changes over 1 cm stayed inside the catchments touched: 2,183 km2 in F1, 7,264 km2 in n2, up to 81 and 237 km away.
- **Differences under 1 mm went up to 70 km beyond those catchments.** They travel through smoothing and water sharing across divides. So "solve the touched catchments again" does not give equal bits. Rounding the heights reduced this but did not remove it.
- A new bed one point wide did not divert the river, since mesh cells had gaps. Three points wide did. A drawn river needs a falling line and a fixed flow direction (rule 43).
- The whole window took 21 to 24 s of erosion on about one core. Scaled to the largest landmass (143 million points) that is 35 to 75 minutes on the owner's machine. So solving everything again is no answer.

## 4. Preparation: small, can be done on its own
1. Commit this file and spec v23 to `crates/proto-terrain/docs/` and create `STATE.md` (part 9).
2. **Land stays land (rule 45).** In `mesh_erosion.rs` the 204 m start is the fine base plus the coarse change. Where the base has a dip, the sum falls below 0 m, and from then on the spot counts as sea, far inland. Ground below 0 m in the base itself is different: sea or dry basin, it stays as it is. Do not merge main now for its new dry basins (#2183); that comes after step 8. A river of about 2,500 km2 is cut off by this in R1h (near 1390, 1000). Before `let z204_start = z204.clone();`, set every point with `base204 > 0` and `z204 < 0.001` to 0.001. Do the same where the 102 m ground is made from `base_102` plus the 204 m change. Tested in the lab on R1h: 29 points changed, the gap closes (missing places 104 to 60), all other checks equal or better.
3. Run F1, n2, M1b, FootW and R1h with `--bends --margin 320`. Report how many points changed, and W1, W2, W8 to W10, W12. Then tag this commit `proto-step8-base` and push the tag. It is the reference for "no edit, no change".
4. Not to be fixed here: **FootEsouth.** Its valleys lie only 15 to 50 m above the sea, and the fine dips of the original land are as deep. Half of its river length lies in such dips, so large rivers end, or (with item 2) a chain of lakes over 100 km long appears. This comes from handing the coarse ground to the fine level, not from the river code. The lab looks for the cause. Part A is not affected, since it works at 814 m only. Part B waits for the answer.

## 5. Part A: 814 m only. Stop after it and report
1. **Course edits** as input, without an editor: (a) a river drawn across a divide, (b) a blocked outlet, (c) a lake removed. F1 and n2, one of them also in M1b.
2. **Solve only what changes.** Suggested way, main's rule (ADR 0112 points 6 and 7): keep the results of every round per catchment; solve a catchment again as soon as anything it reads differs in a single bit, neighbours across the divide included; stop where nothing differs any more. Main's code: `solve_rounds_memo` and `RoundCache` in `crates/generators/src/bake/round.rs`. Another way is fine if the bits are equal.
3. **Compare with a fresh solve of the edited world**, every point, every bit. Also: A then B against both at once; undo A while B stays, against a fresh solve with only B; undo everything.
4. **Plant a fault:** leave one changed neighbour out on purpose. The comparison must find it.
5. **Report per edit:** points solved again per round and share of the window; processor time per part; memory kept per point for the saved rounds.
6. **List every part that still runs over the whole landmass** (sorting, water area, filling, lakes). In SPIKE-112 one of them, the water area, took 80 % of the rounds' time, on one core. Scale each to 143 million points.
7. **Preview:** the new rivers from routing alone, without erosion. The lab needed about 0.3 s for a window of this size; SPIKE-170 needed 1 to 1.7 s for a continent, but with points 10 km apart. Scale it to the largest landmass and say what has to stay local to keep 1 s there.

**Part A passes if** all comparisons are equal and the scaled time leaves room for part B within 10 minutes.
**If it fails,** do not work around it. Report which part is the cause. Possible ways out, for the owner to choose: cut water sharing and smoothing at divides as main does (show what it does to the look), accept differences under 1 mm, or go back to main's grid.

## 6. Part B: through to the finished ground. After the owner's go
1. From the changed 814 m result: the 204 m tiles touched, lakes, river steps for the changed rivers only, valleys, store.
2. At least two neighbouring 204 m tiles, both touched by the edit. Count the other tiles that would be touched.
3. Tiles in view first.
4. The detail edit: move one bend, change one width. Only the valleys and the store around it may change.
5. A locked river and a locked lake next to the drawn river keep their course, level and water.
6. The same comparisons as in part A, now on every stored height, river and lake.
7. Preview against bake: do the rivers shown as gaining or losing water really do so?
8. One region and one edit on Windows and on Linux, for example with a GitHub workflow: equal bits.

Keep the fine base from the first bake; an edit does not change it. State its disk space per km2.

## 7. A small check on the side, for step 9
Step 9 uses main's real renderer without a graphics card, as main's CI does on Linux:
`sudo apt-get install -y mesa-vulkan-drivers libvulkan1 vulkan-tools`, then `vulkaninfo --summary`.
Please try this in your environment, render one existing small scene with `test-render`, and report: does it work, how long does a picture take, how many cores, how much memory and free disk you have. If it does not work, say so; the GitHub workflow is the other way.

## 8. Rules
- Same bits for 1 and 4 threads, as before.
- The result without any edit stays bit-identical to `proto-step8-base`.
- Numbers, commands and pictures before, after and difference go into `findings.md`. Say what was measured and what was scaled.
- Work so that a sudden stop does no harm: part 9.

## 9. If the session stops in the middle
The quota can run out at any moment, and the work then rests for hours or a day. The next session may be a new chat or another model. So **the repo must hold everything needed to go on, not the chat.**

**Before the first change**
1. Do the preparation (part 4). The tag `proto-step8-base` is the safe point to return to.
2. **One tool at a time on the branch.** Who takes over first runs `git fetch` and reads `STATE.md`; who stops pushes and writes "free" into it.
3. Create `crates/proto-terrain/STATE.md`, at most 20 lines, always overwritten, never a log:
   - who works on the branch now, or "free"
   - last finished item and its commit
   - item in work, and what is half done in it
   - the next command to run
   - which results are not to be trusted yet
   - what the owner has approved so far (at the start: preparation and part A only)

**While working**
4. One numbered item of part 5 or 6 at a time. Write `STATE.md` **before** starting an item, not only after it. A stop gives no warning.
5. Commit and push at every point where the code builds, and always before a long run. Unfinished work gets `WIP:` at the start of the message. At no time should more than about half an hour of work exist only in the workspace.
6. Large changes in small steps that each build. New code goes beside the old code behind a switch; remove the old code in its own commit at the end.
7. No rebase, no amend after a push, no force push. A stop in the middle of these is hard to clean up.
8. **Low quota** (visible and below about 15 %): start no item of part 5 or 6 and no large change. First commit and push what is there and update `STATE.md`. After that, small jobs are welcome if each can be finished and pushed in one go: these documents, `STATE.md`, the check of part 7, notes for item 6 of part A from reading the code. Stop after each one.

**Runs and results**
9. A number counts only if its run ended normally. Note the commit and the command beside it.
10. Write results into a folder with the ending `.part` and rename it when the run is complete. One region or edit per run, so that only one is lost.
11. **Caches:** the code notices a file of the wrong length, so a half-written one is made again. But the file names in `fine_base.rs` and `base_cache.rs` hold only the region, not the version of the code (`water_plan.rs` has a number that must be raised by hand). A cache written by half-changed code would be read later without a warning, and could make a comparison wrong or falsely equal. So use a new `--cache` folder whenever the code that fills it changes. The saved rounds for editing get the code version and the world settings in their header; refuse the file if they differ. Write to a temporary name, then rename.
12. The comparisons of item 3 in part A must build the fresh solve without reading any saved rounds.

**When going on after a stop**
13. Do not rely on the chat history. Read `STATE.md`, then `git fetch`, `git status`, `git log -5`. If the workspace is gone, clone again; nothing else is needed.
14. End leftover runs of the old session that you started. Results from them do not count.
15. Changes that were not committed: if they build and you understand them, commit them as `WIP:`. If not, `git stash` them and say so; do not delete them and do not build on them.
16. Build, then run one small region without an edit against `proto-step8-base`. Only if it is equal, go on.
17. Start the item in work again from its beginning. Report in two lines where you go on.
18. A restart is not an approval. Do not begin part B, or any next step, unless `STATE.md` names the owner's go.
