# Planet builder: agent operating manual

## What this is
A planet-scale generator, editor and real-time renderer: Rust + wgpu, one binary with three run modes (editor/viewer, `generate` headless CLI, `test-render` headless harness). Developed spec-first with OpenSpec. Primary machine: "Rasierklinge" (Windows 11, RTX 3080 Ti Laptop GPU with 16 GB VRAM, 32 GB RAM).

## Sources of truth (highest first)
1. `docs/constitution.md`: non-negotiable rules. Read it at the start of every session. Never edit it; propose amendments as ADRs.
2. `openspec/specs/`: current subsystem specs, the single home of current rules (every normative number, budget, limit and format; ADR 0055). Read only the 2–3 specs your task touches.
3. `docs/adr/`: accepted decisions and why they were made. Edit accepted ADRs only per ADR 0078.
4. `docs/background/`: frozen research and setup docs. **Read only when an ADR, spec or task points at a specific section**. Never treat them as requirements, never update them.

Working files: `docs/status.md` (forward state only: owner items, queue, stop report, tracked), `docs/log.md` and `docs/log.d/` (the current milestone's log; read it with `cargo xtask log`), `docs/spikes.md` (spike register), `docs/learnings.md` (findings, each with a scope). Finished milestones are archived in `docs/archive/<M>/` by the `housekeeping` skill. `docs/README.md` maps every folder.

## Commands (always via xtask)
- `cargo xtask` alone lists every command.
- `cargo xtask test fast`: tier A for changed crates (<= 20 s)
- `cargo xtask test`: tiers A + B on the software adapter
- `cargo xtask test gpu`: tier C goldens and debug views
- `cargo xtask test gpu --real`: the same on the discrete GPU. Run it yourself when real-GPU evidence helps, never in a perf window. Its golden candidates go through `golden-review` (ADR 0017).
- `cargo xtask spec-lint`: trace IDs, tiers, requirement coverage
- `cargo xtask accept <milestone>`: milestone acceptance
- `cargo xtask repro <bundle>`: replay a repro bundle
- `cargo xtask golden-review [--proposal <file>] [--extra <dir>]... [--apply]`: classify golden candidates under ADR 0017 (the `golden-review` skill)
- `cargo xtask shader-stats`: the driver's registers, local memory, stack and code size per WGSL entry point (BUILD-093); every shader cost change goes through the `shader-cost` skill: measure, one change, re-measure, then REND-077 timing
- `cargo xtask perf`: Rasierklinge only; the readiness gate (ADR 0020) refuses an unready machine (`--machine-ready`: the owner's override). Runs only in a window the lead authorizes (`docs/routing.md`)

Until an xtask command exists, create it in `xtask/`, not a script. The shell is Git Bash on Windows; keep commands portable, never add `.sh` or `.ps1` files.

**Sessions and routing:** read `docs/routing.md` at session start; a lane reports per its table. Work only on exit items of the current milestone (ADR 0120).

## How to work
1. Pick up work as an OpenSpec change (`openspec/changes/<id>/`): proposal, design, tasks, spec deltas. Keep changes small (one subsystem, one step).
2. For each task: write the failing test at the cheapest tier that can falsify it, then implement. Every test cites its requirement ID (`// spec: COORD-003`).
3. Run the `numerics-reviewer` agent for changes in `core`, `generators` or shaders, and the `spec-guardian` agent before archiving a change. A shader change that touches a cost gate follows the `shader-cost` skill before its timing.
4. Run the `verifier` agent before declaring any task done. Fix what it finds.
5. Archive the change in OpenSpec when all its requirements pass; in the same PR delete the archived change's `design.md` and `tasks.md` (keep `proposal.md` and the spec deltas; ADR 0055). Then add a log fragment `docs/log.d/<YYYY-MM-DD>-<id>.md` holding one line (never edit `docs/log.md`; `cargo xtask log` prints both).
6. A new decision → `/adr` (process decisions: `docs/routing.md`). Time-boxed experiment → `/spike`. Surprise or wrong assumption → `/learning`. Implementation notes stay in the change's design notes; write an ADR only for a new or changed decision (ADR 0055).

## Writing (ADR 0055)
Specs, ADRs and working files are read by agents and the owner. Write definitions, not narration:
- one statement per line or bullet; numbers in tables;
- no asides, no "we" or "I"; who decided goes on the status line;
- an ADR is at most about one page (Context up to 5 bullets, Decision as numbered one- or two-line points, Consequences); the current value of a number lives in the spec, not the ADR.

## Rules that are easy to break
- Constitution rules most often broken: CON-03 (the renderer executes a `FramePlan`), CON-11 (no planet-radius values in shaders), CON-14 (`libm`, bit-exact on any thread count), CON-28 to CON-30 (CPU-only authority; incremental equals fresh; partitioning changes nothing).
- Failure output must be actionable: numeric deltas, tile IDs, diff images in `target/review/`.
- Bless goldens only through the `golden-review` skill's policy (ADR 0017): it auto-blesses rounding noise (also on lit, sky and water, ADR 0096) and declared changes per adapter (ADR 0061), and escalates the rest to the owner's `/bless`. Never copy a candidate into `tests/goldens/` by hand.
- Never cite the decisions channel's entry numbers ("D32") in the repo, commits or PR titles; state the content and date (owner, 2026-11-11).
- Never weaken, skip or delete a test to make a build green (CON-31). Quarantine only with a tracking entry in `docs/status.md`.

## Git
- One branch per OpenSpec change (`change/<id>`). Small commits.
- Push the branch, open a PR with `gh pr create`. Merge (squash; who merges: `docs/routing.md`) only when CI is green on Windows and Linux and the verifier passed; the PR body carries `Verifier: PASS <sha>` and the review lines it needs (BUILD-075: `Numerics:`, `Spec-Guardian:`, `Research-Review:`, `Owner-Look:`, `Sprint:`). A docs-only PR (the paths `ci.yml` ignores) needs only the `docs` check (spec-lint) green (owner, 2026-10-16).
- Before every push to a PR branch run `cargo xtask prepush` (check, test fast, and test gpu when the diff touches render, shaders or another golden-producing crate), while waiting is cheap. Lavapipe-only golden differences stay CI's job (owner, 2026-10-19).
- After every push to a PR, start `gh pr checks <n> --watch` as a background command and act on its result (fix a failure, or verify and merge). Never end a turn with CI pending and no watch running.
- Worktrees only under `.claude/worktrees/`, never inside `target/` or a scratchpad. Remove yours once its PR is merged (`cargo xtask worktrees --prune`).
- Data only in the repo (`target/`: temp, spike bake) or `C:/DEV/SeriousPlanetData` (`worlds/`, `lanes/`, `tmp/`, `library/`; ADR 0121, 0139). Prepush and bake refuse below 20 GB free.
- Never force-push, never rewrite `main`'s history, never commit secrets or large binaries (goldens are small PNGs; over 1 MB needs an ADR).

## When to stop and report
Write a stop report in `docs/status.md` (what was done, what is blocked, what you need) and stop when:
- a test can't be made deterministic;
- a decision is needed that no ADR or spec covers **and** it is hard to reverse (draft the ADR as "proposed" first). Easy-to-reverse decisions: draft a "proposed" ADR and keep going. Proposed ADRs from the background report's "decide now" list may be built on before acceptance;
- golden images are waiting for blessing and further work depends on them;
- a performance measurement is needed on Rasierklinge: ask the lead for a perf window; never run `cargo xtask perf` without that (`test gpu --real` correctness runs are not measurements);
- a milestone go/no-go gate is reached (after M2 and after M5);
- the constitution would have to change.
Otherwise, keep going.
