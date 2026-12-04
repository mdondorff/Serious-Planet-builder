## ADDED Requirements

### Requirement: BUILD-087 The companion route (`ag2/*`) lands cold-zone PRs during an active sprint
`cargo xtask plan --pr` SHALL admit an `ag2/*` branch during an active sprint without naming an exit or side-track item only when every changed path stays out of hot engine crates (`crates/core/`, `crates/generators/`, `crates/cache/`, `crates/render/`, `crates/frame/`, `*.wgsl`), protected lead files (`docs/status.md`, `docs/milestones/`), `docs/tools/stages/manifest.txt`, `tests/goldens/`, and any constant listed on `Stage versions:`. `cargo xtask pr-body-check` SHALL accept `Sprint: companion` (beside `Sprint: <M>`) on `ag2/*` branches only, while keeping all BUILD-044 and BUILD-075 review stamps, the R/P firewall, and the overdue rule enforced.

Verify: A
Status: active
Source: owner 2026-12-04 (Option A; routing rule 20), ADR 0128, BUILD-062, BUILD-074, BUILD-075, BUILD-086

#### Scenario: Cold-zone companion PR
- **WHEN** an `ag2/*` PR during an active sprint changes cold companion paths (`crates/editor/`, `crates/app/`, `crates/world-def/`, `xtask/`, `openspec/`, `.agents/`, `GEMINI.md`) and carries `Sprint: companion` (or `Sprint: <M>`) plus required `Verifier:` and `Spec-Guardian:` stamps
- **THEN** `pr-body-check` and `plan --pr` pass it without requiring an active sprint exit or side-track row

#### Scenario: Blocked paths and non-companion branches
- **WHEN** an off-sprint `ag2/*` PR changes a hot crate, `*.wgsl`, `docs/status.md`, `docs/milestones/`, `docs/tools/stages/manifest.txt`, `tests/goldens/`, or a `Stage versions:` constant, or when a `change/*` branch carries `Sprint: companion`
- **THEN** `plan --pr` or `pr-body-check` refuses the PR, naming the blocked path, constant, or branch rule; overdue non-docs PRs and unpromoted R/P exit PRs remain refused as in BUILD-074

## MODIFIED Requirements

### Requirement: BUILD-074 The plan command checks a sprint file
#### Scenario: The firewall
- **WHEN** `plan --pr TITLE [--branch B] [--body-file F] [--files F] PATH...` names an R or P exit that is not promoted (in the title or on a body `Exit:` line) and a path neither docs-only nor under `spikes/`, a `change/*` branch names no X or M exit, no promoted P exit and no open side-track item (BUILD-086), an off-sprint `ag2/*` branch touches a path blocked by BUILD-087, or the sprint is past `Closes by` and the PR is not docs-only and does not change the sprint file (the stand-in for closing, carrying or parking an exit)
- **THEN** it fails with a line per refusal; docs-only paths are `docs/`, `openspec/`, `.claude/`, `.agents/`, a root `*.md`, `spikes/**/results/**` and `spikes/README.md`; without an active sprint file it checks nothing

### Requirement: BUILD-075 The PR-body check also needs the review lines by path, for records and for the active sprint
- `Sprint: <M>` table row accepts `companion` on an `ag2/*` branch (`BUILD-087`).
