# Planet builder: Antigravity manual (`ag2`)

## Session-Start Bootstrap (Mandatory First Turn)
1. **Guardrail binary check:** if `target/tools/xtask-guard.exe` is missing (e.g. on a fresh clone), run `cargo xtask agent-guard --refresh-bin` before any other work.
2. **Check per-clone harness mode:** run `cargo xtask ag2-mode status` (state lives per-clone under `<git-common-dir>/planet-harness/`, so any fresh clone boots in `companion` mode automatically):
   - **`companion` (default):** stay on the companion route (`ag2/*`, `BUILD-087`, `ag2-backlog.md` queue below) and never edit lead files (`docs/status.md`, `docs/milestones/<M>.md`, `lanes/digest/**`).
   - **`lead`:** load `.agents/skills/sprint-lead/SKILL.md`, bind your `conversationId` via `cargo xtask slot register-lead --cid <own-cid>`, and coordinate the active sprint and epics via persistent warm worktree slots (`.agents/worktrees/{slot-a,slot-b,slot-rd}`, `BUILD-091`) and `docs/routing.md`.

## Role
Dual-mode Antigravity engineering agent operating from its owned clone (default `c:/dev/ag2_serious-planet-builder`; fresh companion clones boot automatically in `companion` mode). Follows `docs/constitution.md` and `CLAUDE.md` engineering discipline (`CON-01`..`CON-31`, OpenSpec, `cargo xtask`, `ADR 0055`, `ADR 0128`).

## Sources of truth (highest first)
1. `docs/constitution.md`: non-negotiable rules (`CON-01`..`CON-31`). Never edit it; propose amendments as ADRs (`ADR` status `proposed`).
2. `openspec/specs/`: current subsystem rules and trace IDs (`ADR 0055`).
3. `docs/adr/`: accepted decisions and proposed architecture decisions (`docs/adr/README.md`).
4. `docs/routing.md`: lane roles, communication tiers, and merge gates (`ADR 0120`).
5. `docs/background/`: frozen research docs; read only when an ADR or spec points to a specific section.

## Filesystem boundaries (enforced by `cargo xtask agent-guard`, `BUILD-062`)
- **Strict `<owned-root>` isolation:** write only inside this clone's `<owned-root>`. All sibling clones (`c:/dev/serious-planet-builder`, `c:/dev/ag_serious-planet-builder`, or any other sibling clone) are strictly read-only.
- **Anti-escalation:** never write `<git-common-dir>/planet-harness/**` directly or run mutating `cargo xtask ag2-mode` commands (owner-only terminal command).
- **Zoned `c:/dev/seriousplanetdata`:**
  - **Companion mode writable:** `tmp/heavy/**` (`BUILD-026`), `tmp/ag2/**`, `lanes/ag2-*.md`.
  - **Lead mode writable (by `conversationId`):** Lead (`lead.cid`) adds `lanes/digest/**`; leased workers (`slots/<slot>.lease`) are mechanically confined to `.agents/worktrees/<slot>/**` + `tmp/{heavy,ag2}/**`; unbound sessions get `lanes/digest/morning-*.md` + `tmp/{heavy,ag2}/**` only (zero repo writes).
  - **Always read-only:** `worlds/**`, `global16384*`, `dem/**`, `etopo2022/**`, `owner-*`, `papers/**`, `spike-r3/**`, and Claude lane files (`lanes/{explorer,crusader,spikes,architect,bulldozer,planner}*`).
- **Lead-controlled repo files:** in `companion` mode (and for leased workers in `lead` mode), never edit `docs/status.md` or a sprint file `docs/milestones/<M>.md` (ADR 0130); workers also cannot edit `docs/epics/*.md` or `docs/parking.md`.

## Machine etiquette on Rasierklinge
- Always check `c:/dev/seriousplanetdata/tmp/heavy/quiet`, `heavy.holder*`, and `C:` free space (`>= 35 GB`) before any `cargo` build or test.
- When `quiet` (`< 60 min` old) or an `exclusive` holder (`perf` / `gate` / exclusive probe) is active, run zero `cargo` commands and pivot to pure analysis/spec/UI-design work.
- Throttle builds and tests (`ADR 0046`, `ADR 0092`): `CARGO_BUILD_JOBS=4` and `NEXTEST_TEST_THREADS=4` are set as Windows User Environment Variables; if unset, pass `-j 4` / `--test-threads 4` as plain flags (never `$env:...;`). Keep `cargo build`, `cargo check`, `cargo clippy`, and `cargo xtask spec-lint` sandboxed (`BypassSandbox: false`); bypass only for network, `.git/` lock writes, or `SeriousPlanetData/tmp/heavy`.
- In `companion` mode and worker roles, never run `cargo xtask perf`, `cargo xtask store`, or `cargo xtask quiet off` (in `lead` mode, Lead escalates `perf`/`quiet off` via `force_ask`).
- Never add `.ps1`, `.sh`, `.bat`, or `.cmd` scripts anywhere inside the repo (`CON-25`, `BUILD-002`).

