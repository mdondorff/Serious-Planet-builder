## Why
ADR 0131 (owner, 2026-11-28) puts epics, `docs/epics/<slug>.md`, above sprints and says the rules live in the build-tooling spec (BUILD-079). Without a check an epic rots between sprints (S-Erosion-1 E5; lead's order 2026-11-28).

## What Changes
- `spec-lint` (`xtask/src/epiclint.rs`, BUILD-079): every epic at most 4,096 B with the header labels, a status word and outcome states `open`, `in <M>`, `done (<M>)`, `dropped (<why>)`; the `[<epic> O<n>]` Item link and the outcome's `in <M>` checked both ways against the active sprint; an active epic keeps an open or in-sprint outcome; no done or dropped epic in `docs/epics/`.
- `cargo xtask plan` prints one line per epic (status, outcomes done of all, the sprint an outcome is in, the last steering-log date).
- `cargo xtask archive-milestone` moves done or dropped epics to `docs/archive/epics/`.
- `/sprint-open` and `/sprint-close` name the epic steps (outcome states, steering log).
- TEST-167: tier-A tests on files and on this repository (`docs/epics/landform-erosion.md` passes as it is).

## Impact
- Specs: BUILD-079 and TEST-167 added.
- Code: `xtask/src/{epiclint,speclint,plancmd,archivems,main}.rs`; `.claude/skills/sprint-{open,close}/SKILL.md`.
