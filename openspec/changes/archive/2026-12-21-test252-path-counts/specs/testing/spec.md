## ADDED Requirements

### Requirement: TEST-252 Production-path work counts on a recorded camera path do not exceed main's
A tier-B test SHALL drive one recorded camera path through the viewer's own pipelined loop (`pipelined::run_script` in lockstep, through `pathcount::run_path_counts`, which reimplements no loop) over an in-memory world on the software adapter, and SHALL assert that each gated count at HEAD is at most the count of main on the same path, world and arguments. The path proof (Detail) SHALL hold in the same run.

Verify: B
Status: active
Source: owner 2026-12-21, S-Erosion-10 E2 gate; `lanes/digest/review/2026-12-21-test252-feasibility.md`
Detail:
- counters, additive: `StreamStats.requests_made` (requests that entered the streamer's queue), `FrameLog.capped` (leaves of the drawn plan with `PlanNode.capped`, LOD-012), `RunSummary` returned by `run_script` (the world's `field_builds` delta from before the rig, `WorkerCounts`, `StreamStats`, one settled frame per request with its plan hash, blank and capped counts); in lockstep the rig's clock is an injected `FakeClock` advanced 17 ms per loop iteration (CON-04; the prefetch reads the camera's speed on the clock, so on the system clock `submitted`, `requests_made` and `field_builds` vary by about 1 % between runs) and the run ends by waiting for the worker and the generation to go idle, so the counters are a function of the script (repeated 3 times, equal in every counter; not asserted in the test);
- path: `crates/app/tests/data/test252-path.txt`, the moving part of the F9 capture `frame-12418-path.txt` (S-GroundTex-8 flight, 2026-12-17): its 231st sample and every 6th after, 39 poses; the test holds the file's hash (FNV-1a 64, carriage returns removed) and pose count and the baseline names both; the poses lie over the real world's ground, so over the synthetic world many fall over ocean or coarse ground, which the counts do not mind;
- world: `WorldTerrain::open_class` at 256 cells per face edge, seed 7, in two variants: no relief table (the default world on main) and the recipe table of `crates/world-def/tests/fixtures/relief_r2_noise.toml` set with `WorldDefinition::set_relief` (on main both variants count the same; the variant is the net for a cutover that reads the table); request template: 16 cells, tau 3, 256 x 192, the production floor and finest level, 4 tile workers;
- gate: `counts(HEAD) <= baseline` per counter and variant, and per pose for the held-back leaves, on `field_builds`, `requests_made`, `completed`, `submitted`, `residencies` and `capped` (the sum of `FrameLog.capped` over the synchronous frames) only; never on `cancelled`, `dropped`, `superseded` or any time; the baseline `crates/app/tests/data/test252-main.txt` is written by the test on main plus the TEST-252 counters (base 996a11816; `TEST252_WRITE_BASELINE=1`) and a change never rewrites it to pass; on this path and world `capped` is 0 in every pose (the synthetic world's bounds are tight), so that gate cannot yet fire: the faithful held-back share needs the regions variant (tier C, local);
- path proof, asserted in the same run: the fixture's hash and pose count; `submitted` and plans completed at least the poses (the real plan worker ran); `requests_made > 0`, `completed > 0`, `completed <= requests_made` (tiles went through `MeshSource`); every pose settles on `DrawKind::Exact` with `blank == 0`; the plan hash of each settled pose equals that of `plan_terrain_field` over the same field;
- known baseline: on main `field_builds` is high (one build per plan, residency pass and tile load); the baseline records it, and the test `the_path_builds_one_field_per_revision` asserts `field_builds <= 1 + edits + legitimate callers` and stays `#[ignore]` until the shared field per revision lands (PR #2104), tracked in `docs/status.md`;
- known gap: the window's own loop (`window.rs`) is not run by this test and not yet shared with `run_script`; the frame-step extraction after PR #2104 closes it; until then the test asserts a table of `.field()` call counts per file of `crates/app/src`, so a new caller fails it until the table and this detail name it;
- counts, never times: a time depends on the machine; the test runs on the software adapter, tier B.

#### Scenario: The path costs no more than main
- **WHEN** the recorded path runs through the pipelined loop on each world variant
- **THEN** every pose settles on the synchronous frame over the reference planner's plan, and each gated count is at most main's

#### Scenario: A rebuild per call is caught
- **WHEN** the production path builds a field for each plan, residency pass or tile load
- **THEN** `field_builds` exceeds main's baseline, or the one-field-per-revision bound fails once it is un-ignored
