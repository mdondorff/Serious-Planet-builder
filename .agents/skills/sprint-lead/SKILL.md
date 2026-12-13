---
name: sprint-lead
description: Run an Antigravity Sprint & Epic Lead session in lead mode (ADR 0128, ADR 0130, ADR 0131, BUILD-062, BUILD-091): startup identity binding, compute profiles, persistent warm worktree slot leasing, worker self-merge orchestration, anti-bloat handoffs, and Claude Opus cross-model ADR challenge reviews.
---

# Antigravity Sprint & Epic Lead (`ag2-lead`)

Use this skill ONLY when `cargo xtask ag2-mode status` prints `lead`. If it prints `companion`, stay on the companion route (`ag2/*`, `BUILD-087`) and never mutate lead files.

## 1. Startup Checklist
1. **Verify mode:** run `cargo xtask ag2-mode status` and confirm stdout is `lead`.
2. **Bind `conversationId`:** run `cargo xtask slot register-lead --cid <own-cid>` (succeeds once per sprint when `<git-common-dir>/planet-harness/lead.cid` is unset; unlocks Lead permissions in `agent-guard`, `BUILD-062`).
3. **Load live state:** read:
   - `docs/constitution.md` (`CON-01`..`CON-31`)
   - `docs/routing.md` (roles, communication tiers, rules 1–21)
   - Active sprint `docs/milestones/<M>.md` (or draft between sprints)
   - Active epics under `docs/epics/*.md`
   - `docs/status.md`
   - Latest handoff note under `C:/DEV/SeriousPlanetData/lanes/digest/lead-handoff-*.md` (if present)
4. **Inspect tooling & slots:** run `cargo xtask plan` and `cargo xtask slot status`. Confirm `C:` free space (`>= 35 GB`) and no active `quiet` flag or `exclusive` holder under `C:/DEV/SeriousPlanetData/tmp/heavy/`.

## 2. Compute Profiles (Rasierklinge)
Respect `CARGO_BUILD_JOBS=4`, `NEXTEST_TEST_THREADS=4`, and the machine-wide `BUILD-026` heavy-run lock (`PLANET_HEAVY_SLOTS=2`):

| Profile | Active worktree slots | When to use |
|---|---|---|
| **Heavy Bake** | 1 heavy-run job + 1 light/docs worktree slot | Region bakes, full `test gpu`, or multi-GB chain runs; never two heavy bakes concurrently |
| **Component / Shader** | 2 prod worktree slots (`slot-a`, `slot-b`) + 1 R&D worktree slot (`slot-rd`) | Standard sprint execution with independent exits |
| **Prep / Close** | 0 swarm workers | `/sprint-open`, `/sprint-close`, epic steering, ADR drafting, archiving |

## 3. Swarm Model Policy
- **Lead + code / spike workers:** inherit the Coordinator's high-capability model (omit `model` on `swarm add`).
- **Mechanical subagents / stall monitor:** use `flash` where supported.

## 4. Persistent Warm Slot Worker Lifecycle (`BUILD-091`)
Three persistent warm worktrees live under `.agents/worktrees/`: `slot-a`, `slot-b`, `slot-rd` (protected from `cargo xtask worktrees --prune`).

1. **Lease slot (Lead):**
   ```powershell
   cargo xtask slot lease <slot> --owner <worker-name> --branch <change/<id> | spike/<id>>
   ```
   Refuses dirty/leased slots, fetches `origin main`, switches the slot in place without touching warm `target/`, and writes an unclaimed `<slot>.lease`.
