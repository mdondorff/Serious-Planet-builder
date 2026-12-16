# S-GroundTex-7 report
Sprint: S-GroundTex-7 (2026-12-13 to 2026-12-15)   Signed off: owner, 2026-12-15
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Port E1-E3 (spill fix, one-material flag, height blend, `far_g`, pack v2) | X | done 2026-12-15 | `BUILD-093` 168 regs / 0 B local / 181,632 B (fixed E2 +80 B spill); `REND-083 (c)` 0.150 m; `REND-087` +1.34% CI-128 / +0.89% 1024 v2; `TEST-238` 473,175 fuzz pts 0 viol, 13-pose 0 px > 2/255; `TEST-239` LOD 6.5-8 step 0.52/255; `REND-077` 11/13 <= 2.5 ms (10/10 non-alpine 1.766-2.208 ms, `REND-091` pass); Earth v5 alpine limits 2.589 / 2.991 ms (-0.389 ms vs v4 `base-hb`) accepted (`CON-31`, owner 2026-12-15) | #2049 |
| E2 | Earth preset v5 & shallow-water overlap | X | done 2026-12-15 | `SCHEMA_VERSION` 4->5 (`CON-10` migration); shore/seabed 0.0-1.0 m overlap (0 soil leak), sand k=150, `forest` id 10; 12 `TEST-235` goldens blessed across WARP/lavapipe/RTX (`c493c997`, owner 2026-12-15); 16/16 CI pass | #2049 |
| E3 | Material per-node pruning (`SPIKE-165`) | P | parked E3-record.md | Clean `0 B local` static 3-entry `ceil3` saved only -0.079 ms (`3.078->2.999 ms`, `-3,712 B`); proved `material_breakup` (`-10,368 B`, 24 hashes/px) & M2 2nd set (`-28,544 B`) are the real drivers; `sgt7_e3_look_viewer.html`; parked (`D3`, owner 2026-12-15) | #2047, `E3-record.md` |
| E4 | `[flight]` P2 first-plan stall, 40-60 s gap & `frame-65416` | X | done 2026-12-14 | `frame-47911` first `plan_ms` `25,189.8->3,475.1 ms` (7.25x), 40-60 s P2 `plan_age` `1,542->0 frames`, peak residency `+95.5%`; `frame-65416` `3,676.2->753.8 ms` (4.88x); 16/16 CI pass | #2048 |
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | Fold WDEF-021 v4 fixes into E2 (`SCHEMA_VERSION` 4->5) | answered (owner, 2026-12-13) | v5 + `CON-10` migration in #2049 |
| D2 | Add E4 (`[flight]` P2 stall/gap + `frame-65416`) on `slot-b` | answered (owner, 2026-12-13) | Decoupled `slot-b` from `slot-a`; landed #2048 |
| D3 | Promote E3 per-node pruning after prototype record | answered (owner, 2026-12-15) | Parked `keep-off` (`material_breakup` & M2 2nd set) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (`spec-lint` green) | 0 |
| Most open decisions at once | at most 3 | 3 (D1-D3 at open; 1 active) | 3 |
| Decisions defaulted against answered | - | 0 / 3 | 0 / 3 |
| Defaults fired against rows paused on silence | - | 0 | 0 |
| Unprefixed owner messages that changed the file | 0 | 0 | 0 |
| Owner minutes per week | under 120 | unknown: open, permission tests, `/bless` & close; not timed | unknown |
| Looks judged by their date | all | all (`TEST-235` `/bless` 2026-12-15, `sgt7_e12_bless_viewer.html`) | all |
| Rows run per exit against its park counter | within | within (E3 < 1 d; E4 1 d; E1+E2 1.5 d) | within |
| Records for every closed P row | all | 1 of 1 (`E3-record.md`, `Research-Review: READY`) | 3 of 3 |
| Planned against used lane-days | - | planned 7 (3 slots, 3 d); used ~3.5 | 1.5 / 1.5 |
| Merged or run work `plan` did not see | 0 | 0 (process PRs #2042-#2045; cc #2046) | 0 |

Side track: 0 rows (process PRs #2042 withdraw ADR 0141, #2043 S6 sign-off, #2044 open S7, #2045 flat commands).
### Ground-textures measures (M1-M6)
| M | Target | This sprint |
|---|---|---|
| M1 defects by tier | 0 at owner look | review caught `one_material.rs` `plan.water`, `1e-30` floor, `REND-094` Detail; E3 caught `E2_HB` +80 B spill; owner `/bless` noted grass saturation (pure look config `[0.10, 0.20, 0.045]`, 0 shader bugs) |
| M2 new WGSL with compute-entry oracle | 100 % | 100 % (`oracle_m2` covers `E5Sample.h`, `r=0.44` `1e-30`, `gnorm`) |
| M3 spec IDs before code | 100 % | 100 % (`SPIKE-165`, `REND-094`, `TEST-238`, `TEST-239`) |
| M4 owner look rounds per outcome | <= 2 | O5: 1 (`TEST-235` `/bless` viewer, all 12 approved first pass) |
| M5 days defect report to stage | <= 1 | < 1 d (`E2_HB` spill, `frame-47911`/`65416` P2 stall) |
| M6 fixes needing re-bake/store | 0 | 0 (pack v2 manifest refresh; post-close region rebake optional) |
## What the lead would change (Antigravity Pilot Ops)
- **Board `[rtx-window]` lock:** serialized `slot-a`/`slot-b`/`slot-rd` cleanly — 0 spoiled RTX timing runs (vs 4 in S6).
- **`BUILD-091` `gh pr merge --delete-branch` bug:** wiped `.agents/worktrees/slot-b` (9.8 GB warm `target/`) on #2048. Never pass `--delete-branch` for slot branches (GitHub auto-deletes remote branches); omitting it on #2049 preserved `slot-a`'s 6.3 GB cache. `slot-rd` handover `--release` rebuild measured `42.19 s`.
- **Windows sandbox (`C:\DEV` vs `C:\Users\matth\DEV`):** falsified F2 (`C:\DEV` read-only in AppContainer); fresh session under `C:\Users\matth\DEV` passed 4/4 sandboxed (`cargo check` in `.agents/worktrees/slot-a` in `0.18 s`). Relocating clone solves sandboxed builds with 0 `BUILD-091` refactor.
- **Auto-mode `gh pr merge` (no Turbo):** regex allowlist cleared `git push`/`gh pr create/checks`/`cargo` prompts from Lead, but `gh pr merge` still prompts; next step: GitHub Actions auto-merge (`ci-gate` or `workflow_run`).
- **In-session `schedule` & `sccache`:** in-session cron parked user chat (use standalone sidebar Scheduled Task for 05:50 digest); `sccache` deferred (MSVC PDB / `CARGO_INCREMENTAL=0` risk).
## Next sprint
`docs/milestones/S-GroundTex-8.md` (non-binding draft: O5 4-region flight sign-off + optional grass look-config tune, `material_breakup`/M2 2nd-set alpine levers; candidates in `docs/parking.md`).
