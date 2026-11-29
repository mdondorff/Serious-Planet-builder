## ADDED Requirements

### Requirement: TEST-167 The epic checks are tested on files and on the repository
Tier-A tests of `xtask/src/epiclint.rs` SHALL cover the shape (size, labels with and without a note, status words, the four outcome states and the refused ones), the Item link, the lifecycle both ways with an active, a closed and a draft sprint, an active epic with nothing left, a finished epic in `docs/epics/`, `plan`'s line per epic and `archive-milestone`'s moves.
A test SHALL run the checks on this repository's epics and sprints and see none, so `docs/epics/landform-erosion.md` passes as it is.

Verify: A
Status: active
Source: lead 2026-11-28 (S-Erosion-1 E5), BUILD-079, ADR 0131

#### Scenario: The repository's epic
- **WHEN** the checks and `plan` run on the repository
- **THEN** `landform-erosion` passes and `plan` prints its line