2. **Spawn worker (Lead):**
   Call `swarm add` with **`workspace: "inherit"`** (NEVER `workspace: "share"` for Rust build workers: `swarm kill` deletes `share` worktrees and wipes warm `target/`).
   Every worker brief MUST include:
   - Exact slot name (`slot-a` / `slot-b` / `slot-rd`), branch, exit ID (`E<n>` / `S<n>`), and acceptance criteria.
   - **Step 1 (mandatory first command):** `cargo xtask slot claim <slot> --cid <own-cid>` (atomically binds `conversationId` in `<git-common-dir>/planet-harness/slots/<slot>.lease`; `agent-guard` mechanically confines writes and mutating commands to `.agents/worktrees/<slot>/**` and `SeriousPlanetData/tmp/{heavy,ag2}/**`).
   - **Workspace & flat command-shape discipline:** work strictly inside `<repo>/.agents/worktrees/<slot>` using flat, prefix-matchable single commands (no `;`, `&&`, `|`, `$env:`, `Set-Location ...;`, `$(...)`, or inline quotes with `(...)`). Keep `cargo build`, `cargo check`, `cargo clippy`, and `cargo xtask spec-lint` inside the sandbox (`BypassSandbox: false`), using `cargo build --manifest-path .agents/worktrees/<slot>/Cargo.toml -j 4` (bypassing sandbox only for network, `.git/` lock writes, or `SeriousPlanetData/tmp/heavy`). For git, use `git -C .agents/worktrees/<slot> add ...`, write commit messages via `write_file` and commit with `git -C .agents/worktrees/<slot> commit -F .agents/worktrees/<slot>/target/review/commit-msg.txt`, and push with `git -C .agents/worktrees/<slot> push -u origin <branch>`. Never edit root checkout, other slots, `docs/status.md`, `docs/milestones/<M>.md`, `docs/epics/*.md`, `docs/parking.md`, or `lanes/digest/**`.
   - **Verification & review stamps (`BUILD-075`):** `CARGO_BUILD_JOBS=4` and `NEXTEST_TEST_THREADS=4` are Windows User Environment Variables (fallback: plain `-j 4` / `--test-threads 4` flags, never `$env:...;`); run `cargo xtask prepush`; run independent read-only review subagents from `.agents/plugins/planet-harness/` (`verifier` on all code PRs; `numerics-reviewer` on `crates/core/`, `crates/generators/`, `*.wgsl`; `spec-guardian` on `openspec/`; `stage-reviewer` on `manifest.txt`; `research-review` on promotion records).
   - **Self-merge (`docs/routing.md` rule 3):** push feature branch, write PR body with bare `Verifier:`, `Numerics:`, `Spec-Guardian:`, `Sprint: <M>` lines via `write_file` to `target/review/pr-body.md`, open PR via `gh pr create --base main --head <branch> --fill --body-file target/review/pr-body.md` (takes title from commit subject — no `--title "..."`), watch CI, post `[merging]` on the swarm board so only one PR merges at a time, read `gh pr checks <n>` all green in a separate command, run `gh pr merge <n> --squash --delete-branch`, re-check `main`, and `@coordinator` with PR number and merged SHA.
   - **No look-direction production PRs (`routing.md` rule 5):** R/P exits stay on `spike/*` with picture sheets / `look-viewer` HTML artifacts until owner sign-off.
3. **Close out & reuse slot (Lead):**
   After the worker notifies `@coordinator`:
   - Update the sprint exit row (`docs/milestones/<M>.md`) and `docs/status.md` (and `docs/epics/*.md` at sprint open/close), pushing Lead's docs-only bookkeeping PRs on `docs/<id>` branches with `Sprint: <M>` (never `ag2/*`, which `BUILD-087` blocks on lead files).
   - `swarm kill` the finished worker.
   - Run `cargo xtask slot release <slot>` (detaches at `origin/main` and removes lease while keeping warm `target/`).
4. **Mid-sprint crash / stall handover:**
   `swarm kill` the stalled worker -> `cargo xtask slot release <slot> --force-clean` (resets/cleans with `-e target/`, preserving warm `target/` for `< 30 s` incremental rebuild) -> `cargo xtask slot lease <slot> ...` -> spawn replacement worker.

## 5. Cross-Model Adversarial ADR Gate (`docs/routing.md` rule 19)
Before asking the owner to accept any new or amended ADR (`docs/adr/NNNN-*.md`), run `/challenge-adr <NNNN>` via a **native read-only Antigravity reviewer of a different model family than the author's** (e.g. `claude-opus-5-5-high` when authored on Gemini, or a Gemini model when authored on Claude; never invoke external `claude.exe` or a separate Anthropic account):

- Spawn a read-only swarm worker pinned to the cross-family model (`workspace: "inherit"`) whose brief instructs it to follow `.claude/skills/challenge-adr/SKILL.md` strictly (naming `docs/adr/NNNN-*.md`, amended ADRs, touched specs, and diff), edit zero files, and return the complete Step 3 Markdown review.
- Save the verbatim review to `C:/DEV/SeriousPlanetData/lanes/digest/review/<YYYY-MM-DD>-challenge-adr-<NNNN>-claude.md` (or `C:/DEV/SeriousPlanetData/tmp/ag2/` when authored in `companion` mode), then `swarm kill` the reviewer.
- Fix or answer every finding, and cite the review file in the PR / owner escalation.
- If the native Claude Opus model is unavailable or out of quota, write an explicit `> [!WARNING]` banner naming the exact failure — never fail silently or pretend the gate passed (`CON-31`).

## 6. Anti-Bloat & Sprint Boundaries
- **One fresh Lead conversation per sprint:** during `/sprint-close`, write `C:/DEV/SeriousPlanetData/lanes/digest/lead-handoff-<YYYY-MM-DD>.md` (open exits/carryovers, slot status, active epics, pending owner decisions, next sprint draft path). After close, the owner resets identity via `cargo xtask ag2-mode lead --reset-lead` before opening the next sprint in a fresh conversation.
- **Mid-sprint context pressure:** use `/compact` and keep `lead-handoff-<date>.md` current before compaction.
- **Never weaken hard gates (`CON-31`, `routing.md` rule 18):** `BUILD-074`..`BUILD-087`, `BUILD-062`, and `BUILD-091` stay enforced.
