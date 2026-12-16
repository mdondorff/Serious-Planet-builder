---
name: sprint-open
description: Draft and open a sprint, the milestone file docs/milestones/<M>.md of ADR 0130 (modes, gates, park criteria, at most five exits and three decisions). Use when the lead prepares the next sprint for the owner, and when the owner writes `decision: open <M>`.
---
The sprint is the milestone (ADR 0130, proposed, applied on the owner's word of 2026-11-27). One file is active at a time. The lead drafts it; the owner opens it.

**1. Draft** `docs/milestones/<M>.md` (at most 4 KB) in exactly this shape:

```
# <M>: <topic in one line>
Status: draft (lead, <date>)
Opened: <date>   Closes by: <date, at most Opened + 7>   Owner look: <date> | none   R&D lane: <lane | lead subagents>
Objective: <one falsifiable sentence>
Out of scope: <one line each; everything else goes to docs/parking.md>
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: <the version constants the exits use, or none>
Sprint views: <the golden names the exits' views use, or none>
| # | Item | Source | Affects the sprint's work | State |
## Changes
## Close
```

- **Mode:** R (research, `spike/*`, ends in a research package: `/spike`), P (prototype, `spike/*`, ends in a promotion or park record), X (production, `change/<id>` with OpenSpec), M (X on an existing requirement; no change folder when no spec text changes).
- **Gate:** `<class>: <spec ID or value, date set>`, several separated by `;`. Classes: `num` (no exception), `func` (owner exception, dated), `dom` (names its calibration TEST ID; value set before any row runs), `look: <sheet or flight>` (the owner alone).
- **Park:** a counter, a limit and a default, e.g. `rows 2 -> park, keep today's`.
- **State:** `open`, `running`, `look-pending`, `waiting-owner`, `done <date>`, `promoted <record>`, `parked <record>`, `carried <M>`.
- **Decisions:** each has a recommendation, a default and a `By` date. Only park, keep-off or keep-today's defaults fire on silence; a scope, bar, trade-off or promotion decision pauses its row (`waiting-owner`) until the owner answers. No irreversible action is a default.
- **Side track (routing rule 17, BUILD-086):** when the exits are likely to wait on the owner, list up to 3 no-regret fixes (about a lane-day each) from `docs/status.md` Tracked or `docs/parking.md` after a relevance check. Each row: ID `S<n>`, the item, its source, `no, because ...` in the cell that asks whether it affects the sprint's work, state `open`. `Stage versions:` names the version constants of the stages the exits use (e.g. `EROSION_VERSION`), `Sprint views:` the golden file stems the exits' views use; a side-track PR (title `S<n>: ...`) may change neither, nor `docs/tools/stages/manifest.txt`. The owner may veto an item (state `vetoed`). The section has a cap of 1,536 bytes of its own.
- **Research rows (R, P) run by lead subagents** (owner, 2026-12-16): the row's Lane cell reads `lead (opus)` or `lead (sonnet)`; its brief in `lanes/research-log.md` names the model (Opus by default; Sonnet only for lookups, data collection or a rerun of a known measurement), the order (prototype first on `spike/*`, or research first when literature must narrow the options), the time box and `Done when`. At most one research row runs at a time.
- Rows come from the owner's topic and the top of `docs/parking.md`; a row a lane can't finish in the sprint is split or left out.
- **Epics (ADR 0131, BUILD-079):** also read the live epics: `cargo xtask plan` prints one line per file of `docs/epics/`, and their `open` outcomes come before `docs/parking.md`. A sprint takes one or two outcomes from one or more epics, or none. An exit row that advances an outcome starts its Item cell with `[<epic> O<n>]`.
- Carried rows of the previous sprint come first.

**2. Show the owner one page:** the draft plus the top of the parking list. The owner sets the topic, each gate value (or `look`), the out-of-scope lines, the look date and the R&D lane, and may answer decision rows now.

**3. Open** on the owner's `decision: open <M>` line (only `decision:` and `look:` lines change a sprint file):
- set `Status: active (owner, <date>)` and `Opened:` to that date, and fold the owner's answers into the cells;
- set each linked outcome's State in its epic file to `in <M>` and add a line to the epic's steering log (`- <date> | <M> | opened on O<n>`); `spec-lint` checks the link both ways;
- run `cargo xtask plan` and `cargo xtask spec-lint`; both green means the sprint is open, and no row starts before that;
- one docs-only PR, merged by the lead;
- tell each lane its rows in its order file.

**During the sprint:** a change to an exit, gate or park cell needs a line under `## Changes` (`- <date> | <cell> | <old -> new> | <who decided>`); without the owner's `decision:` line there is no change.

Sprint: $ARGUMENTS
