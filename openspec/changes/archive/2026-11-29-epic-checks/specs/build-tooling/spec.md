## ADDED Requirements

### Requirement: BUILD-079 spec-lint checks the epic files
`spec-lint` SHALL check every `docs/epics/*.md` (ADR 0131): at most 4,096 bytes; the labels `Created`, `Status`, `Vision`, `Unlocks`, `Directions`, `Non-goals` and `Exit signal`; a `Status` starting `draft`, `active`, `done` or `dropped`; a `## Target outcomes` table whose `State` is `open`, `in <M>`, `done (<M>)` or `dropped (<why>)`.
An exit row of the active sprint whose Item starts `[<epic> O<n>]` SHALL name an active epic whose outcome is `in <M>`, and an outcome `in <M>` SHALL have the active sprint `<M>` with that link.
An active epic SHALL keep an `open` or `in <M>` outcome; a `done` or `dropped` epic SHALL not stay in `docs/epics/`.

Verify: A
Status: active
Source: ADR 0131 (owner 2026-11-28), lead 2026-11-28 (S-Erosion-1 E5), BUILD-076

#### Scenario: Shape
- **WHEN** an epic is over 4,096 bytes, lacks a label, has an unknown status word or an outcome state outside the four forms
- **THEN** spec-lint fails naming the file, the label or the outcome

#### Scenario: The link both ways
- **WHEN** the active sprint links an outcome that is not `in <M>`, an outcome is `in <M>` and `<M>` is closed, not active or lacks the link, or the epic is missing or not active
- **THEN** spec-lint fails naming the exit or the outcome, so `/sprint-close` leaves the outcome to be set to `done (<M>)`, `open` or `dropped (<why>)` before the archive

#### Scenario: Between sprints
- **WHEN** `cargo xtask plan` runs, `archive-milestone` runs, or `/sprint-open` or `/sprint-close` is read
- **THEN** `plan` prints a line per epic (status, outcomes done of all, the sprint an outcome is in, the last steering-log date), `archive-milestone` moves each `done` or `dropped` epic to `docs/archive/epics/`, and the skills name the epic steps
