## Why
Owner, 2026-12-13: Antigravity (`ag2-lead`) is the only lead (routing rule 21); Claude moves to a companion role beside the `ag2` companion of ADR 0128, with owner-directed work and its own process-kept backlog. The companion route (BUILD-087) admits only `ag2/*`, so a Claude companion PR has no route during an active sprint.

## What Changes
- BUILD-087 (renamed, modified): the companion route admits `ag2/*` and `cc/*` with the same refused paths, review stamps, R/P firewall and overdue rule; `Sprint: companion` is accepted on both prefixes only (not on `change/*` or Claude Code's `claude/*` session branches).
- BUILD-074 (modified): its firewall line names the companion branches (`ag2/*`, `cc/*`).
- BUILD-062 (modified): `agent-guard` also denies the Claude companion's backlog files (`lanes/cc-*`), as it denies the other Claude lane files.
- xtask: one `COMPANION_BRANCH_PREFIXES` list in `sprintfile.rs` used by `plan --pr` and `pr-body-check`; tier-A tests for `cc/*`.
- Process (not spec): `docs/routing.md` rows (the `claude-companion` row; the `sonnet-*` lanes archived 2026-12-13, owner) and rules 20-21, `docs/routing-companion-cc.md`, the `companion` skill, `CLAUDE.md`.

Expected golden changes: none.
