# M-E1: M-Erosion's first sprint, the clean-up and K7's read decided
Status: draft (lead, 2026-11-28): waits for the owner's topic and `decision: open`; the dates are proposals
Opened: 2026-11-30   Closes by: 2026-12-04   Owner look: 2026-12-04   R&D lane: explorer
Objective: K7's C2 read (O12-A) is measured behind a switch, and the owner decides on a look sheet whether it is on, with #1137's smooth base default decided alongside.
Out of scope:
- rivers beyond B's own (Path A, RG-Lite; parked, ADR 0129);
- M1's spectrum and relief (Mountain Base v2), unless D1 puts it in;
- K5's hillslope coupling and the breach-cap trade (later M-Erosion sprints);
- `docs/dev_screenshots/`.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | The clean-up (M-Erosion S0) | M | the deletions the owner approves from the plan draft are gone, their IDs in `openspec/retired-ids.txt`; `shadow-clipmap-march` decided | func: spec-lint | lane-days 2 -> park, keep today's | crusader | open | - |
| E2 | K7's read decided (M-Erosion E1) | P | the C2 read behind a switch, off by default and bit-identical when off; measured on the five windows; `look-sheet --steps` against the defaults; the owner's choice, on or off | dom: relief lost at 10 km against GLO-30 at matched relief, value set at the open; look: `look-sheet --steps` | switch generations 2 without the owner's yes -> park the read, keep today's | explorer | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | M1 in M-Erosion or out | out: M1 is Mountain Base v2's | pauses the sprint's open | 2026-11-30 | open |
| D2 | The R&D lane | explorer, with crusader on tooling and tests | explorer | 2026-11-30 | open |
## Changes
- 2026-11-28 | file | M-Erosion's plan draft (lanes digest, 2026-11-27) -> the sprint format | lead
## Close
- report: docs/milestones/M-E1-report.md; signed off: -
