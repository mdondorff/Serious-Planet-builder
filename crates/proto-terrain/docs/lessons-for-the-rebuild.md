# Lessons from the lab and the prototype, for the rebuild

Version 1, 2027-01-02. For whoever plans, builds or reviews the rebuild of terrain and rivers on main. The spec says **what** to build. This file says **what went wrong on the way, and how to notice it early**. Sources: reviews G3 to G6, lab findings. Keep it short: merge, do not append.

## 1. Causes that came back again and again
Look here first when something looks wrong. Most faults were one of these six.

| No. | Cause | Seen as | Guard |
|---|---|---|---|
| 1 | **A hard switch to the nearest owner** (nearest river line, nearest mesh point, nearest lake) | wide rivers broken at joins; a 70 km ditch across a plain from one wrong sample; ledges inside bends | hand over gradually, measure from the bank, not the centre line (rule 1) |
| 2 | **Two versions of one truth** | valley floor cut twice and different; old floor read where the filled one counts; lakes stored as water surface, lake bed lost | one network, one ground, one level per lake (rule 2). Ask of every new field: who else holds this? |
| 3 | **The method's own cell size shows** | beads, teeth, slits, staircases, on a grid and on the irregular mesh alike | each level passes on only its broad shape; cuts only its own share (3, 25). A finer grid makes the pattern smaller, not gone |
| 4 | **A line treated as points** | rivers dammed by one missing cell (220 to 300 per region); uphill length 22 to 8 % in n2 when closed | every cell the line passes through belongs to it (25) |
| 5 | **Order** | valleys cut before the final course; smoothing a river without its valley puts it on the slope | river and valley move together; valleys last (29, 33) |
| 6 | **A special value with two meanings** | "height at or below 0" read as "sea": rivers ended far inland, and the check accepted it | say what a thing is; do not guess it from its height (45) |

## 2. Things that look like good simplifications and are not
Each was tried and failed. Whoever wants to change one needs new evidence.

- Blurring, or a finer grid, against grid patterns.
- Limiting a read to its neighbours' range: single cells stood 4 to 12 m too high or too low.
- A cap on the fill to avoid walls: the walls were gone, but so was about two thirds of the fill.
- Filling hollows one by one: a later one spoils an earlier one. One flood for all.
- Full water for cutting at the 204 m level: double cuts, slits up to 160 m deep. Limit about 5 km2.
- Large rivers without the fall of 1 m per km at barriers. No other value mattered as much.
- More time for bends instead of uneven banks: larger coils, not more natural ones.
- A second 204 m pass after the river steps: tested, no useful gain.
- Dropping the least-effort route through basins for the cheapest shortcut.

## 3. How checks lied
Many serious faults passed every check and were **found by looking**, often by the owner.

- **Values written into the code instead of measured.** Twice: "outlet connected" and "level flat" (G4), "no unexplained ends" (G6). Three large rivers stopped in mid-valley behind that zero.
- **Nothing measured counts as passed.** A view without heights gave "nothing below water".
- **The check uses the same wrong idea as the code.** See cause 6.
- **The mark is met by weakening the work.** See the cap on the fill.
- **The mean hides the place.** Report the worst place with coordinates, and look at it.

So: every check gets a **planted fault** it must find, fails loudly, and has a second opinion now and then: a tool written by someone else, run on the same output. That found most of what the builder's own table missed.

## 4. How to work
**What helped**
- Build in stages, look at every stage, stop at a gate. One change at a time, everything else the same.
- The reviewer builds and runs the code, never reviews the report alone.
- A review names the place, the cause in the code, a fix that was **tried**, numbers before and after, and "done when". Such findings were usually fixed in the next round.
- Regions nobody has tuned on. Two of them, FootW and FootEsouth, at once showed faults that the known ones had hidden.
- Write down what was not tested. Say "likely cause, not proven" when it is so.
- No new rule for a new fault before the existing rules are checked. The spec went from a pile of fixes to 45 rules that way.

**What cost time**
- **An explanation believed without a test.** "An inland depression" was our own erosion. Look at the input before blaming it.
- **Values that lived only in the lab.** The limit of 5 km2 was in no spec and cost a round. A number the result depends on belongs in the spec or the world file.
- **The reviewer's own mistakes:** a lab number used as a target (274 m relief in n2) though it came from one river's course; a rule ("never below the exact valley") that caused the dots on broad floors; visible faults put off to "the close view" though the store caused them; a second pass demanded that brought nothing. The spec can be the fault. Say so.
- **Repairs on repairs.** `rivers.rs` grew by about 1,400 lines to close gaps. It works, but do not port it: build the network in one pass along the 814 m rivers.
- **Text that no longer matches the code.** Settings are read from the code, not from `findings.md`.

## 5. Not proven. Do not build on it as if it were
- Everything beyond single windows: whole landmass, cube edges, memory at 143 million points.
- An edit solved alone with equal bits (step 8 tests it).
- Anything in the real renderer: frame time, close view, crests and banks with main's materials.
- The bake within 9.6 h. Estimate after two fast steps: 13 to 24 h.
- Times on the owner's machine: scaled from a 2-core server.
- Other rain. All settings were found with the old one.
- Low land near the sea (FootEsouth): cause open.

## 6. For the port
- The prototype is a **reference for results, not for code**. Where it has a known fault, equal output is not the goal. List these places before comparing.
- Old workarounds in main go one at a time, after the new chain is proven (`no-last-step.md`). Two fixes for one fault work against each other.
- Each change brings its small test landscape and its planted fault with it, not later.
- Read first: spec, this file, promotion plan. Findings only when a question leads there; older ones may contradict the spec, and the spec wins.
