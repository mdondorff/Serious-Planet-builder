# 0131 Epics above sprints
Status: accepted (owner, 2026-11-28)
Date: 2026-11-28
Source: Carbon's epic draft (lanes digest `sprints/S-Erosion-1-epic-draft.md`), ADR 0130

## Context
- ADR 0130 makes one 1-7 day sprint file the plan; topics such as erosion span several sprints.
- A pre-planned sprint 1/2/3 schedule churns as soon as a sprint teaches something new (the M-Erosion plan draft of 2026-11-27).
- Without a check, a multi-sprint file rots between sprints.

## Decision
1. An epic is a file `docs/epics/<slug>.md`: vision, unlocks, directions, non-goals, exit signal and target outcomes `O1..On`; no sprint schedule. Several may be active.
2. The sprint stays the only execution contract (ADR 0130 unchanged). A sprint takes one or two outcomes from one or more epics, or none.
3. An exit row that advances an outcome starts its Item cell with `[<epic> O<n>]`; the outcome's state is `in <M>` while the sprint is active. The link is checked both ways.
4. A finished or dropped epic moves to `docs/archive/epics/`. The rules and limits live in the build-tooling spec (BUILD-079), the skills and `docs/routing.md`.

## Consequences
- Between sprints the lead drafts the next sprint from open outcomes; the epic's steering log records how outcomes moved.
- `docs/roadmap.md` stays non-binding; epics are the multi-sprint layer the tools check.

Maintained: 2026-11-30, terms: process: current rules in docs/routing.md (S-Erosion-2 E2; owner, 2026-11-29, routing rules 17 and 18).