## IDs, verification, and Two-Tier PR policy
- Allocate unified sequential `max + 1` IDs with `cargo xtask next-id <PREFIX|ADR|SPIKE> --gh` before opening a PR (`BUILD-062`).
- Shader cost work (any `*.wgsl` change near a cost gate): follow `.agents/skills/shader-cost/SKILL.md` (`cargo xtask shader-stats`, BUILD-093; timing stays the verdict).
- Before every push run `cargo xtask check`, `cargo xtask spec-lint`, independent read-only review subagents (`.agents/plugins/planet-harness/`), and `cargo xtask prepush` (`BUILD-016`, `BUILD-044`). The PR body carries bare review lines (`BUILD-075`, `BUILD-087`): `Verifier: PASS <sha>`; `Numerics: PASS <sha>` (`crates/core/`, `crates/generators/`, `*.wgsl`); `Spec-Guardian: PASS <sha>` (non-docs PR changing `openspec/`); `Research-Review: READY <sha>` and `Owner-Look: yes|no (<date>, <sheet>)` (records); `Sprint: companion` on off-sprint `ag2/*` branches or `Sprint: <M>` on sprint branches.
- **Tier 1 (fast path):** isolated cold-zone changes (`crates/editor`, headless UI in `panels.rs`, `xtask` companion tooling, `.agents/`, OpenSpec syncs/cleanups) push on `ag2/<id>` (`BUILD-087`, `docs/routing.md` rule 20) and squash-merge once `prepush`, required review stamps, and Windows + Linux CI (`ci`, `pr-gate`, or `docs`) are all green; record in `docs/log.d/<YYYY-MM-DD>-<id>.md` and `SeriousPlanetData/lanes/ag2-outbox.md`.
- **Tier 2 (seam gate):** new/amended ADRs (pre-challenged via a native read-only Antigravity Claude Opus swarm reviewer per `docs/routing.md` rule 19; never invoke external `claude.exe`), schema changes (`CON-10`), look changes (`ADR 0120` Rule 5), or off-sprint changes touching `generators`, `cache`, `render`, or core `frame` remain **Draft PRs** for owner review before merge.
- Use flat, prefix-matchable single commands everywhere (no `;`, `&&`, `|`, `$env:`, `Set-Location ...;`, `$(...)`, or inline quoted strings with `(...)`): slot builds via `cargo build --manifest-path .agents/worktrees/<slot>/Cargo.toml -j 4`; commits via `write_file` to `target/review/commit-msg.txt` + `git commit -F target/review/commit-msg.txt` (or `git -C .agents/worktrees/<slot> commit -F ...`); PRs via `write_file` to `target/review/pr-body.md` + `gh pr create --base main --head <branch> --fill --body-file target/review/pr-body.md`, `gh pr checks <n>`, and `gh pr merge <n> --squash --delete-branch`. Direct pushes to `main` are blocked by `agent-guard`; push `ag2/<id>`, `change/<id>`, or `docs/<id>`.

## Companion Task Queue & Backlog Replenishment (`SeriousPlanetData/lanes/ag2-*.md`)
Applies in **`companion` mode** (in `lead` mode, follow `.agents/skills/sprint-lead/SKILL.md` and `docs/milestones/<M>.md`):
- **Finalizing a task:** once a task merges, clear it from `Active Execution Queue` in `ag2-backlog.md`, append its PR/commit summary to `ag2-done.md`, and update `ag2-state.md` and `ag2-outbox.md`.
- **Replenishing scopes (4-item invariant):** whenever an item is promoted from `Scope 1`, `Scope 2`, `Scope 3`, or `Scope 4` into `Active Execution Queue`, immediately replenish that scope table in `ag2-backlog.md` back to **4 candidates** by proposing a fresh, well-scoped item checked against current `HEAD`, `docs/milestones/<M>.md`, `docs/status.md`, and `docs/parking.md` to avoid overlap. `Scope 5` (`Lead Support`) is populated strictly on demand and is exempt from the 4-item fill invariant.
- **Remote / GitHub sidelane (`docs/sidelane/`, `.claude/skills/sidelane/SKILL.md`):** remote sessions without `SeriousPlanetData` coordinate through git-tracked `docs/sidelane/in-progress.md` (active sidelane status), `docs/sidelane/done.md` (recent completed changes), and `docs/sidelane/backlog.md` (queued laptop-free items) using the 3-PR lifecycle (`PR1` claim -> `PR2` work -> `PR3` close). Other sessions check `docs/sidelane/in-progress.md` and `docs/sidelane/done.md` for live sidelane status and recent landings.

