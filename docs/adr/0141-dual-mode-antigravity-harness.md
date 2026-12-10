# 0141 Dual-mode Antigravity harness (`companion` and `lead`)
Status: proposed (ag2-antigravity, 2026-12-10)
Date: 2026-12-10
Source: owner (2026-12-09 dual-mode harness), `ADR 0120`, `ADR 0121`, `ADR 0128`, `ADR 0130`, `ADR 0131`, `BUILD-062`, `BUILD-087`, `BUILD-091`

## Context
- `ADR 0128` confined Antigravity (`ag2`) to a companion lane alongside `opus-architect`, denying writes to lead-owned sprint, epic, status, and digest files.
- Running Antigravity as the active Sprint and Epic Lead when Claude capacity is constrained requires granting lead authority to one dedicated clone while keeping fresh clones safely in companion mode.
- Ephemeral swarm worktrees wipe Cargo `target/` caches on teardown, forcing cold rebuilds on worker handovers.
- Single-model self-review weakens the `/challenge-adr` gate (`docs/routing.md` rule 19), while invoking an external CLI depends on a separate personal account and OAuth session.

## Options
1. **Shared machine-wide mode flag in `SeriousPlanetData`:** simple, but leaks lead authority into every concurrent clone.
2. **Thin executor under `opus-architect` (`ADR 0120` Consequences):** keeps one lead, but still depends on Claude capacity to run sprints.
3. **Per-clone dual mode with role guardrails, persistent warm worktree slots, and in-harness cross-model review:** isolates clones and worker conversations, preserves Cargo caches, and keeps ADR challenges inside the harness.

## Decision
1. **Per-clone dual mode (amends `ADR 0128` points 2 and 5):** Harness state lives per clone under git's common directory and defaults to `companion` when absent; mode changes and lead resets are owner-only terminal commands (`BUILD-062`).
2. **Single active lead and role guardrails (amends `ADR 0120` point 1 and `ADR 0128` point 4):** Strictly one lead (`opus-architect` or `ag2-lead`) is active at a time (`docs/routing.md` rule 21); while `ag2-lead` leads, Claude lanes are paused, sprint-exit workers self-merge under `ADR 0120` point 2, Tier 2 seam PRs go to the owner, and per-conversation guardrails scope writes by role (`BUILD-062`).
3. **Persistent warm worktree slots (`BUILD-091`):** Swarm build workers operate inside persistent gitignored worktree slots under `.agents/worktrees/` that switch branches in place without deleting `target/` and are protected from worktree pruning.
4. **In-harness cross-model ADR review (`docs/routing.md` rule 19):** Proposed or amended ADRs authored in Antigravity are challenged before owner review by a read-only reviewer of a different model family spawned inside the harness (never via an external account/CLI), reporting model or quota errors loudly (`CON-31`).

## Consequences
- `cargo xtask ag2-mode lead` is not enabled until the owner accepts this ADR (`CON-31`).
- Threat model: `agent-guard` is a guardrail against accidental cross-boundary writes, not an OS sandbox against an adversarial agent; a reviewer is read-only by brief in `companion` mode and additionally write-denied as Unbound in `lead` mode.
- Harness state changes only through role-gated `cargo xtask` subcommands (`BUILD-062`, `BUILD-091`); concrete file names, subcommands, model IDs, and plugin packaging live in the specs and `docs/routing.md` (`ADR 0055`).
- Verified by Tier-A test suites in `xtask` (`BUILD-062`, `BUILD-091`, `TEST-229`) and `spec-lint`.

## Licences of adopted code or techniques
Pure Rust standard library (`xtask`) and repository markdown/JSON configuration.
