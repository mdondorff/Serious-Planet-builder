## ADDED Requirements

### Requirement: BUILD-086 A side-track PR lands during a sprint when it moves nothing the sprint measures
`cargo xtask plan --pr` SHALL admit a `change/*` PR whose title names an open item `S<n>` of the active sprint file's `## Side track` section (routing rule 17), as it admits one that names an X or M exit. It SHALL refuse that PR when it changes `docs/tools/stages/manifest.txt`, a golden named on the section's `Sprint views:` line, or the declaration of a constant named on its `Stage versions:` line.

Verify: A
Status: active
Source: owner 2026-11-29 (routing rules 17 and 18), lead 2026-11-29 (S-Erosion-2 E2), BUILD-074, BUILD-076, BUILD-048
Detail:
- the pr-gate gives `plan --pr` the PR's Rust diff (`git diff -U0`, `--diff-file`; a git error fails the check) and the sprint file as the merge base has it (`--base-sprint-file`), so a PR cannot admit itself or empty the two lists; a base without the section admits nothing, and a local run without the option reads the working tree;
- a declaration is a changed line that starts, after its visibility, with `const NAME:`;
- every item the title names must be open and is checked;
- a title that names an unlisted `S<n>` or nothing is refused as before: a `change/*` PR names an X or M exit, a promoted P exit or an open side-track item;
- the overdue rule (BUILD-074) and the R and P firewall still apply to a side-track PR;
- a golden is named by its file stem, on any adapter.

#### Scenario: An open item
- **WHEN** a `change/*` PR is titled `S1: ...`, S1 is open in the section, and the PR changes no manifest, no named golden and no named constant
- **THEN** `plan --pr` passes it

#### Scenario: Output the sprint measures
- **WHEN** such a PR changes the stage manifest, a golden named on `Sprint views:` or a constant named on `Stage versions:`
- **THEN** `plan --pr` refuses it, naming the item and the path or constant

#### Scenario: Not a side-track item
- **WHEN** a `change/*` PR is titled with a done, dropped or vetoed item, an `S<n>` the section does not list, or no exit and no item
- **THEN** `plan --pr` refuses it as before


## MODIFIED Requirements

### Requirement: BUILD-076 Spec-lint checks the sprint process's files
`cargo xtask spec-lint` SHALL fail the sprint process's files (ADR 0130) where they break the caps, the archive rule, the routing table, the research package header or the exit-cell diff check of the scenarios below.
A sprint file is a milestone file with an `Opened:` line (BUILD-074); an older milestone file and its folder keep no cap.
A sprint file's `## Side track` section (BUILD-086) stays out of the 4,096 bytes and has a cap of its own, 1,536.
The diff check SHALL run against the merge base with `origin/main`, as BUILD-040 does, and SHALL check nothing without git or a base.

Verify: A
Status: active
Source: ADR 0130 point 6 (proposed, applied while proposed; owner 2026-11-27); ADR 0120 point 10; lead 2026-11-27 (the core build's item 4)

#### Scenario: The byte caps
- **WHEN** a sprint file (active, draft or closed) is over 4,096 bytes without its `## Side track` section, that section is over 1,536 bytes, a record `docs/milestones/<M>/<E>-record.md` of a sprint over 4,096, or a sprint's `docs/milestones/<M>-report.md` over 6,144
- **THEN** spec-lint names the file and its bytes and fails

#### Scenario: A closed sprint outside the archive
- **WHEN** a sprint file in `docs/milestones/` has a `Status:` starting `closed`
- **THEN** spec-lint fails, naming `docs/archive/<M>/` and `cargo xtask archive-milestone <M>`

#### Scenario: The routing table
- **WHEN** `docs/routing.md` has no `## Rules` section, the section is not a table with the columns # and Check, a row's Check cell is empty, or a numbered rule line stands outside the table
- **THEN** spec-lint names the rule and fails; a Check cell names the check that enforces the rule, or `judgement`

#### Scenario: The research package header
- **WHEN** a `spikes/<name>/results/results.md` opened on or after 2026-11-27 (its `Opened:` date) or titled `# SPIKE-<n>` with n from 145 lacks a value on any of `Opened`, `Exit`, `Question`, `Hypothesis`, `Constraints`, `Out of scope`, `Evaluation (quantitative)`, `Evaluation (visual)`, `Falsifier`, `Code location`; or, once it has a `Decision:` line, lacks `Finding:`, has a decision other than continue, revise, reject or promote, or promotes without `Research-Review: ready (...)`
- **THEN** spec-lint names the file and the label and fails; older spikes are exempt; a package without a `Decision:` line is read as open, so a close that omits it is not caught

#### Scenario: The exit-cell diff check
- **WHEN** an exit row of the active sprint file was added, removed or changed in its Item, Mode, Done when, Gate, Park or Lane cell since the merge base, and no added `## Changes` line `- YYYY-MM-DD | <cell> | <old -> new> | <who decided>` names its exit ID
- **THEN** spec-lint names the exit and fails; a malformed added line fails; State and Result move without a line; a draft and a sprint file not at the base are not checked

#### Scenario: The side-track section
- **WHEN** a sprint file's `## Side track` section lacks the `Stage versions:` or `Sprint views:` line, lists more than three open items, gives an item no source, repeats an ID, uses an ID that is not `S<n>`, has a state other than open, done, dropped or vetoed, or gives an open item a cell other than `no, because ...` on whether it affects the sprint's work
- **THEN** spec-lint and `plan` fail, naming the item or the section
