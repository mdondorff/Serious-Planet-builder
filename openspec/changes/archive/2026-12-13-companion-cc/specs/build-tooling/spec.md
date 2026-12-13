## RENAMED Requirements
- FROM: `### Requirement: BUILD-087 The companion route (`ag2/*`) lands cold-zone PRs during an active sprint`
- TO: `### Requirement: BUILD-087 The companion route (`ag2/*`, `cc/*`) lands cold-zone PRs during an active sprint`

## MODIFIED Requirements

### Requirement: BUILD-062 Dual-mode agent guardrails and unified ID allocator
`cargo xtask agent-guard` SHALL read a `PreToolUse` JSON payload (including `conversationId` and `workspacePaths`) on stdin and emit a JSON decision (`allow`, `deny`, or `force_ask`) enforcing sibling-workspace write isolation around `<owned-root>`, per-clone dual-mode (`companion` or `lead`) and `conversationId`-scoped role isolation from `<git-common-dir>/planet-harness/`, zoned `SeriousPlanetData` writes, zero script files (`BUILD-002`), cargo yielding under `quiet` or exclusive locks, and `git push` / `gh repo` safety. `cargo xtask ag2-mode [status|companion|lead] [--reset-lead]` SHALL manage per-clone mode and lead identity. `cargo xtask next-id <PREFIX|ADR|SPIKE>` SHALL print the next contiguous `max + 1` identifier. `.agents/**` SHALL match `.claude/**` in `DOCS_PATTERNS`.

Verify: A
Status: active
Source: ADR 0128, owner (2026-12-09 dual-mode harness; 2026-12-13 routing rule 21; 2026-12-13 the Claude companion), CON-23, CON-25, BUILD-002, BUILD-026, BUILD-044
Detail:
- Per-clone state lives under `<git-common-dir>/planet-harness/` (`mode.txt`, defaulting to `companion` when absent; `lead.cid`; `slots/*.lease`), shared across the clone root and its worktrees so any fresh clone boots in `companion` mode.
- Hard-denied in every mode and role: `docs/constitution.md`, sibling workspaces outside `<owned-root>`, direct writes to `<git-common-dir>/planet-harness/**`, mutating `cargo xtask ag2-mode` invocations, Claude lane files (`lanes/{explorer,crusader,spikes,architect,bulldozer,planner,cc}*`, `cc` the Claude companion's backlog files), direct/bare/force `git push` to `main`/`master`, `gh repo delete|archive`, repository scripts (`BUILD-002`), and `cargo` under `quiet` (< 60 min) or `exclusive` locks.
- `companion` mode denies `docs/status.md`, `docs/milestones/<M>.md`, `lanes/digest/**`, `perf`, `quiet off`, and lead-only `slot <lease|claim|release|destroy|register-lead>`, allowing owned-clone files, `tmp/{heavy,ag2}/**`, `lanes/ag2-*.md`, `slot status`, and pre-cutover `slot init`.
- `lead` mode resolves role by `conversationId`:
  - Lead (`cid == lead.cid`): allows root checkout, `docs/status.md`, `docs/milestones/<M>.md`, `docs/epics/*.md`, `docs/parking.md`, `lanes/digest/**`, `lanes/ag2-*.md`, `tmp/{heavy,ag2}/**`, and `slot <init|status|lease|release|destroy>`; `perf` and `quiet off` return `force_ask`.
  - Leased worker (`cid` matches `slots/<slot>.lease`): confines writes and mutating commands to `<owned-root>/.agents/worktrees/<slot>/**` and `tmp/{heavy,ag2}/**`, denying root checkout, other slots, `docs/status.md`, `docs/milestones/<M>.md`, `docs/epics/*.md`, `docs/parking.md`, `lanes/digest/**`, claiming other slots, and privileged `slot` subcommands.
  - Unbound `cid` (or missing `conversationId`): denies all repo writes, allowing `lanes/digest/morning-*.md`, `tmp/{heavy,ag2}/**`, `slot status`, `slot claim`, and `slot register-lead` (only when `lead.cid` is unset).

#### Scenario: Companion guardrails and sequential ID allocation
- **WHEN** `agent-guard` receives writes targeting a sibling repo outside `<owned-root>`, an unapproved `SeriousPlanetData` path, `cargo xtask check` while `quiet` is active, a direct `git push` to `main`/`master`, a bare `git push`, or a force-push, and `next-id` scans specs, lanes, and open PRs
- **THEN** sibling paths, unapproved data paths, direct/bare/force pushes, and `cargo` under `quiet` or `exclusive` are denied, explicit feature-branch pushes, commit messages, and owned paths allow, and `next-id` prints `max + 1`

#### Scenario: Lead-mode conversationId isolation and anti-escalation
- **WHEN** `mode.txt` is `lead` and `agent-guard` receives tool calls from the registered `lead.cid`, a worker `cid` bound to `slots/slot-a.lease`, and an unbound `cid`
- **THEN** Lead writes to `docs/status.md` and `lanes/digest/**` allow and `perf`/`quiet off` return `force_ask`; the worker is confined to `.agents/worktrees/slot-a/**` and `tmp/{heavy,ag2}/**`; the unbound `cid` is denied repo writes while allowed `lanes/digest/morning-*.md`, `slot claim`, and unset `slot register-lead`; and mutating `ag2-mode` or `planet-harness/**` is denied in every role

### Requirement: BUILD-087 The companion route (`ag2/*`, `cc/*`) lands cold-zone PRs during an active sprint
`cargo xtask plan --pr` SHALL admit a companion branch (`ag2/*` for the Antigravity companion, `cc/*` for the Claude companion) during an active sprint without naming an exit or side-track item only when every changed path stays out of hot engine crates (`crates/core/`, `crates/generators/`, `crates/cache/`, `crates/render/`, `crates/frame/`, `*.wgsl`), protected lead files (`docs/status.md`, `docs/milestones/`), `docs/tools/stages/manifest.txt`, `tests/goldens/`, and any constant listed on `Stage versions:`. `cargo xtask pr-body-check` SHALL accept `Sprint: companion` (beside `Sprint: <M>`) on companion branches only, while keeping all BUILD-044 and BUILD-075 review stamps, the R/P firewall, and the overdue rule enforced.

Verify: A
Status: active
Source: owner 2026-12-04 (Option A; routing rule 20), owner 2026-12-13 (the Claude companion's `cc/*`), ADR 0128, BUILD-062, BUILD-074, BUILD-075, BUILD-086

#### Scenario: Cold-zone companion PR
- **WHEN** an `ag2/*` or `cc/*` PR during an active sprint changes cold companion paths (`crates/editor/`, `crates/app/`, `crates/world-def/`, `xtask/`, `openspec/`, `.agents/`, `GEMINI.md`) and carries `Sprint: companion` (or `Sprint: <M>`) plus required `Verifier:` and `Spec-Guardian:` stamps
- **THEN** `pr-body-check` and `plan --pr` pass it without requiring an active sprint exit or side-track row

#### Scenario: Blocked paths and non-companion branches
- **WHEN** an off-sprint `ag2/*` or `cc/*` PR changes a hot crate, `*.wgsl`, `docs/status.md`, `docs/milestones/`, `docs/tools/stages/manifest.txt`, `tests/goldens/`, or a `Stage versions:` constant, or when a `change/*` or `claude/*` branch carries `Sprint: companion`
- **THEN** `plan --pr` or `pr-body-check` refuses the PR, naming the blocked path, constant, or branch rule; overdue non-docs PRs and unpromoted R/P exit PRs remain refused as in BUILD-074

### Requirement: BUILD-074 The plan command checks a sprint file
A milestone file with an `Opened:` line SHALL be read as a sprint file (ADR 0130 point 1); any other keeps BUILD-053's form.
`cargo xtask plan` and `cargo xtask spec-lint` SHALL fail a sprint file whose header, exit rows, records or decisions break the shape and the limits of the scenarios below: at most 7 days, at most 5 exits, a record for each promoted or parked row, at most 3 open decisions, and only safe defaults taken on silence (A1).
`plan` SHALL print `overdue` past `Closes by`, and the decisions past their `By` date.
`plan --pr` SHALL check one PR against the R/P firewall and the overdue rule.

Verify: A
Status: active
Source: ADR 0130 points 1-6 (proposed, applied while proposed; owner 2026-11-27); amendments A1 and A4 (lead, 2026-11-27); lead 2026-11-27 (the draft state)

#### Scenario: The shape
- **WHEN** a sprint file is read
- **THEN** it holds a `Status:` line starting `active`, `draft` or `closed`; one line `Opened: <date>   Closes by: <date>   Owner look: <date> | none   R&D lane: <lane>` (dates `YYYY-MM-DD`); an `Objective:` line; an `Out of scope:` line with its `- ` lines; under `## Exit items` a table with the columns #, Item, Mode, Done when, Gate, Park, Lane, State, Result; under `## Decisions` a table with the columns #, Decision, Lead's recommendation, Default, By, State

#### Scenario: The header
- **WHEN** a date is missing or not a calendar date, `Closes by` is before `Opened` or more than 7 days after it, `Owner look` is neither a date nor `none`, `R&D lane` or `Objective` is empty, or `Out of scope` names nothing
- **THEN** plan names the line and fails

#### Scenario: The exit rows
- **WHEN** there is no exit row or more than 5, an exit ID twice, an empty Item, Done when, Gate, Park, Lane or State cell, a mode other than R, P, X, M, a Gate part (`;`-separated) not `<class>: ...` with a class of `num`, `func` (or `fun`), `dom` or `look`, a state other than `open`, `running`, `look-pending`, `waiting-owner`, `done <date>`, `promoted <record>`, `parked <record>`, `carried <M>`, or a promoted row that is not P
- **THEN** plan names the exit and the cell and fails

#### Scenario: The records
- **WHEN** a promoted or parked row's record (a bare name in `docs/milestones/<M>/`, a path with `/` from the repository root) is missing or has no table with the columns criterion, class and verdict; a promotion record has a `fail` or empty verdict; or a promotion or park record takes an exception on a `num` criterion
- **THEN** plan names the exit, the record and the criterion and fails

#### Scenario: The decisions
- **WHEN** more than 3 decisions are open (state empty, `open` or `waiting-owner`), a decision has no Default or no `By` date, or a decision in state `default taken ...` has a default other than park, keep-off or keep today's
- **THEN** plan fails, printing `capped` for the first; past `By`, an open decision is printed as firing when its default is park, keep-off or keep today's, and otherwise as `waiting-owner`

#### Scenario: The queue
- **WHEN** an active sprint's exit is open (not done, promoted, parked or carried) and no queue row of `docs/status.md` names it
- **THEN** plan fails as in BUILD-053

#### Scenario: The firewall
- **WHEN** `plan --pr TITLE [--branch B] [--body-file F] [--files F] PATH...` names an R or P exit that is not promoted (in the title or on a body `Exit:` line) and a path neither docs-only nor under `spikes/`, a `change/*` branch names no X or M exit, no promoted P exit and no open side-track item (BUILD-086), an off-sprint companion branch (`ag2/*`, `cc/*`) touches a path blocked by BUILD-087, or the sprint is past `Closes by` and the PR is not docs-only and does not change the sprint file (the stand-in for closing, carrying or parking an exit)
- **THEN** it fails with a line per refusal; docs-only paths are `docs/`, `openspec/`, `.claude/`, `.agents/`, a root `*.md`, `spikes/**/results/**` and `spikes/README.md`; without an active sprint file it checks nothing

#### Scenario: Not checked
- **WHEN** a sprint relies on the gate-ledger park counters, a criterion's date set against the exit's first ledger row, A2's `decision:`/`look:` rule or the capped-state row limit
- **THEN** plan does not check it (the combined plan's item 3b and the lead's reading)
