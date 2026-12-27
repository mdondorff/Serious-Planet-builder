# testing Specification

## Purpose
How the project proves itself: spec traceability and the A/B/C/D verification tiers (CON-16, CON-17, ADR 0012), per-adapter goldens, image metrics and the golden review policy (CON-18, ADRs 0009, 0017), actionable failures and repro bundles (CON-19), count-based budgets and the performance protocol on the reference machine (CON-20, CON-21, ADR 0020), and the flight and stress scenes used for the real-GPU review.

## Requirements

### Requirement: TEST-001 Spec traceability
Every requirement in the specs SHALL have a unique trace ID, a verification tier (A, B, C or D) and a status (active, planned or deprecated); every `// spec: ID` citation in the code SHALL name an existing requirement or constitution rule; every active tier A, B or C requirement SHALL be cited by at least one test of each declared tier, where a citation counts only when the `// spec:` comment sits directly above a `#[test]` function (only comments and attributes, including wrapped multi-line ones, may sit between; only the `#[test]` attribute counts) and integration test files `tests/gpu_*.rs` are tier C, `tests/oracle_*.rs` tier B and all others (including unit tests under `src/`) tier A, matching the test runner, and a `// spec:` comment directly above a performance-harness scene entry point (a `fn perf_*` item under `crates/app/src/`, with the same comments-and-attributes rule between) counts as tier C evidence only (CON-17: the scene measures what no test may; there is no further tier); every tier D requirement SHALL name its review artefact; and every main spec SHALL have a Purpose section that is not empty and does not contain the placeholder "TBD" (in any case).

Verify: A
Status: active
Source: CON-16, ADR 0009, ADR 0012, planner inbox #44 (2026-11-01)

#### Scenario: Placeholder Purpose
- **WHEN** a spec's Purpose is missing, empty or contains "TBD"
- **THEN** `cargo xtask spec-lint` fails and names the spec

#### Scenario: Uncited active requirement
- **WHEN** an active tier A requirement has no citing test
- **THEN** `cargo xtask spec-lint` fails and names the requirement and the comment to add

#### Scenario: Unknown citation
- **WHEN** a test cites an ID that is not in the specs or the constitution
- **THEN** `cargo xtask spec-lint` fails and names the file and the ID

#### Scenario: Citation not on a test
- **WHEN** a `// spec:` comment sits above a helper function, a constant or a module instead of a `#[test]` function
- **THEN** it does not count towards coverage and the requirement is reported as not cited

#### Scenario: Ignored test
- **WHEN** a `// spec:` comment sits above a `#[test]` function that is also marked `#[ignore]` (with or without a reason, before or after `#[test]`)
- **THEN** it counts for no tier, and a requirement cited only by ignored tests is reported as not cited
- **AND** the citation must still name an existing requirement; a wall-clock check (BUILD-003) is such a test

#### Scenario: Wrong tier
- **WHEN** an active tier C requirement is cited only by tests outside `gpu_*` files
- **THEN** `cargo xtask spec-lint` fails and says which tiers cite it and which tier is required
- **AND** a requirement of several tiers (`Verify: A, C`) fails for each declared tier no test of that tier cites, and a tier other than A, B, C or D on the line is refused

#### Scenario: Perf scene citation
- **WHEN** a `// spec:` comment sits directly above a `fn perf_*` item under `crates/app/src/`
- **THEN** it counts as tier C evidence of the requirement (and of no other tier); above any other function, in another crate or under `tests/` it covers nothing

### Requirement: TEST-002 Per-adapter goldens and candidates
Golden images SHALL be stored per adapter family under `tests/goldens/<adapter>/` (the key drops driver and compiler versions, e.g. `vulkan-llvmpipe`), with the full driver string recorded in `driver.txt` beside them and printed on every mismatch; a test SHALL never create or overwrite a golden; when a golden is missing the test SHALL write a candidate to `target/review/candidates/<adapter>/` and report it as pending (failing in strict mode, and always when the adapter already has blessed goldens) unless its name is listed in `tests/goldens/pending.txt`; an adapter that runs where `PLANET_REQUIRE_ADAPTER_GOLDENS=1` (CI) and has no golden directory SHALL fail; debug views SHALL compare exactly. Candidates are promoted only by the owner's `/bless` or under the golden review policy (TEST-016, ADR 0017).

Verify: A
Status: active
Source: CON-18, ADR 0009, ADR 0017

#### Scenario: Missing golden
- **WHEN** a golden test runs without a golden for the adapter
- **THEN** a candidate PNG is written, no file appears under `tests/goldens/`, and the test output says `PENDING BLESS`

#### Scenario: Strict mode
- **WHEN** `PLANET_GOLDEN_STRICT=1` and a golden is missing
- **THEN** the test fails

#### Scenario: Blessed adapter
- **WHEN** a golden is missing for an adapter that already has at least one blessed golden
- **THEN** the test fails even without strict mode

#### Scenario: Waiting for blessing
- **WHEN** a golden is missing but its name is listed in `tests/goldens/pending.txt`
- **THEN** the test reports it as pending and passes, and the line is removed when the owner blesses the golden

#### Scenario: Adapter family key
- **WHEN** two llvmpipe adapters differ only in the LLVM version or bit width
- **THEN** they share one golden directory key, and a mismatch message shows both the current and the recorded driver string

#### Scenario: No golden directory in CI
- **WHEN** `PLANET_REQUIRE_ADAPTER_GOLDENS=1` and the running adapter's key has no golden directory
- **THEN** the golden test fails and says the key or driver family may have changed

### Requirement: TEST-003 Image metrics
The test kit SHALL provide metrics that hold without a golden, including exact pixel counts, so that a hole (background colour inside the rendered object) or a stray colour is detectable.

Verify: A
Status: active
Source: CON-18, report §16

#### Scenario: Hole counting
- **WHEN** an image contains two pixels of the hole colour
- **THEN** the count of that colour is exactly two

### Requirement: TEST-004 Headless render on the software adapter
A flat-colour triangle SHALL render headless on the software adapter to a 256 by 256 image in which the corner is the clear colour, the centre is the fill colour, every pixel is one of the two, and the filled area is within 1 % of the analytic area.

Verify: C
Status: active
Source: CON-18, ADR 0009

#### Scenario: Hello triangle
- **WHEN** the hello-triangle test runs on WARP or lavapipe
- **THEN** all metrics hold and the image is compared with the adapter's golden (or written as a candidate)

### Requirement: TEST-005 Reference-adapter check
The performance harness SHALL refuse to measure on any adapter that is not a discrete GPU named as the reference GPU, and the refusal message SHALL say what to change.

Verify: A
Status: active
Source: CON-21, report §8

#### Scenario: Integrated or software adapter
- **WHEN** the harness is started and the adapter is integrated, software or another discrete GPU
- **THEN** it exits with an error naming the adapter and the corrective action, and no frame is measured

### Requirement: TEST-006 Performance protocol
The performance harness SHALL discard warm-up samples, report median and 99th percentile (nearest rank) per run, reject non-finite samples, log GPU clocks, power, temperature, throttle reasons and the active power scheme, record the owner's override of the readiness gate (`owner_override`, empty when the gate passed), and report run-to-run noise as the relative spread of run medians, and SHALL mark a session invalid for time budgets (with the reasons in the log and on the console) when the power scheme is not a performance scheme or the GPU was in a low performance state when a run started.

Verify: A
Status: active
Source: CON-21, report §8

#### Scenario: Statistics
- **WHEN** samples 1 to 100 follow two warm-up outliers
- **THEN** the median is 50.5, the p99 is 99 and the outliers are ignored

#### Scenario: Balanced power profile
- **WHEN** a session ran under the Balanced power scheme or started with the GPU idle
- **THEN** the log contains `valid_for_budgets` false and a warning naming the scheme or the performance state

#### Scenario: Log content
- **WHEN** a run report is serialised
- **THEN** it contains the confirmation flag, median, clocks before and after, and the protocol parameters

### Requirement: TEST-007 Actionable failures
Failure output SHALL contain numeric deltas and file paths, and image mismatches SHALL write the candidate and a diff image to `target/review/`.

Verify: A
Status: active
Source: CLAUDE.md, report §16

#### Scenario: One differing pixel
- **WHEN** one pixel differs by 5 in one channel
- **THEN** the report states 1 differing pixel, a maximum channel delta of 5, its coordinates, and the diff image path

### Requirement: TEST-008 Repro bundles
Every visual bug SHALL be reproducible from a bundle containing camera pose or path, the definition hash, generator version, settings (the LOD parameters among them, with the finest level `max_level` and the render floor `min_level`) and adapter information, replayed by `cargo xtask repro <bundle>` (tile scenes and terrain scenes) in every run mode that renders (`test-render` and `editor --offscreen`); a terrain bundle of a run that named a world (`--world`) SHALL also record that world (the canonical definition text, the height field id and the bake size in cells per face edge; format version 2) and replay SHALL rebuild the field from the bundle alone, refusing a recorded world that does not hash to the recorded definition hash, a field id the recorded world no longer resolves to, and a radius that differs from the request's; a bundle without a world (every bundle of a seed-only run, and every version 1 bundle) is the reference field of its seed and still replays; replay SHALL refuse a version mismatch, SHALL refuse a definition hash this build cannot rebuild (without a recorded world the single planet of the recorded seed and radius is the only definition it can) and a missing (zero) hash, each with the recorded and rebuilt hashes, and SHALL report any difference between the rebuilt and the recorded plan in numbers.

Verify: A
Status: active
Source: CON-19, ADR 0006, M4 item 7d, LOD-011, ADR 0062

#### Scenario: Replay
- **WHEN** a bundle is replayed
- **THEN** the same FramePlan is produced and the run reports any difference in numbers

#### Scenario: Foreign definition
- **WHEN** a bundle records a definition hash this build cannot rebuild, or none
- **THEN** replay refuses it with the hashes and what to do, before replanning

#### Scenario: Terrain replay
- **WHEN** a terrain bundle recorded with a seed is replayed with another seed, another generator or mesh version, or a tampered plan
- **THEN** the replay refuses a version mismatch, rejects a corrupt bundle by its plan hash, and reports the differing plan lines (for example mesh keys) in numbers; an unchanged bundle replays to the recorded pixels

#### Scenario: World bundle
- **WHEN** a terrain run with `--world` writes a bundle and it is replayed with the world file gone
- **THEN** the replay rebuilds the field from the bundle, plans the recorded plan and draws the recorded pixels; an edited definition, a changed field id or another bake size is refused or reported in numbers

#### Scenario: Version 1 bundle
- **WHEN** a bundle of format version 1 is replayed
- **THEN** it reads as the seed-only reference field and replays as before

#### Scenario: Floor in the bundle
- **WHEN** a terrain bundle is recorded with floor 3 and replayed, and a bundle without `min_level` is replayed
- **THEN** the replayed plan equals the recorded one, and the bundle without `min_level` replays as floor 0 (the plan it recorded)

### Requirement: TEST-009 FramePlan snapshots
A FramePlan and a TerrainPlan SHALL each be serialisable to a stable text form that can be snapshot-tested, diffed between versions and stored in a repro bundle; the terrain text form SHALL carry every field of the plan (size, view, cells, the f64 camera, view-projection, clear colour, height range and per node tile, level, origin, camera-relative origin, morph values, colour and mesh key, and, for a node drawn over some quadrants only, the quadrant mask, STRM-016) so that a change to any one of them changes the text and its hash.

Verify: A
Status: active
Source: CON-03, ADR 0009

#### Scenario: Round trip
- **WHEN** a FramePlan is serialised and read back
- **THEN** it is equal to the original

#### Scenario: Every terrain plan field
- **WHEN** any single field of a terrain plan is changed (down to one ulp of an f64 or f32 value)
- **THEN** its text form and plan hash change, and the diff names the difference

### Requirement: TEST-010 Debug view per visual feature
Every visual feature SHALL ship with a flat-colour debug view and at least one tier-C test; debug views SHALL be independent of lighting and compare exactly. The terrain `relief` view (REND-006) is the one exception to flat colour: it uses a fixed sun so that frames stay legible at every altitude, and it still compares exactly.

Verify: C
Status: active
Source: CON-18

#### Scenario: Face view
- **WHEN** the face debug view is rendered
- **THEN** the six faces appear in six distinct flat colours with no background pixels inside the planet disc (checked from the LOD change in M2; M1 checks the two-tile case below)

#### Scenario: Tile views
- **WHEN** the face, tile-id and height views of two generated tiles are rendered
- **THEN** no clear-colour pixel appears inside a planned rectangle, the face view is exactly the face colour, and the images match the adapter's goldens (or are written as candidates)

### Requirement: TEST-011 Count-based budgets
Draw calls, triangles, resident tiles and upload bytes SHALL be derived from the plan and asserted against budgets in tier A tests on any machine, and tier C tests SHALL check that the renderer drew exactly the plan's draw calls and triangles and uploaded exactly the bytes of the tiles it was given (the plan's upload bytes are the resident tiles times the compact slot of GEN-025, 10,968 B at cells 32; the former vertex model of 48 bytes per vertex is gone, ADR 0062) (allocated VRAM joins them when the renderer allocates budgeted pools); the counts of each standard view (the scripted cameras at the production parameters, including the production finest level, LOD-010) SHALL also be pinned per view, over the default world (the eroded field over a named bake) and over the reference field the goldens keep, so that a change that raises the nodes, triangles, resident tiles or upload bytes of any view fails with the view, the count and the pin, and a pin is raised only by a change that says why; the ground-1m counts at the reference finest level 26 SHALL stay pinned beside (SPIKE-07 stays reproducible); time-based budgets SHALL be measured only on the reference machine.

Verify: A
Status: active
Source: CON-20, M4 item 7d, LOD-010, GEN-025, ADR 0062

#### Scenario: Budget exceeded
- **WHEN** a frame plan exceeds its draw-call budget
- **THEN** the test fails and prints the count and the budget

#### Scenario: Pinned view
- **WHEN** the plan of a standard view has more nodes than its pin
- **THEN** the test fails naming the view, the count and the pin

#### Scenario: Renderer matches the plan
- **WHEN** a terrain plan is rendered
- **THEN** the draw calls, triangles and uploaded tile bytes the renderer reports equal the counts derived from the plan

#### Scenario: Default world pins
- **WHEN** the ten standard views are planned over the default world (eroded field, 256-cell bake) at the production finest level (22)
- **THEN** each view's nodes, triangles, resident tiles and upload bytes stay within its pin, the test names the bake the pins were made over, and ground-1m at level 26 equals its reference pin

#### Scenario: Compact upload bytes
- **WHEN** a compact tile is uploaded
- **THEN** the bytes counted are its slot (10,968 B at cells 32, GEN-025), and the pinned upload bytes of the standard views are re-pinned with that change and its reason

### Requirement: TEST-012 Terrain performance workload, readiness gate and clock floor
The performance harness SHALL provide a terrain frame workload at 1440p over scripted views from orbit to 1 m that generates and uploads meshes once, reports per run the GPU time (timestamp queries), the CPU planning, record and wall time and the deterministic counts (nodes, draw calls, triangles, resident vertex bytes), and checks the terrain budget (median GPU time at most 8 ms, p99 frame time at most 20 ms) and the CPU planning budget (median warm plan time at most 8 ms per view: per-tile selection cache warm, the camera stepping a few centimetres per plan; the cold first plan is reported beside it). It SHALL run the default world (GEN-018) unless `--world` names another, record which field and bake it measured (`protocol.field`), and offer a labelled smoke mode that is not a measurement.

**The readiness gate (ADR 0020; the one definition, the other requirements point here).** Before any measured run the harness SHALL measure the machine and refuse, listing every failed condition with its measured value, unless it is ready: AC power connected, a performance power scheme, the reference adapter, no `cargo`, `rustc`, `cargo-nextest`, `planet` or `clippy-driver` process outside the harness's own process tree, mean CPU load below 15 % and mean GPU utilisation below 10 % over 10 s, GPU temperature below 70 degrees C. A value that cannot be read is a refusal. The owner's `--machine-ready` overrides a failed gate; the override and the failed conditions are recorded in the log (`owner_override`) and the session is not valid for budgets.

**Session validity.** A session is valid for budgets only if no run reported thermal or hardware throttling (hardware slowdown, software or hardware thermal, power brake; an unparseable reason counts) in the clock samples taken at its start and end (a missing sample counts), and the run-to-run noise of every view is at most 10 % (one retry of that view's runs). Otherwise the console says `SESSION INVALID for budgets` with the reasons before any verdict, the log records it and its verdicts do not count. The software power cap (throttle reason 0x4) is recorded per run (`power_cap`) and invalidates neither a view nor the session (ADR 0036 point 1). Validity is decided in one pure function (`planet_perf::validity`) used by the harness, the log writer, the console and `cargo xtask accept`, and gives two answers: frame validity (frame time, CPU, plan and record times, counts, RAM, slots, lag) and GPU validity (`gpu_ms`, the GPU budget, GPU comparisons). A smoke run, another adapter, a power scheme that is not a performance scheme (or cannot be read), thermal or hardware throttling, noise above the limit, a bake that is not the production source and the owner's override void both; a run that starts with the GPU in P5 or lower and a view below the clock floor void the GPU verdicts only, never a frame verdict (ADR 0034 as accepted); the power cap voids neither. The console prints both answers once, before any verdict; the log keeps `valid_for_budgets` (true only when both hold), `frame_valid`, `gpu_session_valid` and `gpu_only_causes`, and a log from before them is read through the same function from `valid_for_budgets` and its warnings (frame-valid when its only warning is the idle start).

**The clock floor.** The floor is a graphics clock of 1,400 MHz in any P-state (a named constant citing ADR 0036). Before a view's runs the harness SHALL render the view in chunks of 60 frames and read the graphics clock after each until it reads at least the floor, up to 30 s per view (a reading at the floor at exactly the cap counts; a sampler that returns nothing never counts as reaching it), print and log what it did (`warmups`) and never refuse for it. A view is valid for GPU budgets (`gpu_valid`, with `gpu_clock_state` naming the P-states and the median clock) only if every clock sample at the start and end of its final runs exists and reads at least the floor. Otherwise its GPU time gets no verdict (`NOT VALID for GPU budgets`), while its frame time (judged as measured, ADR 0034 as amended 2026-10-15), CPU times, counts and the session's validity are unaffected, and the clock state is printed beside the frame figures.

**Comparison.** A valid session SHALL be compared with the last valid log of the same scene, frame size and measured field; a baseline that measured another field or recorded none is not compared: the report names both fields and the session becomes the baseline. Every median (frame, GPU, CPU, plan) that rose by more than 15 % of the old median and by at least 0.1 ms, and every changed count, SHALL be reported with both figures (report only: nothing fails). The GPU time of a view is compared only with that of a baseline view when both are valid for GPU budgets at an equal clock state (graphics clocks within 5 % of the larger; the P-state is printed, not compared), otherwise the report says `not comparable: clock state <old> vs <new>` or that the view was not compared and why; frame medians, CPU times and counts are compared at any clock state, and the line says when the states were unequal or unknown (a log from before the clock samples). A frame-valid session is a valid baseline for the frame, CPU and count figures. The baseline of the frame, CPU and count figures is `terrain.last-valid.json` beside the log; that of the GPU figures, compared per view, is `terrain.last-gpu-valid.json` (the last valid session with at least one view valid for GPU budgets); the previous log stands in before they exist, if it was valid; an invalid session is neither compared nor kept as the baseline.

**Pipelined loops and host facts.** A frame loop that pipelines its work (STRM-016, ADR 0032 point 5) SHALL report per frame the plan (the worker's time), scheduler, upload, record, GPU (absent when the frame was not waited for) and wall time as separate columns, attribute a frame over budget to the largest of scheduler, upload, record and GPU (the plan runs off the frame path and is not one of them), and report the upload columns (`upload_bytes`, `deferred`, `node_bytes`, `upload_calls`) so that the upload cap (STRM-006), the calls per frame (REND-018) and the upload time are read from one line. A streaming case (TEST-019) SHALL also log the CPU's effective clock before and after, the power plan and the tile generation pool it ran with (`protocol.gen`, STRM-020, ADR 0046) as facts of the host only: they invalidate nothing, a change in them (and in `max_resident_slots`) is not reported as a changed count, a host that cannot read the clock logs nothing and prints `not measured`, a log without them stays readable, is accepted by `cargo xtask accept` and is compared as before (naming the pools beside the figures), a log without `protocol.gen` ran at normal priority, and two logs that both record it with different values are not compared (the session becomes the baseline). Every gate and validity rule is a pure function over measured facts.

Verify: C
Status: active
Source: CON-20, CON-21, REND-018, M4 fix F10, M4 fix F5, M4 item 7d, ADR 0034, ADR 0036 points 1 and 2, ADR 0032 point 5, ADR 0033 point 9

#### Scenario: Refusal
- **WHEN** the workload is started on a software adapter, with or without the machine-ready flag
- **THEN** it refuses with the adapter and the corrective action (the adapter is never overridable: CON-21 requires the discrete GPU confirmed by the harness)

#### Scenario: Smoke
- **WHEN** the smoke mode runs on the software adapter
- **THEN** it prints that it is not a measurement, completes every view and writes no log unless asked

#### Scenario: Plan time verdict
- **WHEN** the terrain workload has planned a view
- **THEN** it reports the median warm CPU plan time with the 8 ms budget and a verdict (ok or OVER), and the cold plan time, for that view

#### Scenario: Cache equivalence
- **WHEN** plans are made with a cache that has seen earlier frames and another field
- **THEN** every plan equals the plan made without a cache, bit for bit

#### Scenario: Readiness gate refusal
- **WHEN** the gate sees battery power, a non-performance power scheme, a build process outside the harness's process tree, CPU load or GPU utilisation at or above its limit, or a GPU temperature at or above 70 degrees C
- **THEN** it refuses and reports every failed condition with its measured value; a value that could not be read is a refusal, never a pass

#### Scenario: Harness process tree
- **WHEN** the process table holds `cargo` ancestors of the harness and a child of the harness
- **THEN** they are not counted; a `cargo` or `rustc` process elsewhere (including a sibling of an ancestor) is

#### Scenario: Owner override
- **WHEN** the gate fails and the owner passed `--machine-ready`
- **THEN** the run continues, the failed conditions are printed, the log records them under `owner_override`, and the session is not valid for budgets

#### Scenario: Regression report
- **WHEN** a valid session's ground-1m GPU median is 4.2 ms and the last valid log's is 3.0 ms
- **THEN** the console reports the path, metric, both medians and the rise (+40 %) against the 15 % limit, and a rise of 14 %, or of less than 0.1 ms, is not reported

#### Scenario: No baseline
- **WHEN** the session is invalid, the earlier log is invalid or unreadable, or it was measured at another frame size
- **THEN** nothing is compared and the console says why; only a valid session replaces the baseline

#### Scenario: Session validity
- **WHEN** a run reports hardware slowdown, thermal throttling or a power brake (or an unparseable reason), or a view's run-to-run noise stays above the limit after one retry
- **THEN** the session prints `SESSION INVALID for budgets` with the reasons before any verdict and the log has `valid_for_budgets` false

#### Scenario: Noise floor (ADR 0059)
- **WHEN** the run-to-run noise `(max - min) / median` of a view's run medians is computed
- **THEN** it counts as above the limit only when it exceeds both 10 % of the median and an absolute floor: 0.5 ms for a waited frame total, 0.1 ms for a per-pass GPU figure (`gate::NOISE_FLOOR_FRAME_MS`, `NOISE_FLOOR_PASS_MS`); a spread of exactly 10 % or exactly the floor is not above; fewer than two runs or a non-positive median still counts as noisy

#### Scenario: Acceptance derives validity from the logged data
- **WHEN** `cargo xtask accept` reads a perf log
- **THEN** it judges again, with the harness's own functions (`gate::validity`, `gate::noise_needs_retry`, `clock::gpu_validity`), the throttling reasons from the logged throttle masks of every run, the noise reasons from the logged run medians of every view with two or more runs (the streaming scenes are not noise-checked) and each view's GPU clock validity from its logged clock samples against the current floor, and prints each place where the derived verdict differs from the recorded one (reasons recorded and not true, reasons true and not recorded, `frame_valid`, `gpu_session_valid`, a view's GPU clock verdict)
- **AND** a kind of reason whose inputs are not all in the log, a log without a `warnings` list and a recorded invalid session without any reason keep their recorded verdict and the output says so; causes that depend on the run alone (smoke, adapter, power scheme, source, readiness gate, owner override, idle start, load calibration) stay as recorded

#### Scenario: Power cap
- **WHEN** a run reports throttle reason 0x4 (software power cap) and nothing else but idle, applications-clock or sync-boost bits
- **THEN** the log has `power_cap` true for the runs of that view and the raw reasons in its samples, the console prints `[power cap 0x4 recorded, not invalidating]` on the view's line, and neither the view nor the session is invalid; 0x4 together with a thermal, hardware-slowdown or power-brake bit still invalidates the session, and the cap is still recorded

#### Scenario: Warm-up to the clock floor
- **WHEN** a view is warmed up and the graphics clock reads 1,150 MHz, then 1,300 MHz, then 1,710 MHz (in P2 or P0), or stays at 1,150 MHz until the 30 s cap
- **THEN** the warm-up stops at the first reading of at least 1,400 MHz whatever the P-state, a reading at the floor at exactly the cap counts, a cap that is hit leaves the run going with the last reading printed and logged, and a sampler that returns nothing never counts as reaching the floor

#### Scenario: View below the clock floor
- **WHEN** the samples of a view's runs read 1,150 MHz in P2, or 1,200 MHz in P0, or 1,470 MHz with one sample at 1,150 MHz, or one is missing
- **THEN** the log has `gpu_valid` false for its runs with the lowest sample and the floor as reason (`no clock sample` when one is missing), the console prints `NOT VALID for GPU budgets (P2 1150 MHz, below the 1400 MHz floor)` with the GPU median and no GPU verdict, keeps the frame median, the p99 and its verdict with `[clock state ...]` beside them, and the session stays valid for budgets

#### Scenario: View at the clock floor in any P-state
- **WHEN** the samples of a view read P2 at 1,710 MHz, or P0 at 1,400 MHz, or P0 and P2 mixed with every clock at or above 1,400 MHz
- **THEN** the view is valid for GPU budgets (`gpu_valid` true, `gpu_clock_state` naming the P-state or P-states and the median clock), and its GPU median gets a verdict

#### Scenario: Equal clock state
- **WHEN** a view at P0 1470 MHz is compared with a view at P0 1450 MHz, at P2 1500 MHz, at P2 1710 MHz, and with a view at P2 1150 MHz
- **THEN** the first two pairs' GPU medians are compared (the P-state is not compared), the third is reported as `not comparable: clock state P0 1470 MHz vs P2 1710 MHz` (14 % apart), the last as not valid for GPU budgets, and no GPU regression is reported for the last two

#### Scenario: Frame medians at any clock state
- **WHEN** a session at P0 1470 MHz (frame median 4.0 ms) is compared with a session at P2 1150 MHz (5.2 ms) of the same view, with a baseline log from before the clock samples, with a session at P2 1710 MHz against another at P2 1710 MHz, and with two sessions that both read 1,150 MHz
- **THEN** the frame medians are compared in all cases, a rise is reported with `[clock state <old> vs <new>]`, unequal states (a view below the floor is never equal, being not valid for GPU budgets) add the line `frame medians of <view> compared across unequal clock states`, equal valid states add none, and the GPU medians are not compared across unequal states

#### Scenario: Idle GPU start
- **WHEN** a streaming session passes the gate, shows no thermal throttling, and a run starts with the GPU in P8 at 210 MHz
- **THEN** the console prints one line `SESSION VALID for frame verdicts: yes; GPU verdicts: NOT VALID (...)`, the frame verdicts are given as measured, the log has `frame_valid` true, `gpu_session_valid` false and `valid_for_budgets` false, and the same run with a smoke flag, another adapter, a balanced power scheme, thermal throttling or an owner override prints `SESSION INVALID for budgets: frame verdicts: NO; GPU verdicts: NO`

### Requirement: TEST-013 Flight sequence for the real-GPU review
`planet test-render --scene terrain --flight N --out-dir DIR` SHALL render a scripted, deterministic flight (a log-spaced dive from 20,000 km to 1 m above the terrain, then a glide at 1 m in steps of 5 cm) through the persistent terrain renderer with the production LOD defaults (cells 32, tau 6 px; overridable with `--cells`, `--tau`) at a chosen size on the adapter selected by `--adapter` or `PLANET_ADAPTER`, in the `relief` view unless `--view` names another, writing `frame_NNNN.png`, an index `flight.txt` (frame, altitude above terrain, node count, plan hash, finest level) and `contact_sheet.png` (up to 12 frames evenly spaced from the first to the last, each labelled with its frame number and altitude). Options a flight would ignore, and flight-only options outside a flight, SHALL be rejected before any GPU work.

Verify: C
Status: active
Source: CON-13, ADR 0009, ADR 0014

#### Scenario: Deterministic sequence
- **WHEN** the flight runs twice on one adapter
- **THEN** every frame and the index are identical, the index starts at 20,000 km and ends at 1 m, and consecutive glide cameras move between 2.5 and 10 cm

#### Scenario: Bad arguments
- **WHEN** fewer than 10 frames, no output directory, another scene, a conflicting option (`--perf`, `--perf-smoke`, `--repro`, `--out`, `--bundle`, `--stream`, `--tile`, `--script`, `--frames`, `--res`, `--manifest`, `--face-net`), a flight-only option without `--flight`, or a size whose LOD parameters fail validation are given
- **THEN** the run fails with an actionable message and creates no output directory

#### Scenario: Contact sheet and index
- **WHEN** a 30-frame flight is rendered at 160x120
- **THEN** `contact_sheet.png` holds 12 thumbnails in 4 columns, and every index row has five fields with the finest level growing from the first frame to the last

#### Scenario: The pitch of the dive (ADR 0044 point 1)
- **WHEN** the dive camera `dive_camera(t)` descends log-uniformly from 20,000 km to 1 m
- **THEN** its pitch is linear in script time and in log altitude, 85 degrees at 20,000 km and 8 degrees at 1 m (`pitch = 85 - 77 u` with `u` the share of the descent time), and there is no look input

### Requirement: TEST-014 Real-GPU flight review
The owner SHALL review the TEST-013 flight rendered on the reference GPU once, in the default relief view, and confirm that it shows no jitter, vertex swimming, cracks or popping beyond the LOD transitions. The 1280x720 flight review is the owner's review of the relief view at milestone gates (the relief view has no goldens: a 128x96 image is too small to show a relief defect and would change with nearly every terrain change); its automatic check is a tier-B property test of the relief view at the orbit and ground-1m cameras (no clear-colour pixel below the horizon, grid and contour lines present, REND-006).

Verify: D
Status: planned
Review: `target/review/flight-relief-nvidia/` (240 frames, 1280x720, relief view, RTX 3080 Ti) is rendered and waits for the owner. The earlier `target/review/flight-nvidia/` (tile-id view) approved at the M2 gate covered the dive; its glide frames were solid colour and showed nothing.
Source: CON-13, CON-18, ADR 0014

#### Scenario: Glide at 1 m
- **WHEN** the owner steps through the glide frames at 1 m
- **THEN** the grid lines and contours of the relief view move smoothly with the camera and no vertex jumps between consecutive frames

#### Scenario: Relief flight
- **WHEN** the owner reviews the relief flight rendered on the reference GPU
- **THEN** the owner confirms or rejects it, and the verdict is recorded in `docs/status.md`

### Requirement: TEST-015 Steep-terrain stress
A test-only steep height field (`generators::stress::Steep`, behind the `stress` feature that only dev-dependencies enable: ridged, `|h| <= 8 km`, about -5.5 to +6 km in practice, 20 m slopes above 27 degrees; its own implementation id and version enter its height and mesh keys) SHALL pass the crack, morph, border and precision invariants of the reference terrain with the reference tolerances (GEN-004, REND-009, LOD-004, LOD-005, LOD-008): border positions and normals of neighbouring tiles across every cube edge, fully morphed borders on the coarser neighbour's border polyline, morph closing every level transition in the ten scripted views, deep-tile vertices within 1 mm, vertices within 0.25 px at 1 m on the leaf that selection picks under the camera, and no holes in the ten scripted views on the GPU (with the leaf level capped at 19: on WARP a full-depth view exceeds the test time limit; levels 20 to 26 are covered by the tier-A checks). The selection-dependent checks SHALL run with parameters for which a crack-free morph interval exists on this field (`viewport_h_px / tau_px` of about 17 times `cells` or more: cells 4 at 77 and cells 8 at 180 in the tests), and the plan SHALL reject production parameters (cells 32 at 240) on this field with a plan error (LOD-008). Plans with a field whose seed or height bound does not fit the request SHALL be rejected with a plan error. The reference field through the field-generic paths SHALL equal the default paths.

Verify: C
Status: active
Source: CON-11, CON-13, ADR 0003, ADR 0006, ADR 0014, ADR 0016, M2 report (SPIKE-02 caveat)

#### Scenario: Steep invariants
- **WHEN** the tier-A and tier-C checks run on the steep field
- **THEN** they pass with the reference tolerances, and the ten views are written to `target/review/steep/<adapter>/` for review

#### Scenario: Reference unchanged
- **WHEN** a mesh, height or mesh key, plan or scripted view is built through the field-generic path with the reference field
- **THEN** it equals the default path bit for bit (mesh and key compared directly; plans and views through the same snapshots and the determinism manifest of GEN-003)

#### Scenario: Stress field versioned
- **WHEN** the committed stress mesh is generated
- **THEN** its content hash equals the known answer recorded for its version

### Requirement: TEST-016 Golden review policy
Golden tests SHALL check every golden of a test before failing and write every candidate of the run. `cargo xtask golden-review [--proposal <file>] [--extra <dir>]... [--tests <junit.xml>]... [--apply]` SHALL compare every candidate with its golden on every adapter, write a golden | candidate | diff triptych and `report.md` to `target/review/golden-review/`, and classify each candidate under ADR 0017:

Verify: A
Status: active
Source: CON-18, ADR 0009, ADR 0017, ADR 0061, ADR 0096

Detail: - auto-bless rounding noise (any class, at most 32 changed pixels, max delta 1 on that adapter; a lit, sky or water view only if its candidate is also within rounding of its anchor: the golden's file at the latest commit with an `Owner-approved:` trailer, else at its first commit, ADR 0096) and declared changes (listed under `Expected golden changes:` in the change's proposal; judged per adapter, each adapter's candidate against its own golden: ADR 0061), and escalate everything else (a changed driver, a lit, sky or water view that drifted beyond rounding from its anchor or has none, first goldens of any class, new adapters, a size change, undeclared changes, unclassified goldens) with a reason (TEST-022);
- `--apply` SHALL copy only the auto verdicts and never touch `driver.txt`. The test's own oracles, open review findings and earlier owner reverts are checked by the agent applying the `golden-review` skill.

#### Scenario: Owner decisions reproduced
- **WHEN** the policy runs on the PR #43 candidates (WARP, llvmpipe, NVIDIA) with the change's declarations
- **THEN** every candidate the owner approved is auto-blessed, and without the declarations every real change escalates

#### Scenario: Every mismatch of a run
- **WHEN** a test checks three goldens and two mismatch
- **THEN** it fails once, naming both, and writes both candidates

#### Scenario: A slow walk reaches the owner
- **WHEN** a lit candidate is 5 pixels from its golden (an earlier auto-bless) but 40 pixels from the golden's file at the last `Owner-approved:` commit
- **THEN** it escalates as drift from the owner's bless, and one within 32 pixels and delta 1 of both is `AUTO-R`

### Requirement: TEST-017 Flight legibility
Every frame of a flight in its default view SHALL show structure: at least 10 % of its terrain pixels sit next to a clearly different pixel (a channel differs by at least 12). The check SHALL be shown to fail on the flat-colour `tile-id` flight, so that it cannot pass vacuously.

Verify: C
Status: active
Source: CON-13, CON-18, ADR 0014

#### Scenario: Measure
- **WHEN** a frame is measured
- **THEN** terrain pixels are those whose right and lower neighbours are not the clear colour either, and the check uses the production LOD parameters (cells 32) because the flat-colour views only turn solid when tiles are large

#### Scenario: Default view
- **WHEN** a 30-frame flight is rendered in the default view at 768x432 with cells 32
- **THEN** no frame, orbit or glide, falls below the structure threshold

#### Scenario: Negative control
- **WHEN** the same flight is rendered with `--view tile-id`
- **THEN** every frame of its 1 m glide falls below the threshold

### Requirement: TEST-018 Streaming test cases
The streaming cases of ADR 0032 SHALL be camera scripts defined once in a GPU-free crate (`planet_frame::scenes`) and shared by the tier-A fake-clock tests and the perf scenes: one camera per frame of 1/60 s of script time, a pure function of the scene, the height field and a seed, with time entering only as the frame index times the step (CON-04). The dive (`dive`, `dive-fast`, and `dive-cold`, which is the dive script itself run over a reader that ignores the tile pack's pre-filled coarse tiles: TEST-019, ADR 0045 point 3) SHALL lower the altitude above the terrain by a constant factor per unit time from 20,000 km to 1 m in 30 s (equal time per decade, 7.3 decades) and then travel north on the ground at 1 m for 10 s at 1.5 m/s (`dive`) or 30 m/s (`dive-fast`), 40 s in all, looking along the direction of travel (pitch a function of time only). The teleport (`teleport-1m`, `teleport-2km`) SHALL hold a view at 2 km until it is settled (the residency set resident, nothing queued, in flight or waiting, for one second) and jump to the antipodal point at 1 m or 2 km altitude for 10 s. Mouse look (`look-1m`, `look-2km`) SHALL hold a position at 1 m or 2 km, settled, for 10 s of seeded yaw and pitch steps with a yaw reversal at every segment and a final 180 degree yaw turn within 0.2 s, from a self-contained integer generator (SplitMix64) identical on every platform. The detail lag of a frame SHALL be judged against the plan selected afresh for that frame's own camera with every tile resident (the plan the synchronous path makes for the camera; the stale-plan rule of the drawing is no part of the definition): the area-weighted mean, over the nodes of that fresh selection, of the node's level (the target) minus the drawn level, weighted by the node's projected pixels (the footprint of its tile edge at its distance from the camera, capped at the screen), where the drawn level of a node is the level of the deepest tile that is resident and drawn in that frame and is the node itself or one of its ancestors; a drawn tile finer than the target is not a negative lag (a node covered only by drawn tiles below it has lag 0); a node with no drawn tile at, above or below it is uncovered, counted as its level plus one levels and reported with its tile id; an uncovered node is a blank tile (ADR 0032's hard measure is a tile, root or ancestor, for every visible node), so zero uncovered nodes in every frame is one of the hard measures below. Every frame of a case has a lag: there is no frame "without a plan" and a gated lag rule is never "not measured" for want of one; a frame whose camera pose or drawn set was not recorded is missing data and fails the case loudly (TEST-020). The hard measures of every case SHALL be: no blank tile in any frame (the draw's own count of nodes with nothing resident, and the uncovered nodes of the frame's fresh selection; the uncovered nodes of `dive-fast` and `dive-cold` are report-only, like their other criteria), frame median at most 16.6 ms, p99 at most 20 ms and no frame over 40 ms, upload at most 1 MiB per frame and upload time at most 2 ms (judged on the p99 of the frames, the maximum printed; the start-up load of the roots, 3.4 MiB at floor 3, happens before the first measured frame and is not one of them, STRM-001), allocated terrain bytes within the tier's share in every frame, terrain-pool VRAM within the tier cap, process peak working set within 8 GiB; the detail-lag budgets SHALL be gated for the dive descent (mean at most 1 level, no frame over 3) and for a still look (lag 0, no request, cancellation or upload) and tracked, not gated, for the teleport (under 1 level within 2 s at 1 m and 1 s at 2 km, draw set complete within 9 s and 4 s) and for the dive's ground segment at walking speed (zero within 2 s), and reported without a budget for the ground segment of `dive-fast` and for the whole of `dive-cold` (the cold start, which the pre-fill takes out of the gates: its lag, descent and ground segment, is reported, never gated). `dive-cold` is never gated: every measure of it that is over its budget is printed and reported as `over (not gated)`, but a frame that draws nothing at all (a blank node: the roots, the tiles at the render floor (LOD-011), are loaded before frame 0, so it cannot happen) still fails the run. `--prefill-levels N` is an option of the binary (a streaming scene then requires levels F..=N pre-filled, F the render floor); `cargo xtask perf` runs the default 4. A budget changes only as a declared change to ADR 0032. The tier-A dive case SHALL model the generation machine, not only the clock: the tile spawner is a generation-rate model (N workers, a duration per job on the fake clock, frames of 1/60 s; `TimedSpawner`) under the default configuration of the pipelined loop (the in-flight limit and the queue ahead derived from the pool size, STRM-020), never a spawner that finishes a fixed number of jobs a frame or a limit above the pool, so that a cap or a refill that waits for the frame boundary shows as lost throughput; the dive case SHALL assert that the tiles generated per second over the frames in which requests wait reach at least 80% of N divided by the job duration (N = 8 and 20, 18 ms a job, the 1,217 tiles/s of ADR 0032 on 20 threads) and that the previous refill, with no queue ahead, does not.

Verify: A
Status: active
Source: ADR 0032 points 1-4 (accepted, owner 2026-10-15), ADR 0031 point 3, CON-04, CON-20, STRM-002, TEST-020, STRM-020, perf window 2 (2026-10-16), LOD-011, ADR 0062

#### Scenario: Dive profile
- **WHEN** the dive script is built
- **THEN** its altitude falls monotonically by the same factor every frame over the first 1,800 frames (4.1 s per decade, 1 m at 30 s), then holds 1 m for 600 frames while the position moves north at the scene's speed, and `dive`, `dive-fast` and `dive-cold` share the descent exactly (`dive-cold` is the `dive` script in every camera)

#### Scenario: Teleport script
- **WHEN** a teleport script is built
- **THEN** it has a prelude camera at 2 km, 600 identical frames at the antipodal point at the scene's altitude, and is the same on every build

#### Scenario: Mouse look script
- **WHEN** the look angles are built for a seed
- **THEN** they are 600 frames, identical for the same seed and different for another, with the known first output of the generator, at least eight yaw reversals, no step faster than 180 degrees per second before the turn, pitch within its limits, and the last 12 frames turn the yaw by exactly 180 degrees

#### Scenario: Detail lag
- **WHEN** a node of level 2 is drawn by its level 0 ancestor, another by itself, a third has no drawn tile at, above or below it, and a fourth has only finer tiles drawn below it
- **THEN** the lag is the area-weighted mean of 2, 0, the third's level plus one and 0, the third is reported uncovered with its tile id, a drawn tile finer than the target is not a negative lag, and with a level 1 and a level 0 ancestor both drawn the deepest one counts

#### Scenario: Verdicts
- **WHEN** the recorded frames of a case have a blank node or an uncovered node (outside `dive-fast` and `dive-cold`, where it is reported), a p99 above 20 ms, a frame over 40 ms, an upload above 1 MiB or 2 ms, allocated bytes above the share, or a gated lag over its budget
- **THEN** the verdict for that measure is OVER and names the frame, the value and the budget; a tracked budget over is reported `over (tracked, not gated)`; a reading that is not available (memory) is `not measured`, never a pass; a frame without a lag is missing data and is OVER for every lag rule

#### Scenario: Mouse look at the settled state
- **WHEN** the managed loop on fakes is settled and the camera only turns, at 0.2, 0.7, 3, 10 and 15 degrees a frame (the last a half turn in 0.2 s), with and without pitch changes
- **THEN** every frame has lag 0 and no uncovered node

#### Scenario: Dive on the generation-rate model
- **WHEN** the dive wants (20,000 km to 1 m, then a hold) run through the streamer on 8 and on 20 model workers of 18 ms a job with the default queue ahead, and again with none
- **THEN** every frame with a request waiting has all workers busy, the generation rate is at least 80% of N / 18 ms, and without the queue ahead it is under 70% of it

### Requirement: TEST-019 Streaming perf scenes
The performance harness SHALL provide the scenes `dive`, `dive-fast`, `teleport-1m`, `teleport-2km`, `look-1m`, `look-2km` and `dive-cold` (`test-render --perf --scene NAME`, or `streaming` for all seven in one process, a convenience and not the way to measure RAM; `cargo xtask perf stream NAME`, and `cargo xtask perf stream all`, also `perf stream` without a scene, which runs the seven one after another, each in its own child process of the same binary, so that every scene starts cold and its RAM figure is its own), each driving the pipelined managed loop (STRM-016) on the real renderer along the camera script of TEST-018 at 60 frames per second of script time, paced by the real clock, which only paces and measures.
A scene SHALL take `--store DIR`, a stored bake (the production source is 16384 cells per face edge; `--global-res` names another resolution), read through a fresh reader per scene, and SHALL refuse to run without it unless `--allow-memory-bake` is given: the run then reads the in-memory bake, is labelled `NOT the production source` and its session is not valid for streaming budgets. The log SHALL record `protocol.source` (the store and its cells, or the in-memory bake) beside `protocol.field`, followed by what the tile pack held at the start of the scene (STRM-021, ADR 0045 point 3): pre-filled (the harness checked that every tile of levels F to L is in the pack for the run's cells; `--prefill-levels L`, default 4 (owner, 2026-10-16); F the render floor, LOD-011, default 3; an L below F is refused before anything runs), not pre-filled (P of T tiles present), or cold (`dive-cold`, whose reader, the same bake and field, never reads a tile from the pack). `dive` and `dive-fast` SHALL refuse to start, before the readiness gate (TEST-012) and naming the count and the command that pre-fills the store (`generate --prefill-dir`), unless the pack holds all those tiles (a smoke run only records the marker); `dive-cold` is a scene of its own so that cold numbers stay cold; the counts carry `prefill_tiles_used`, the tiles the scene took from the pack.
Each scene SHALL record per frame the plan, scheduler, upload, record, GPU (not measured here, and then absent) and wall time, the detail lag against the fresh plan of the frame's camera (TEST-020), the uncovered-node and blank-node counts, the uploaded bytes, the resident, in-flight and queued counts, the dispatched, uploaded and cancelled counts, the degraded tiles and the allocated terrain bytes in `<scene>.frames.txt`, and the column statistics in the scene's log. It SHALL print the verdicts of TEST-018 (the frame verdicts hold at any clock state; no GPU verdict is given), log the clock and P-state before, during and after the case (the lowest sample in the log's `after` slot), and report the RAM as the peak working set of the process that ran the scene (its own world and caches included; labelled the scene's own when one scene ran in the process) against 8 GiB (CON-21), and the driver-reported VRAM labelled as the whole GPU (an upper bound) beside the allocator's slots against the slots the tier's terrain share holds after the pool's fixed items (whole blocks, with the most slots resident; OVER if the pool exceeds the share's slots, counted with the gated measures), each or `not measured`, with the same figures in the log's counts (`process_peak_bytes`, `driver_vram_bytes`, `pool_slots`, `share_slots`, `max_resident_slots`, `scene_alone`: 1 when the process ran this scene alone, so the RAM figure is known to be its own: TEST-021) and one `SCENE-MEMORY` line per scene for the orchestration. It SHALL record the CPU's effective clock at the start and at the end of each case (`cpu_clock_before_mhz`, `cpu_clock_after_mhz` in the counts, or `not measured` on the console; the reading is the clock at that idle moment, not during the frames) and the active power plan with its GUID (`power_plan` on the console, `power_scheme` in the log), as facts of the host (TEST-012): recorded, never judged and never compared between logs. It SHALL fail the run, after writing the logs and naming the scene and the frame (`BLANK TILE` lines), if any frame drew a blank tile (the draw counts such nodes and has no ids for them, so the tile ids are given only where known) or, in every scene but `dive-fast` and `dive-cold`, left a node of its fresh selection uncovered. A valid session is compared only with the last valid log of the same scene (each scene has its own log and baseline), source and field, never across a source change.
`perf stream all` SHALL pass `--store`, `--global-res`, `--out`, `--machine-ready`, `--smoke` and `--allow-memory-bake` to every child (`--out DIR` becomes `DIR/<scene>.json`), run the gate (TEST-012) in each child before that child's measured case (the gate is not shared between children), not stop at a failing child, print after the last child a summary that lists all seven scenes with each child's exit status, its own RAM against 8 GiB, its whole-GPU VRAM and its slots against the share, and exit non-zero if any child failed.
A labelled smoke mode (`--perf-smoke --scene NAME`, `cargo xtask perf stream NAME --smoke`) SHALL run the same path on any adapter for a few frames and never be a measurement.
The scene `edit-latency` (`cargo xtask perf stream edit-latency`) is not one of the seven and is not part of `all`: it drives the editor's edit sequence (STRM-028, REND-033) over the pipelined managed loop on the real renderer and reports per stamp radius the time from the replaced definition to the first frame that shows the preview and to the first exact, idle frame; its budgets are the preview at most 16 ms, and exact at most 300 ms for a stamp up to 150 m and at most 1 s for a stamp up to 500 m and at 1 m altitude.

Verify: A, C
Status: active
Source: ADR 0032 points 4 and 8, ADR 0034, ADR 0036, TEST-012, TEST-018, STRM-016, TEST-020, LOD-011, ADR 0062

#### Scenario: Scenes
- **WHEN** the scene registry is listed
- **THEN** it holds exactly `dive`, `dive-fast`, `teleport-1m`, `teleport-2km`, `look-1m`, `look-2km`, `dive-cold`, in the scripts, the verdict rules and `cargo xtask perf stream`

#### Scenario: No store
- **WHEN** a streaming scene is started without `--store` and without `--allow-memory-bake` outside smoke mode
- **THEN** it refuses, naming the store, how to make one and the memory-bake option with its label

#### Scenario: Source in the log
- **WHEN** a scene ran over a store
- **THEN** the log has `protocol.source` with the store path and the cells, and a log whose source differs (an in-memory bake, another path, none recorded) is not compared and the report says so

#### Scenario: Pre-filled start and the cold dive
- **WHEN** a store pre-filled to levels F-L is read by the scenes
- **THEN** `dive`, `dive-fast` and the others log `protocol.source` with `prefilled coarse pack (levels F-L present at start)` and count the tiles they took from the pack, `dive-cold` logs `cold: the pack's coarse tiles are ignored` and takes none, and a store with fewer tiles makes `dive` and `dive-fast` refuse before the gate naming `P of T tiles` and `generate --prefill-dir` while `dive-cold` and the other scenes go on

#### Scenario: Smoke
- **WHEN** the seven scenes run in smoke mode on the software adapter over a stored 256-cell bake pre-filled to level 3 (floor 3)
- **THEN** each completes, prints the verdict lines and `GPU time: not measured`, writes, when `--out` is given, its log (marked not valid for budgets) and its frame columns, and no blank tile is reported

#### Scenario: Blank tile
- **WHEN** a frame draws a node with no tile of its own or of an ancestor, or a node of the frame's fresh selection has nothing drawn at, above or below it (not in `dive-fast` and `dive-cold`)
- **THEN** the scene's logs are written, `BLANK TILE` lines name the scene, the frame and the tiles, and the run fails

#### Scenario: One child per scene
- **WHEN** `perf stream all` runs on a fake process runner
- **THEN** it starts seven children in the order of the registry, each with one scene and the session's options passed through, takes each scene's RAM from its own child, and lists all seven scenes in the combined summary

#### Scenario: A failing child
- **WHEN** one child exits non-zero (a blank tile, an uncovered node)
- **THEN** the remaining scenes still run and the combined exit is non-zero, naming the failed scenes

#### Scenario: RAM and slots in the verdict
- **WHEN** a scene has run alone in its process
- **THEN** the RAM line reads `scene's own peak working set (child process)` against the 8 GiB budget, the terrain slots line reads `N slots allocated of M share slots`, and the driver VRAM line says whole GPU, upper bound, beside the same slot counts

### Requirement: TEST-020 Detail lag against a fresh plan of each frame's camera
The detail lag of TEST-018 SHALL be computed by one pure, GPU-free function of the fresh selection and the set of tiles drawn in the frame (`planet_frame::scenes::detail_lag`; the selection is `plan_terrain` of the frame's own request over the case's height field, so it is the plan the synchronous path makes and it is deterministic). At tier A the managed loop on fakes (fake clock, fake I/O, the reference field) SHALL compute it inline for every frame; a camera that holds still at the settled state, and one that only turns there at any rate (a 180 degree turn in 0.2 s included), has lag 0 and nothing uncovered in every frame, and a dive or a teleport script has no uncovered node in any frame. In a perf scene the lag SHALL NOT be computed on the timed path: the scene records for every frame the camera pose (the f64 `Camera` of the script) and the ids of the tiles of the plan actually drawn (resident and drawn that frame; a few kilobytes a frame), and after the case has ended and its loop been torn down (jobs cancelled, in-flight ones finished) a post-pass (`lag_post_pass`) makes the fresh selection of each recorded pose and judges it against that frame's drawn set, in contiguous chunks on scoped threads each with its own field and selection cache. A selection is a pure function of its request, so the result SHALL be identical for every thread count (CON-14) and equal, frame for frame, to the inline computation. A frame without a recorded pose SHALL fail the post-pass naming the frame (missing data); every lag verdict (gated, tracked or report-only) of a frame range containing a frame without a lag SHALL be OVER with the first such frame, never "not measured" and never a pass. The post-pass adds no frame time; its duration is printed per case, and the per-frame log carries the lag and the count of uncovered nodes (`lag`, `uncovered`), the verdicts a line `uncovered nodes` beside the lag: OVER, with the first frame and the tile ids, in every scene but `dive-fast` (an uncovered node is a blank tile: TEST-018), where it is reported.

Verify: A, C
Status: active
Source: ADR 0032 points 4 and 6, TEST-018, TEST-019, CON-03, CON-14, STRM-016

#### Scenario: Inline lag on fakes
- **WHEN** the managed loop on fakes draws a still, settled view for 30 frames
- **THEN** every frame's lag against the fresh plan of its camera is 0 with nothing uncovered, and during a dive or a teleport the lag is positive while tiles are missing and 0 once the draw set is resident

#### Scenario: Post-pass equals inline
- **WHEN** the cameras and drawn sets of a script run on fakes are replayed through the post-pass on 1, 2, 3 and 8 threads
- **THEN** every frame's lag equals the inline value exactly, for a dive, a teleport and a rotation, whatever the thread count

#### Scenario: Missing pose
- **WHEN** a frame has no recorded camera pose
- **THEN** the post-pass fails naming that frame, and a lag rule whose frames include one without a lag is OVER, not "not measured"

### Requirement: TEST-021 Milestone acceptance judges the hardware criteria from the logs of a valid window
`cargo xtask accept <milestone>` SHALL run the automated steps of the previous milestone's acceptance and SHALL judge the milestone's hardware criteria only from the logs of a valid perf window (`perf/logs/` or `--logs DIR`), never from a measurement of its own. The verdicts SHALL be the harness's own functions recomputed from the per-frame logs. The outcome SHALL be PASS, FAIL (a gated row over its budget) or INCOMPLETE (no row failed but a gated row is not valid for its budget or not measured); only PASS exits zero, and a missing, smoke, other-scene or overridden log is MISSING, never a pass. The command SHALL REFUSE, listing every reason, printing the commands of the window and of the acceptance, writing no report and exiting non-zero, when a gated log is missing, old-format or partial, a session is invalid for frame verdicts (the readiness gate, throttling, a smoke run, another adapter or power scheme, an owner override, noise; `planet_perf::validity` decides), the source is not the stored production bake, or the logs of one window disagree in source, field, adapter or power scheme. A refusal is not a failure of the milestone. With valid logs it SHALL write `docs/milestones/<milestone>-report.md` (as `target/review/<milestone>-report.generated.md` if that file exists or an automated step failed, never overwriting it) holding the verdict, the gated and the reported rows, the facts of the window and a slot marked TO FILL for every finding no log carries. Report-only rows are shown and never gated. The thresholds are named constants citing the ADRs.

The M4 and M5 procedures (their gated scenes and rows, the pre-fill rules, the cold-dive and `dive-fast` handling, refusals and report contents) are in `docs/archive/M4/accept-procedure.md` and `docs/archive/M5/accept-procedure.md`; the code is their live definition.

Verify: A
Status: active
Source: ADR 0032 (accepted, owner 2026-10-15), ADR 0033 points 1 and 8, ADR 0020, ADR 0034, ADR 0036, TEST-018, TEST-019, TEST-020, CON-21; opus-planner decisions of 2026-10-15 (M4 acceptance built before the perf window), LOD-011, ADR 0062

#### Scenario: A valid window
- **WHEN** the gated scenes' logs come from one valid session over the production store with every gated measure within its budget
- **THEN** the verdict is PASS, the report is rendered from the logs with the findings slots marked TO FILL, and report-only scenes are shown as such

#### Scenario: Refusals
- **WHEN** a scene is missing, a session is gate-failed or throttled, the source is an in-memory bake, a log is old-format, the RAM is not the scene's own or is missing, or the frames are partial
- **THEN** the command refuses with every reason and the window and acceptance commands, writes nothing and exits non-zero

#### Scenario: A completed report is kept
- **WHEN** `docs/milestones/<milestone>-report.md` already exists
- **THEN** the generated report goes to `target/review/<milestone>-report.generated.md`

#### Scenario: A window whose sessions started at an idle GPU clock
- **WHEN** every session passed the gate and started with the GPU in P8, and the frame verdicts of the five scenes are within budget
- **THEN** the verdict is PASS, each scene's facts say `session valid for frame verdicts: yes; GPU verdicts: NOT VALID (...)`, and a window with a smoke, wrong-adapter, power-scheme or throttled session is still refused with the reason

### Requirement: TEST-022 Golden review after M5: per-adapter verdicts, first goldens escalate (ADR 0061)
Goldens are per-adapter regression checks. `golden-review` SHALL judge the candidate of each adapter against that adapter's own golden: agreement between adapters (the ADR 0017 agreement of changed-pixel counts, ADR 0037 point 1(b), ADR 0052) is neither a condition to bless nor a reason to escalate, so a declared change of a debug or shaded view is blessed on each adapter that shows it, whatever the other adapters show, and rounding noise (at most 32 pixels at delta 1) is blessed as before. The first golden of any class (`debug`, `shaded`, `lit`, `sky`, `water`), on an adapter that has no golden of that name, SHALL escalate to the owner's `/bless`: the window of ADR 0037 point 1 is closed (`ADR_0037_M5_CLASSES` is empty). Existing lit, sky and water goldens still escalate (ADR 0017), except the look changes of TEST-036 (`AUTO-L`). The driver gate of ADR 0017 (a candidate from another driver than the recorded one escalates) is unchanged. A bless of a change (`AUTO-E`, `AUTO-L`; not `AUTO-R`, which blesses no change) SHALL also need the golden's declared bound tests green in the same run (ADR 0061 point 3): the proposal declares them under `Bound tests:` as `- <golden>: <test>, <test>` (named bare, `binary::name` or `crate::binary::name`), and `golden-review` SHALL find each of them green in the nextest JUnit reports of the run passed with `--tests` (a test that is missing, failed, skipped or retried is not green); a golden with no `Bound tests:` entry, a run without a `--tests` report, or a test that is not green SHALL escalate, naming it. An adapter that has goldens but delivered no candidates SHALL be reported as not run.

Verify: A
Status: active
Source: CON-18, ADR 0061 (supersedes ADR 0037 point 1 and ADR 0052; amends ADR 0017), ADR 0017, ADR 0035

#### Scenario: A first golden escalates
- **WHEN** a golden of any class has no golden on the adapter that delivered its candidate, declared or not, on one, two or three adapters
- **THEN** the verdict is `ESCALATE` with the reason `first golden`

#### Scenario: Per-adapter blessing
- **WHEN** a declared change of a debug view shows 951 changed pixels on one adapter, 40 on another and 5,000 at delta 3 on a third, or does not change on one adapter, or only one adapter delivered a candidate
- **THEN** each adapter that shows it is `AUTO-E` on its own candidate against its own golden

#### Scenario: The bound tests are enforced
- **WHEN** the same declared change of a golden is reviewed with its bound tests green, with one missing from the reports, with one failing, with no `Bound tests:` entry, and with no `--tests` report
- **THEN** only the first is `AUTO-E` (or `AUTO-L` for a look change); the others escalate naming the test, the missing declaration or the missing report; rounding noise and existing escalations are not changed by the tests

#### Scenario: Look classes unchanged
- **WHEN** an existing lit, sky or water golden changes without a look-change declaration
- **THEN** it escalates (`is a lit view`); with a pure look change it is `AUTO-L` under TEST-036

#### Scenario: Missing adapter
- **WHEN** an adapter with goldens delivered no candidates
- **THEN** the output says it did not run, and the look path (TEST-036) escalates for want of its debug-view evidence

### Requirement: TEST-023 Host load during a perf case
Every perf case (a view of the terrain scene, a streaming scene) SHALL record the machine's CPU load while it runs: a sampler on its own thread reads the cumulative CPU time of every process (the performance counters' raw class, which is the same in every locale) when the case starts, every 5 seconds and when it ends, and turns each pair of readings into the machine's busy share (percent of all logical processors, `Idle` excluded), the harness's share (its own process and its helpers `powershell`, `pwsh`, `nvidia-smi`, `wmiprvse`, `conhost`) and the competing share (the rest), with the five largest competing processes by name (instances of one name added). The log SHALL carry, in the run's `load` object, the number of samples, the mean and maximum of the machine's and the competing share, the harness's mean, the top competitors over the case (mean share over all samples, largest share, samples seen), the first and last samples (start and end) and the series; the console SHALL print one `host load` line per case and one `LOAD NOTE` line per note. A note SHALL be written when the competing share averages more than 15 % (ADR 0020's limit on the machine's load, applied to what is not the harness) and for each process of ADR 0020's busy list (`cargo`, `rustc`, `cargo-nextest`, `nextest`, `planet`, `clippy-driver`) that used 1 % or more of the machine in a sample (judged before the top five are cut); the notes are in the run's `load.notes` and in the log's top-level `load_notes`. The load is recorded only: no note, no share and no missing reading changes a validity answer, a verdict, a comparison or the acceptance of a log, and a log without `load` reads as before. A case whose load cannot be read (a smoke run, a host without the counters; the terrain views and the streaming scenes both print it) says `host load: not measured` and carries `"load":{"measured":false}` or no `load`.

Verify: A, C
Status: active
Source: M5 item 8 (status.md; tier C here is the unmeasured path of the smoke runs, the measuring sampler is read in the architect window and by an ignored live test), ADR 0020, ADR 0034, ADR 0036, M4 perf windows 1 to 5, TEST-012, TEST-019

#### Scenario: Harness, helpers and competitors
- **WHEN** two readings 10 s apart show the harness process at 25 % of an 8-processor machine, its `powershell` at 1 %, two `chrome` processes at 20 % and 10 % and `msedge` at 5 %
- **THEN** the machine's share is 61 %, the harness's 26 %, the competing 35 %, and the top list reads `chrome` 30 % then `msedge` 5 % without the harness

#### Scenario: Notes at ADR 0020's numbers
- **WHEN** a case's competing share averages 20 %, or exactly 15 %, or `rustc` used 2.5 % in one sample
- **THEN** the first and the third write a note naming the figures and ADR 0020, the second writes none, and in no case does `valid_for_budgets`, `frame_valid` or `gpu_session_valid` differ from the same log without `load`

#### Scenario: Not measured
- **WHEN** the host cannot be read, or the run is a smoke run
- **THEN** the console says `host load: not measured`, the log carries no numbers and no notes, and nothing is judged

### Requirement: TEST-024 Store check in the smoke run
A smoke run over a stored bake (`test-render --perf-smoke --scene S --store DIR`, `cargo xtask perf stream S --smoke --store DIR`) SHALL first check the store read-only and print the result before any scene: the store, `GLOBAL_VERSION` and `MESH_VERSION`, the ocean channel read at a fixed grid of 288 directions (12 latitudes by 24 longitudes) with the counts of sea and land, and the number of tiles of levels F to L (`--prefill-levels L`, default 4; F is the render floor, LOD-011, default 3) the tile pack holds, each present tile read and decoded through the pack's checks. The run SHALL fail before any scene, naming the problem and the command that fixes it, when the store has no ocean channel, when the channel reads all land or all sea on the grid, or when the pack lacks tiles of levels F to L (the compact form, the only form). The check SHALL write nothing to the store, and the smoke run is labelled as no measurement.

Verify: A, C
Status: active
Source: opus-planner request of 2026-10-17 (M5 item 8, before window 6), TEST-019, STRM-021, GEN-022, ADR 0045 point 3, LOD-011, ADR 0062

#### Scenario: A complete store
- **WHEN** the smoke run reads a stored bake pre-filled to level 3 with `--prefill-levels 3`
- **THEN** it prints `store check (smoke, read-only, NOT a measurement)`, `ocean channel: present, 288 directions read, N sea and M land`, `compact form 384 of 384 present` and `store check ok`, runs its scenes, and the listing of the store directory (names, sizes, modification times) is unchanged afterwards

#### Scenario: An incomplete pack
- **WHEN** the same store is smoked with `--prefill-levels 4`
- **THEN** the run fails with `store check FAILED`, the count `of 1,920 compact tiles of levels 3-4`, `MESH_VERSION` and the `generate --prefill-dir` command, before any scene runs, and the store is unchanged

#### Scenario: A store without a usable ocean
- **WHEN** the channel is missing, or reads all land or all sea
- **THEN** the problems name `no ocean channel` and `generate --global-dir`, or `reads land on all 288` or `reads sea on all 288`

### Requirement: TEST-025 M5 lit perf scenes
The performance harness SHALL provide the scene `lit` (`test-render --perf --scene lit`, `cargo xtask perf lit`) that measures the lit path (the look's sun, the atmosphere, the water pass, adaptive exposure, the tone map) at 1440p over the views ground 1 m, aerial 20 km, coast 2 km, coast 3 m and orbit (the viewer's cameras at 20 N 30 E and two cameras 2 km and 3 m above the water at the first shoreline east of 30 E whose sea reaches 2 km out and land 500 m in, found by `planet_frame::litscenes::find_coast`) and over the two coastal flights (`coast-glide`: 6 m over the water from 400 m out, 228 m towards the shore; `coast-descent`: 300 m to 4 m, log-spaced, 1,200 m out closing to 500 m; 240 cameras each, `--flight-frames N`), the flights once with `water.shore_filter` at the look's default and once at the other setting (`<flight>@filter0` or `@filter1`, for inspection). It SHALL refuse a world without a coast or without the ocean channel, naming the remedy. Each held view SHALL be planned and uploaded once, drawn in waited timed frames (`render(.., true)`) after `enable_lit`, the atmosphere and the water pass were enabled and warmed with an empty water plan, the exposure was seeded at the view and the timed warm-up frames ran (REND-017: no first-use work in a measured frame; an empty water plan draws no water, so the first frame with water nodes of a streaming scene on the lit path may pay the water pass's first use, which the held views and flights absorb in their warm-up frames), brought to the GPU's loaded state (ADR 0034, ADR 0036) and measured in three runs of `--frames` frames with the run-to-run noise rule and its one retry (ADR 0020); each flight camera SHALL be planned, its new tiles uploaded, drawn once untimed and twice timed, in one run. The log of a run SHALL carry, besides the waited frame time, the metrics `cpu_ms`, `gpu_ms` (the terrain pass, as in the terrain scene), `gpu_water_ms`, `gpu_sky_view_ms`, `gpu_aerial_perspective_ms`, `gpu_sky_composite_ms`, `gpu_exposure_histogram_ms`, `gpu_exposure_adapt_ms`, `gpu_tonemap_ms`, `gpu_scene_copy_ms`, the per-frame sums `gpu_atmosphere_ms` (sky view, aerial perspective and composite) and `gpu_water_total_ms` (water pass and scene copy) and `gpu_span_ms` (REND-028), and the counts nodes, draw calls, water nodes and draws, tile format and the lit and atmosphere flags; the static tables' upload has no row (a queue write on a body's load, not a pass of a steady frame) and the console says so. A static view SHALL be judged, when it is valid for GPU figures (ADR 0036), against the owner's budgets of 2026-10-15: the median of the atmosphere sum at most 1 ms, the median of the water sum at most 2 ms, 2.2 ms for the held view coast 3 m (ADR 0060; a view with no water node says `not in view`), and the terrain pass at most 8 ms, and, at any clock state, the p99 of the waited frame at most 20 ms; the GPU span of the lit frame is printed as a reported figure (timestamps serialise the passes, so it is an upper bound) and the owner's frame median of 16.6 ms is the streaming scenes' with `--lit`; a view not valid for GPU figures prints its figures with `NOT VALID for GPU budgets (<state>)` and no verdict; a flight prints the same rows as reported (`over (not gated)` when above) and gates nothing; a flight's clock samples are taken after its warm-up. The console SHALL print per view one row of every pass's median, p99 and maximum, the host load (TEST-023), and for the atmosphere and water sums the run-to-run noise, its absolute spread and whether the proposed floor of ADR 0036 point 3 (also above 0.1 ms) would have kept the view noisy (recorded, not applied). `--views a,b,c` SHALL restrict the views (a partial log is not a window and never becomes a baseline). The former scene `lit-formats` (the same views in both tile formats) is gone with the vertex format (ADR 0062); logs of windows 1 to 11 may hold one. The console SHALL also print how many frames stand behind the atmosphere and water sums (a frame that lost a pass drops out of the median). The streaming scenes SHALL take `--lit` (`perf stream NAME|all --lit`): the same scripts, the same pipelined loop and the same verdicts of TEST-018 and TEST-019 with each frame drawn lit with the atmosphere and the water of its camera (the lit plan and the water plan inside the timed frame, the lit path warmed before the settle), the log named `<scene>-lit.json` in a log directory, the path `stream-lit/<scene>` and `protocol.field` ending in `; lit path (atmosphere, water)`, so that a lit log is never compared with a debug-path log; GPU time stays not measured in them. A smoke run (`--perf-smoke`, `perf lit --smoke`) SHALL run the same path on any adapter at 640 by 360 for the lit scenes, print the pass rows and no budget rows, run the compact format on a software adapter and never be a measurement. `cargo xtask perf m5 --store DIR [--out DIR]` SHALL run `lit` and the seven streaming scenes with `--lit` in that order, each under the gate (TEST-012) and the streaming scenes each in their own process, continue after a failing part and exit non-zero if one failed.

Verify: A, C
Status: active
Source: M5 item 8 (status.md), the owner's M5 decisions of 2026-10-15 (atmosphere 1 ms, water 2 ms, frame 16.6 ms and 20 ms), ADR 0060 (coast 3 m water 2.2 ms), ADR 0034, ADR 0036, ADR 0041, ADR 0053, ADR 0020, REND-017, REND-028, TEST-012, TEST-019, TEST-023

#### Scenario: Budget rows of a static view
- **WHEN** a view valid for GPU figures has an atmosphere sum of exactly 1 ms and a water sum of exactly 2 ms, and another has 1.5 ms and 2.5 ms
- **THEN** the first is within both budgets and the second fails the atmosphere and water rows, and the GPU span row is reported in both

#### Scenario: The water budget of coast 3 m
- **WHEN** the held view coast 3 m has a water sum of exactly 2.2 ms, of 2.21 ms, and another held view has 2.1 ms (all valid for GPU figures)
- **THEN** coast 3 m is within its budget at 2.2 ms and over it at 2.21 ms, the other view fails its 2 ms budget, and the row prints the budget it was judged against

#### Scenario: A view below the clock floor
- **WHEN** a view's clock samples read 1,150 MHz in P2 and its waited frame p99 is 31 ms
- **THEN** every GPU row prints its figure with `NOT VALID for GPU budgets (P2 1150 MHz ...)` and no verdict, and the frame row is OVER at that clock state

#### Scenario: Water and atmosphere not in the view, and flights
- **WHEN** a view has no water node, or the atmosphere is not drawn, and a flight is over a budget
- **THEN** the row says `not in view` and fails nothing, and the flight's row says `over (not gated)`

#### Scenario: The coast and the flights
- **WHEN** a world has sea on the western half of a parallel and land on the eastern half
- **THEN** the coast is the first sea-to-land crossing east of 30 E with the heading towards the land, the glide holds 6 m over the water and the descent runs from 300 m to 4 m with any frame count, and a world without a shoreline, or with a pond whose sea does not reach 2 km out, has no coast

#### Scenario: Smoke on the software adapter
- **WHEN** the scene `lit` and a streaming scene with `--lit` run in smoke mode over an in-memory bake
- **THEN** every view and both flights with both shore-filter settings print a pass row and a waited frame time, the log carries the per-pass metrics where the adapter times its passes, the lit scenes print no budget row, the streaming log is `stream-lit/<scene>` with the lit field, and `--views` with an unknown name, `--views` or `--flight-frames` with another scene and `--lit` with the terrain scene are refused

### Requirement: TEST-026 Milestone M5 acceptance
`cargo xtask accept M5` SHALL follow TEST-021: it runs the automated steps of `accept M4` and judges M5's hardware criteria only from the logs of a valid M5 window (`lit.json` and the streaming scenes' `<scene>-lit.json`, what `cargo xtask perf m5` writes). The gated rows are, per held view (ground 1 m, aerial 20 km, coast 2 km, coast 3 m, orbit) of `lit.json`, the atmosphere at most 1 ms, the water at most 2 ms (2.2 ms for coast 3 m, ADR 0060), the terrain pass at most 8 ms, each only when the view is valid for GPU figures (ADR 0036), and the p99 of the waited frame at most 20 ms at any clock state; and, for the five streaming scenes on the lit path, every verdict of TEST-021. The coastal flights, `dive-fast`, `dive-cold`, the GPU span of a waited frame and the host load are reported, never gated. A view that is not valid for GPU budgets, a gated GPU row not measured or a coast view without a water node makes the outcome INCOMPLETE. The command refuses, as TEST-021 says, also when the frame size is not 2560 by 1440, the tiles are not compact, or a held view has fewer than three runs. The full procedure (refusals, report contents, finding slots) is in `docs/archive/M5/accept-procedure.md`; the code is its live definition.

Verify: A
Status: active
Source: M5 item 8 and item 10 (status.md), the owner's M5 budgets of 2026-10-15, ADR 0034, ADR 0036, ADR 0037, TEST-021, TEST-025

#### Scenario: Rows that cannot be judged
- **WHEN** a view's clock samples read 1,150 MHz, or the session started with the GPU in P8, or a coast view has no water node
- **THEN** the outcome is INCOMPLETE naming each row (`NOT VALID for GPU budgets (...)` or `a coast view must hold water`), the frame rows are still judged, and the command exits non-zero

#### Scenario: Logs that cannot be trusted
- **WHEN** a session is throttled, the frame size is 640 by 360, the bake is in memory, the tiles are not compact, a view has one run, a view is missing, a stream's source differs, or `lit.json` and a gated stream log are missing
- **THEN** the command refuses with every reason, the commands of the window and `cargo xtask accept M5`, writes nothing and exits non-zero

### Requirement: TEST-027 Flight capture for the look review
`cargo xtask capture flights` (and `test-render --scene capture-flights --out-dir DIR`, with `--store DIR` or `--allow-memory-bake`, `--size WxH` default 2560x1440 and `--flight-frames N` default 240) SHALL draw the two coastal flights of TEST-025 on the lit path, each with `water.shore_filter` at the look's default and at the other setting, and write every frame as `DIR/<flight>-filter<k>/frame_NNNN.png` with an index `capture.txt` (directory, frames, size, shore filter); `cargo xtask capture flights` SHALL then encode each sequence at 60 frames per second as `<name>.mp4` (H.264, yuv420p) when `ffmpeg` runs, and otherwise say that the PNG sequences stand. The default directory is `target/review/m5-flights`. The capture is a tool beside the harness and not a measurement: it takes no timestamp query, applies no gate, writes no perf log, prints no budget and is not to be run during a perf window (a rule of the project, not enforced by the tool); the world needs the ocean channel and a coast, and a missing output directory or world source is refused by the run before it draws.

Verify: A, C
Status: active
Source: M5 item 10 (status.md: the 1440p flight videos of the glide and the descent with shore_filter 0 and 1 for the owner's look review, ADR 0037), TEST-025, ATMO-017

#### Scenario: Frames per flight and filter
- **WHEN** the capture runs on the software adapter over an in-memory bake at 320 by 180 with two cameras per flight
- **THEN** four directories `coast-glide-filter0`, `coast-glide-filter1`, `coast-descent-filter0` and `coast-descent-filter1` (the look default 0 first, then 1) each hold `frame_0000.png` and `frame_0001.png` of 320 by 180, `capture.txt` lists them, and no perf log or budget is written

#### Scenario: Shore flights and close stills
- **WHEN** the capture runs (all flights by default, or the ones named by `--views A,B`; an unknown name is refused)
- **THEN** beside the two coastal flights it draws the capture-only flights `shore-run-30m` (20 s at 60 frames per second: 30 m above the water level, 150 m seaward of the waterline, which it follows over 500 m of beach from the terrain-height crossings, looking along the shore 25 degrees toward the land, pitched 8 degrees down) and `shore-approach-3m` (15 s: 3 m above the level, from 1 km out straight at the beach, ending 40 m past the waterline over the sand where it keeps 2 m above the ground), and four one-frame stills at eye heights above the higher of the terrain and the water: 0.5 m above the wet sand at the waterline looking along the shore, 0.5 m above the water 20 m out looking at the beach, 0.2 m above the sand at the waterline looking seaward, 0.1 m above the water looking along the shore; `--flight-frames N` replaces the frame counts of the flights
- **AND** the stills set the camera directly, below the viewer's 1 m ground clamp (VIEW-004), and the output and `capture.txt` say so; a one-frame entry is a PNG and gets no video; the perf scenes' flights (`coast-glide`, `coast-descent`) are unchanged

#### Scenario: Command lines
- **WHEN** `capture flights` is given a store, a frame count and the smoke flag
- **THEN** the cargo arguments run the capture scene (on the hardware adapter without the flag, on the software adapter with it), carry no perf or gate option and end with the output directory, and the `ffmpeg` arguments read the sequence at 60 frames per second and write H.264 in yuv420p

#### Scenario: Refusals
- **WHEN** no output directory, or neither a store nor `--allow-memory-bake`, is given, or the sub-command is not `flights`
- **THEN** the run refuses before any work and names what is missing

### Requirement: TEST-028 CPU settle between the children of perf m5
`cargo xtask perf m5` SHALL, after every child except the last, poll the competing CPU load (TEST-032: the mean over one readiness-gate window, ADR 0020) until a reading is below the gate's limit, at most 30 polls. It SHALL print one line per wait: the child, the last reading, the limit, the polls, `settled` or `NOT settled`. An unreadable load ends the wait. The next gate decides.

Verify: A
Status: active
Source: window 6 (three gate refusals after heavy children), ADR 0020, TEST-019

#### Scenario: Settling between children
- **WHEN** a session of three children runs with a settle between children
- **THEN** the settle is called after the first and the second child and not after the third, polls until a reading is below 15 %, stops at the cap or at an unreadable load, and its line says which

### Requirement: TEST-029 Held clock before the lit views
The warm-load phase of the lit views and flights (TEST-025; it replaces the stop condition of the one-reading warm-up of TEST-012 for them, the terrain scene and the streaming scenes keep it) SHALL render chunks of at least 1 s and 60 frames and end after 3 consecutive readings of the graphics clock at the clock floor (TEST-012), a reading below it restarting the count, capped at 30 s. The outcome SHALL name the readings held.

Verify: A
Status: active
Source: window 6 (coast-2km, coast-3m and the flights GPU-invalid), ADR 0034, ADR 0036, TEST-012, TEST-025

#### Scenario: Held clock
- **WHEN** the readings are 1702, 1327, 1450, 1420, 1410 MHz
- **THEN** the warm-up with 3 readings ends after the fifth, and with readings that alternate above and below the floor it ends at the cap, not reached

### Requirement: TEST-030 Log path of a single scene
`--out` of a single scene (`perf stream <scene>`, `perf lit`) SHALL take a directory (existing, or a path without an extension) and write `<scene>[-lit].json` inside it, or a path ending in `.json` as the file. Any other value SHALL be refused by the option check before the case runs, naming the file name the directory would get.

Verify: A
Status: active
Source: window 6 (single-scene `--out DIR`), TEST-019, TEST-025

#### Scenario: Out path
- **WHEN** `--out` is an existing directory, a new path without extension, a `.json` path, or an existing `.txt` file, for a streaming scene and for a lit scene
- **THEN** the log path is `<dir>/<scene>-lit.json`, the same under the new directory, the file itself, and a refusal by the option check before the case

### Requirement: TEST-031 Water plan counters in the streaming frames log
The `frames.txt` of a streaming case SHALL end with the columns `queries`, `tile_misses`, `band_queries`, `lit_plan_ms`, `deferred` and `node_bytes`, per frame: the water plan's field queries, book misses, band queries and milliseconds on the frame thread (all 0 on the debug path), the finished tiles that waited for the upload budget (the cap was reached) and the node-record bytes of the plan. With `upload_bytes`, `uploaded` and `upload_calls` they show whether a slow frame was an upload-capped one. They are recorded only: no verdict, count digest or comparison reads them. A log without the columns is refused as old-format.

Verify: A
Status: active
Source: M5 item 9a.1 (status.md), TEST-012, TEST-021

#### Scenario: The columns round-trip
- **WHEN** a frames log with counter values is written and read back
- **THEN** the values are equal and the header ends `queries tile_misses band_queries lit_plan_ms deferred node_bytes`

#### Scenario: A memoised plan asks nothing
- **WHEN** the same terrain plan is planned twice with one cache
- **THEN** the second plan's counter difference is 0, 0, 0

### Requirement: TEST-035 Streaming smoke without a perf window
A tier-B test SHALL run the real streamer and pool, at render floor 0 (`--floor-level 0`: at floor 3 the 384 roots load before the first frame and the first frames of a dive from orbit need no further tile job, so a short dive would ask the streamer for no work), through a short scripted dive (`test-render --perf-smoke --scene dive`, 48 frames, repeated with twice as many while the streamer has not shown it is alive, up to a wall-time cap of 60 s, checked between dives, whose expiry is the failure) from an empty cache over a small in-memory bake on the software adapter, with an explicit number of generation workers, and SHALL read the run's log for findings that name a configuration cap: the most jobs that ran at once below a third of the workers (at least two), fewer than 3 tile jobs finished or 3 resident slots at the peak (the streamer is alive; the counts depend on the machine, 187 jobs on a development machine and 5 on a 4-core CI runner), a pool below 23,109 slots, a median of the scheduler step above 0.5 ms or of the upload step above 1.6 ms (about a tenth, and ten times, the first measurements on the software adapter, 2026-10-17). It is not a performance verdict, and it never replaces a perf window. A run of the same dive with one worker where six are expected SHALL produce a finding that names the concurrency. Each run takes a few seconds.

Verify: B
Status: active
Source: M5 item 9 (owner, 2026-10-16), the M4 configuration cap, TEST-019

#### Scenario: A healthy dive
- **WHEN** the dive runs with 6 workers
- **THEN** there are no findings

#### Scenario: A slow runner
- **WHEN** a 48-frame dive finishes fewer than 3 tile jobs or has fewer than 3 resident slots at the peak (a loaded runner: 2 jobs observed)
- **THEN** the dive is run again with 96 frames, 192 and so on until at least 3 jobs finished and 3 slots were resident (`liveness_met`), and only then are the findings read; at the 60 s cap the last log goes to the findings, which name the missing jobs; the other checks (concurrency, pool, scheduler and upload medians) are unchanged

#### Scenario: An injected cap
- **WHEN** the dive runs with 1 worker and the check expects 6
- **THEN** a finding says that `load_running_max` is below what 6 workers allow

#### Scenario: Each check on a fixture
- **WHEN** a log carries a pool of 20,000 slots, 1 job, 1 resident slot, a scheduler median of 0.6 ms and an upload median of 2 ms
- **THEN** one finding names each of them, and values exactly at the limits pass

### Requirement: TEST-036 Look changes after the M5 review
`golden-review` SHALL bless the changed candidates of existing goldens of the look classes (`lit`, `sky`, `water`; `LOOK_CLASSES`) as `AUTO-L` (ADR 0037 point 2) when the change's proposal declares look parameter changes under `Look changes:` (`- <look data file>: <key> = <old> -> <new>; affects=<class>[, <class>]` per line) and all of these hold: (1) the change touches only look data (a file of `tests/goldens/look_data.txt` as the base branch has it) and inert paths (`docs/`, `openspec/`, `tests/goldens/`), every added line of a look data file is exactly `key = value` of a declaration's new value and every removed line exactly `key = value` of its old value (a longer key or value, or a second change in a comment, is not), and each declaration is found in the diff; (2) no debug or shaded golden changed beyond ADR 0017's rounding on any adapter, and every adapter with goldens took part in the run (an adapter that is NOT RUN leaves its debug views unchecked); (3) the golden is listed under `Expected golden changes:`, is in a class a declaration affects, and has a changed candidate on every adapter that has it, at least two. Any other candidate escalates with the failed condition named. The driver gate, ADR 0017's own rules, the per-adapter rules and the first-golden escalation of ADR 0061 are unchanged.

Verify: A
Status: active
Source: ADR 0037 point 2, ADR 0017, ADR 0035, M5 queue item 10

#### Scenario: A pure look change
- **WHEN** the proposal declares `shore_filter = 1 -> 0; affects=water, lit`, only the look file changed by that line, no debug view moved, and a declared lit golden changed on three adapters
- **THEN** every adapter's candidate is `AUTO-L`

#### Scenario: A look change plus code
- **WHEN** the same change also edits a Rust or shader file, or a look data line that no declaration names
- **THEN** the candidates escalate and the reason names the file or the line

#### Scenario: A line that only looks declared
- **WHEN** the changed line is `shore_filter = 10`, `max_shore_filter = 0` or `sun_lux = 9 # shore_filter = 0` for a declared `shore_filter = 1 -> 0`
- **THEN** the candidates escalate

#### Scenario: A debug view moved
- **WHEN** a debug golden changed by 33 pixels, or by delta 2, on one adapter
- **THEN** the candidates escalate; 32 pixels at delta 1 do not

#### Scenario: A golden outside the affected classes
- **WHEN** a water golden changes but the declarations affect only `sky`
- **THEN** it escalates

### Requirement: TEST-037 Streaming scenes take no cool start and no GPU rows
Before the measured span of a streaming scene the harness SHALL take no cool start and no warm-up (ADR 0094): its verdicts are CPU wall time, and the GPU temperature at the start stays in the log's clock sample. A run starting above 70 C SHALL print `hot start: <path> began with the GPU at <t> C (above 70 C; throttle <mask>)` (ADR 0094 point 4). The loop is paced to 60 Hz and CPU-bound, so no rendering brings the GPU to the loaded clock (look-2km at 58 C stayed at P3, 1,087 MHz, after 30 s unpaced). A streaming scene (`stream/<scene>`, `stream-lit/<scene>`) SHALL NOT make a session invalid for GPU verdicts by the clock it started at (it has none): the clock stays recorded in the log, the session line reads `no GPU rows (the pipelined scenes take no GPU time)`, and the acceptance facts of a scene say the same; logs written before this rule, which carry the idle-start warning, are still read as valid for frame verdicts. A view that takes GPU rows keeps ADR 0034's idle start rule.

Verify: A
Status: active
Source: perf windows 7 and 8 (every streaming scene started at P5 or P8; the lit dive's two device losses came after long runs on a hot GPU, most likely on a locked desktop: `docs/status.md`), the look-2km diagnostic run of 2026-10-18, ADR 0057, ADR 0094 (SPIKE-95: SPIKE-90 window 2 lost 26 min to capped cool-downs of streaming scenes), TEST-033

#### Scenario: Which steps a scene takes
- **WHEN** a smoke run and a measured streaming scene are started
- **THEN** neither cools down and no scene warms up

#### Scenario: A hot start is named
- **WHEN** a streaming run's first clock sample reads 70 C, and another's 74 C with throttle 0x4
- **THEN** the first prints nothing, the second the hot-start line with 74 C and 0x4

#### Scenario: An idle start of a streaming scene
- **WHEN** a streaming scene began at P8, 210 MHz
- **THEN** the session is valid for frame verdicts and for GPU rows (none exist), its line says `no GPU rows`, and the warnings are empty; the same start of a lit view still voids the session's GPU verdicts

### Requirement: TEST-033 Cool start of a view
Before the warm-up of every view (the terrain scene's and the lit scenes', not in a smoke run) the harness SHALL wait, idle, until the GPU temperature reads 60 C or less, polling every 5 s for at most 30 s, and SHALL print one line per view: the temperatures at the start and the end and the seconds, or `NOT cooled` with the cap. An unreadable sensor ends the wait at once. The wait adds nothing to a measured frame. A view that starts hot is judged by the clock floor's one-sided rule (TEST-034).

Verify: A
Status: active
Source: perf window 7 (the clock follows the GPU temperature under the software power cap), ADR 0057 point 1, ADR 0094 (the cap 120 s -> 30 s; SPIKE-95), TEST-012, TEST-029, TEST-034

#### Scenario: Cooling
- **WHEN** the temperature reads 74, 69, 64 and 59 C on four polls
- **THEN** the wait ends after three pauses (15 s) as cooled, and a GPU that stays at 72 C ends at the 30 s cap as `NOT cooled`

#### Scenario: Cool already, or no sensor
- **WHEN** the first reading is 55 C, or the sensor gives nothing
- **THEN** the wait ends at once, cooled in the first case

### Requirement: TEST-034 A pass below the clock floor
A view whose clock samples all read P0 and whose only throttle reason is the software power cap (0x4, with at most idle, applications-clock and sync-boost bits beside it; at least one sample reports it) SHALL be valid for GPU figures whatever its clock (ADR 0060), in the harness and in the re-derivation of `accept` (`clock::gpu_validity` over the logged samples and their throttle masks, one implementation). A view whose clock samples were all read, some below the clock floor (TEST-012, ADR 0036), in any other state SHALL be judged one-sidedly on its GPU rows (ADR 0057): a figure within its budget is a pass (`ok at a low clock`, with the state), a figure over its budget is inconclusive (`NOT VALID for GPU budgets`, not a failure, and the acceptance outcome is INCOMPLETE). A view with a missing or unreadable clock sample stays not valid, a view at or above the floor is judged as before, and comparisons between views still need both at or above the floor. The acceptance report SHALL print the clock state, the temperature range, the power and the software power cap reading beside the GPU rows of every view. The rule applies to the lit rows of the M5 scenes (TEST-025, TEST-026); the M4 terrain scene keeps its console wording (TEST-012).

Verify: A
Status: active
Source: perf window 7, ADR 0057 point 2, ADR 0060, ADR 0036 point 2, TEST-025, TEST-026

#### Scenario: Within budget at a low clock
- **WHEN** a view read 1,282 MHz and its atmosphere, water and terrain medians are within their budgets
- **THEN** its GPU rows are `ok at a low clock (P0 1282 MHz, below the 1400 MHz floor ...)` and it fails nothing

#### Scenario: Over budget at a low clock
- **WHEN** the same view's atmosphere median is 1.5 ms
- **THEN** that row is `NOT VALID for GPU budgets (over budget at a clock below the floor, inconclusive ...)`, no row fails, and the window is INCOMPLETE

#### Scenario: A power-capped P0 view is valid (ADR 0060)
- **WHEN** a view's samples all read P0 at 1,245 to 1,365 MHz with throttle mask 0x4 only
- **THEN** it is valid for GPU figures, a figure over its budget is OVER (not inconclusive), and the same samples with a thermal, hardware-slowdown or power-brake bit beside the cap, with an unreadable mask, in P2 or in mixed P-states, or with no throttle reason at all, keep the verdict of ADR 0057 (below the floor); a log whose samples carry no masks keeps it too

#### Scenario: Acceptance re-derives it
- **WHEN** `accept M5` reads a log whose run recorded `gpu_valid` false at P0 1,290 MHz with the power cap
- **THEN** it derives the view valid from the logged samples, prints that the verdict differs from the recorded one, and judges the rows with it

#### Scenario: At a valid clock
- **WHEN** a view's samples are all at or above the floor
- **THEN** a figure within its budget is ok and one over it is OVER, as before

#### Scenario: The log's words
- **WHEN** a run of a log has `gpu_valid` false and `gpu_clock_state` `P0 1282 MHz, below the 1400 MHz floor`
- **THEN** acceptance reads it as below the floor at P0 1282 MHz, and `no clock sample` stays not valid

### Requirement: TEST-032 One CPU-load reading for the gate and the settle poll
The CPU load of the readiness gate (TEST-012) and of the settle poll of `perf m5` (TEST-028) SHALL be one reading: the competing load, the share of the whole machine that processes other than the reading process and the helpers it starts to read the machine (`powershell`, `nvidia-smi`, `wmiprvse`, `conhost`) used over the 10 s window, from two readings of the raw per-process CPU times (TEST-023). The gate's failure line SHALL say `competing load`. The readiness gate's other conditions are unchanged.

Verify: A
Status: active
Source: window 7 (the settle poll read 8-14 % where the gate refused at 15.5-18.5 %), ADR 0020, TEST-023, TEST-028

#### Scenario: The harness start is not load
- **WHEN** a freshly started harness process uses 30 % of the machine and a browser uses 6 %
- **THEN** the gate's reading is 6 %

#### Scenario: The previous child's tail is load for the poll
- **WHEN** the settle poll of the parent reads the same interval
- **THEN** it counts the child as a competitor and reads 36 %, and a quiet machine reads 0 %

### Requirement: TEST-038 Golden review evidence is enlarged for judging
For every candidate whose golden changed on an adapter, `golden-review` SHALL write to `target/review/golden-review/<adapter>/` two images of golden | candidate | diff (changed pixels red, the others dimmed) enlarged by nearest-neighbour: `<name>.png` at the largest factor of 8, 6 and 4 for which the three panels and their 4-pixel gaps stay within 2,400 px of width (4 where none does), and `<name>.crop.png` of the bounding box of the differing pixels widened by 4 pixels on every side (clipped to the picture, at least 16 pixels in each direction where the picture allows), at the largest factor of 32, 24, 16 and 8 for which the width stays within 2,400 px (8 where none does). `report.md` SHALL name both files for each such candidate and give the bounding box of its differing pixels as `x0..x1, y0..y1`. A full-size inspection render is not part of the default run.

Verify: A
Status: active
Source: owner (2026-10-18), ADR 0017, TEST-022

#### Scenario: Scale
- **WHEN** the pictures are 128 px, 256 px and 1,000 px wide
- **THEN** the factors of `<name>.png` are 6, 4 and 4, and every image panel is an exact nearest-neighbour enlargement (each source pixel a factor-square block)

#### Scenario: Crop
- **WHEN** the differing pixels span x 43..84 and y 27..68 of a 128x96 picture, or are a single pixel in a corner
- **THEN** the crop is x 39..88, y 23..72 and the single-pixel crop is 16 pixels square inside the picture, and a picture smaller than 16 pixels is cropped to the whole picture

### Requirement: TEST-039 CPU calibration decides whether a perf scene counts
A perf scene SHALL record the CPU calibration of STRM-022 (a fixed kernel timed alone and on the pool's threads, `load_calib_<before|after>_single_us`, `..._parallel_median_us` and `..._threads`) before and after its case, in the streaming scenes and in the lit views and flights alike (not in a smoke run, unless `--calibrate` asks for it so that the logging can be proved on any adapter). The scene's verdicts count only if every reading logged is within its limit: before single at most 52,000 us, before parallel median at most 112,000 us, after single at most 56,000 us, after parallel median at most 112,000 us (ADR 0065); a reading equal to its limit is within. The parallel limits hold for 18 threads, the calibration's thread count (TEST-089): a log with another or no thread count is judged on its single readings alone. A scene with any reading over its limit SHALL get no verdict: a session cause `no verdict: CPU calibration of '<scene>' outside the limits (ADR 0065): <when> <kind> <reading> us over <limit> us` (one clause per reading), voiding the frame verdicts, not the GPU verdicts (TEST-089), in the log's `warnings`, in its `frame_valid`, and in the console's session lines. The log SHALL carry `cpu_calibration_valid` (`true`, `false`, or `null` when no run logged a calibration) and `cpu_calibration_reasons`. `cargo xtask accept` SHALL judge the calibration again from the logged counts of every run, as it judges throttling and noise, and name the reason in its refusal; a log without calibration counts is not judged (not invalid), and a reason recorded at run time stands when the log has no counts to judge again. The limits are named constants of the perf crate with their data in the doc comment.

Verify: A
Status: active
Source: ADR 0065, ADR 0093 (SPIKE-95), STRM-022, TEST-012, TEST-021, perf windows 7 and 11 and the desktop-app smoke (`docs/archive/M5/perf/smoke-desktop-app.md`), owner (2026-10-19)

Scope: the limits are the reference machine's calibration (Rasierklinge, ADR 0065), and they give no verdict on another machine (ADR 0092 point 5): readings logged on another adapter than the reference one (by the readiness gate's rule; a log names its adapter) are recorded and judged `no verdict (not the reference machine)`, neither a session cause nor `cpu_calibration_valid` false; on the reference machine the parallel limits apply at its 18 threads (TEST-089).

Rationale (the data of 2026-10-19, in microseconds): on the quiet machine (native-UI coder session; competing processes 0.8 to 3.8 % of the CPU) before single spreads 46,170 to 49,913, before parallel median 85,042 to 106,885, after single 46,329 to 51,080 (59,335 in the one dive with `git` at up to 17 %), after parallel median 90,357 to 103,874; the slow planner terminal (2026-10-16) read before single 56,696 to 78,076 and before parallel median 127,845 to 131,044. The first rule (single 50,000, parallel 100,000, before and after) would have voided, on the quiet data, 2 of 7 window-11 scenes and 2 of 3 smoke dives on the before parallel median and 4 of 10 after single readings; the limits above, the quiet maximum plus about 5 %, void every scene of the slow state and the git-disturbed dive and none of the quiet scenes. SPIKE-95 (2026-11-02): with one timing per reading and the reading before the cool-down, the rule voided 36 % of the unloaded attempts of SPIKE-90 window 1 and 5 of 6 quiet reserve sessions; the readings of 2026-10-19 were single timings, so the limits are kept until the first window measures the new estimator.

#### Scenario: Limits and boundaries
- **WHEN** each of the four readings equals its limit, and then is one microsecond over
- **THEN** the scene is within at the limit, and with a reading over it the scene gets no verdict naming that reading, its value and its limit

#### Scenario: The quiet machine counts, the disturbed scene does not
- **WHEN** the extremes of windows 7 and 11 and the smoke dives are judged, and the slow planner terminal's dive (before single 66,877, parallel 130,386) and the smoke dive with `git` (after single 59,335)
- **THEN** the quiet scenes are within, and the others get no verdict with the readings named

#### Scenario: Old logs
- **WHEN** a log written before the rule is judged again: with calibration counts out of range, within range, or without calibration counts (the lit scenes before this change)
- **THEN** the first is no verdict, the second is valid, and the third is not judged and stays valid; a recorded calibration reason the counts do not support goes away

#### Scenario: Accept names the reading
- **WHEN** `accept` is given a window whose `dive` log has an out-of-range calibration
- **THEN** it refuses the window with `INVALID for frame verdicts` and the reason naming the scene, the reading and the limit

#### Scenario: The logging is wired in every kind of scene
- **WHEN** a smoke run of one lit view, one lit flight (both shore-filter runs) and one streaming scene is given `--calibrate` on the software adapter, and a smoke run of a lit view is given none
- **THEN** every run of the first logs the four readings and the two thread counts (positive), and the log has `cpu_calibration_valid` null with the reason `no verdict (not the reference machine)` (the software adapter is not the reference machine, ADR 0092 point 5); the run without the option logs none and has `cpu_calibration_valid` null with no reason

### Requirement: TEST-089 The CPU calibration's estimator, moment and scope
A calibration reading SHALL be the smallest of 5 single timings and the median and maximum of the parallel repetition with the smallest median of 3 (STRM-022) on 18 threads (fewer on a smaller machine), not the pool's, the one before the case taken right before the first measured frame, after the settle and, where the scene has them, the cool-down and warm-up (ADR 0094). A reading outside TEST-039's limits SHALL void frame verdicts only; GPU rows stand. A run whose own load runs then (the reserve loads, BUDG-012) SHALL log `load_calib_declared_load` = 1; its reasons get the suffix ` (declared load: recorded, not voiding)` and void nothing. `accept` SHALL judge likewise; acceptance still needs frame validity.

Verify: A
Status: active
Source: ADR 0093 (SPIKE-95), ADR 0092, ADR 0094, ADR 0065, TEST-039, STRM-022

#### Scenario: The calibration voids frame verdicts only
- **WHEN** a lit session's only cause is a calibration reading over its limit
- **THEN** `frame_valid` is false, `gpu_session_valid` is true, the console says the frame verdicts are not valid and the GPU verdicts are, and `accept` judging the log again agrees

#### Scenario: A declared load is recorded, not voiding
- **WHEN** a reserve run logs `load_calib_declared_load` = 1 with a before single reading of 62,183 us, and a run without the count logs the same reading
- **THEN** the first session has no calibration cause, `cpu_calibration_valid` false and the reason with the declared-load suffix, the second gets no frame verdict, and `accept` judging both logs again agrees

#### Scenario: The estimator
- **WHEN** the single timings 61,000, 47,800, 52,300, 48,100 and 49,000 us and three parallel repetitions with medians 104,000, 95,000 and 97,000 us are reduced
- **THEN** the single reading is 47,800 us and the parallel median and maximum are those of the 95,000 us repetition, chosen by its median and not by its fastest thread

#### Scenario: The parallel reading's threads
- **WHEN** the calibration's thread count is asked on machines with 20, 8 and no readable threads
- **THEN** it is 18, 8 and 1, whatever the tile pool's size

### Requirement: TEST-040 Perf preflight
A preflight SHALL run before a perf window (`cargo xtask perf preflight [--out DIR] [--smoke] [--machine-ready]`, the scene `preflight` of the binary). It SHALL sample the machine's load for about 70 s, run the readiness gate (ADR 0020, TEST-012) at the start, and measure the CPU calibration (STRM-022) three times about 30 s apart, on the calibration's thread count (TEST-089). It SHALL report the AC state, the active power plan, the top 5 competing processes by mean CPU share over the sampled period, and each calibration reading with its limit. It SHALL refuse, with a non-zero exit and one line per cause naming the reading and the limit, when any gate condition fails, when a calibration cannot be measured, or when the worst of the three readings lies over a limit of ADR 0065 for a reading taken before a case (TEST-039: single over 52,000 us, or parallel median over 112,000 us at the reference thread count); it SHALL otherwise print `PREFLIGHT OK`. The decision SHALL be a pure function over the measured facts, used by the scene and tested at tier A. With `--out DIR` the report SHALL be written to `DIR/preflight.md`. `--smoke` SHALL run one round on any adapter, print the report, and never refuse; `--machine-ready` SHALL print every failure as an owner override and not refuse. A preflight SHALL NOT be a measurement and SHALL NOT change any perf log.

Verify: A, C
Status: active
Source: M5 process review improvement 3, ADR 0020, ADR 0065

Scope: its calibration limits are the reference machine's (TEST-039), at the reference thread count; a preflight serves the reference machine's perf windows (ADR 0020). On another machine its rounds are reported as `no verdict (not the reference machine)` and never refuse; the gate refuses the adapter there.

#### Scenario: Ready machine
- **WHEN** the gate has no failure and all three calibrations are within the limits
- **THEN** the decision passes and the report lists the AC state, the power plan, the top 5 processes and the readings

#### Scenario: Refusals
- **WHEN** the gate fails (battery, a build process, high load), or a calibration is missing, or the worst single reading is over 52,000 us, or the worst parallel median at the reference thread count is over 112,000 us
- **THEN** the decision refuses and names each cause with its measured value and limit

#### Scenario: Worst of three
- **WHEN** two calibrations are within the limits and the third is over
- **THEN** the decision refuses, naming the third reading

#### Scenario: Smoke
- **WHEN** the scene runs with `--smoke` on the software adapter
- **THEN** it prints the report and exits successfully whatever the readings

### Requirement: TEST-041 Edit-latency stages
The `edit-latency` scene (TEST-019) SHALL record, for every run, where the time of the edit went, and print and write a second table after its budget table: the durations of the three calls of the edit in the editor's order (`WorldTerrain::set_definition`, `ManagedLoop::edit` with the find of the tiles, `set_preview` with the `preview_delta` that makes its argument); and, as instants in milliseconds from the call of `set_definition`, taken at the end of the frame that first shows the stage, the first frame after the edit that delivered a plan (with the worker's own time for that plan), that delivered the residency set R, in which a tile job had been handed to the spawner since the edit, in which half of the refresh requests and in which all of them had completed (the streamer's refreshed counter), and in which nothing waited for an upload and no job was in flight; and the median wall time of the frames of the run. The scene SHALL make the find of the tiles as the editor does (`planet_editor::feed::edited_tiles` over the resident tiles) and the table SHALL add, after the frame median, the duration of that find (inside the edit call) and the instant of the first frame after the edit whose draw plan is exact (`DrawKind::Exact`, every drawn tile has the plan's key), which may come before the idle frame the exact time waits for. The columns SHALL be the medians over the repeats of a case, `-` for a stage that did not happen, and the budget table SHALL read "exact" as the tiles the plan draws (ADR 0072): its exact column and its verdict are the median instant of the first frame after the edit whose draw plan is exact, `-` when it did not happen, and the time until nothing is left to do (every resident tile refreshed, no job in flight, no upload waiting) stays a column of the stages table, recorded and not gated. The scene takes `--settle-ms N` (the refresh settle window of ADR 0072, default 25 as the editor sets it; 0 holds nothing) and the stages table SHALL print it, with the three pre-emption counts of the run (refreshes coalesced, running jobs cancelled, results dropped unuploaded, STRM-031), so a run at 0 and a run at the default show the settle's share of a case. A third table SHALL give, for the first run of each case, the refreshed set by level: the level, its worst-case sample spacing (`LodParams::sample_spacing`), the tiles the edit named, how many of them the plan drawn before the edit contained (the others are resident only) and how many lie at a level whose sample spacing is above the stamp's largest change. The scene SHALL create the `--out` directory when it is missing.

Verify: C
Status: active
Source: window 13 (2026-10-19), window 14 (2026-10-19), window 15 (2026-10-20), TEST-019, M6 plan rows E1 and E3, ADR 0072

#### Scenario: The stages table
- **WHEN** the scene runs in smoke mode
- **THEN** after the budget table it prints the stages table with the columns above and a row for the case, the durations, the frame median and the find call are numbers, and `edit-latency.md` holds the tables

#### Scenario: The verdict reads the drawn tiles
- **WHEN** a case's runs have a first all-drawn-exact frame earlier than the idle frame
- **THEN** the budget table's exact figure and verdict use the drawn-exact median, the all-exact time is a column of the stages table, and the stages table prints the settle window and the three pre-emption counts

#### Scenario: The refreshed set by level
- **WHEN** the scene runs in smoke mode
- **THEN** it prints the refreshed-set table with at least one row for the case, the named tiles are the sum of the drawn and the resident-only ones, and `edit-latency.md` holds the table

#### Scenario: An edit that never becomes exact names what it waits for
- **WHEN** a resident tile's refresh is held by the settle window, then queued behind a busy job, then run
- **THEN** the streamer's report of the tile (the data the scene's error prints for each substituted node, with the wanted against the resident key and whether the edit's set named it, and the window's stall report prints as held and queued counts) says held, then queued in the draw class (the queued count per class includes it), then resident and no longer stale

### Requirement: TEST-042 The brush cases of the edit-latency scene
The `edit-latency` scene (TEST-019, TEST-041) SHALL run, after the hill cases of each altitude it is measured at 200 m and 2 km, brush cases: one brush item in the layer `brush` holding one raise stroke of 20 points a quarter of the radius apart, running east and centred on the place the views look at, with a strength of a fifth of the radius up to 100 m, a reach that holds the stroke and its radius and a bound on the change equal to the strength, at the radii 150 m and 1 km (`editperf::case_brush`). The case SHALL be edited and taken back as a hill case is (the same sequence and stages; the footprint find from the item's anchor and reach; the preview delta with the brushes (`preview_delta_on`, as the editor sets it), so the preview column reads the first frame that shows the chain of preview stamps), and its rows in the budget table, the stages table and the refreshed-set table SHALL print the radius as `<r> m brush` so that no brush row is read as a stamp. A smoke run SHALL add the 150 m case at 200 m, and fail when the brush edit never becomes exact. The brush rows are read against the same exact budgets by radius and altitude as the hill rows. A gated row with no frame that showed the preview SHALL be judged on its exact time alone and say `(no preview)` in its verdict; `no result` stays for a row with no exact frame.

Verify: C
Status: active
Source: opus-planner (2026-10-20), TEST-019, TEST-041, VIEW-035, docs/status.md (coarse-first refinement parked)

#### Scenario: The smoke run
- **WHEN** the scene runs in smoke mode on the software adapter
- **THEN** it prints a `200 m | 150 m brush` row in each of the three tables, the budget row has an exact time, the stages row has its durations, the settle window and the three pre-emption counts as numbers, and `edit-latency.md` holds the rows

### Requirement: TEST-043 The preview cost of the edit-latency scene
The `edit-latency` scene (TEST-019, TEST-041, TEST-042) SHALL print, after its other tables and write to `edit-latency.md`, a preview cost table: for each altitude, on the last view of that altitude, the frame planned and drawn with 0, 8 and 32 (`MAX_PREVIEW_STAMPS`) active preview stamps (a row of hill stamps of reach 400 m, a third of a reach apart, set as the transient preview, so that every flagged node evaluates all of them), the number of flagged nodes against the nodes of the plan, the median GPU time of the frame from the timestamp queries when the device has them (`-` when not), the median wall time until the GPU finished it, and the number of timed renders (20; 3 in a smoke run). The numbers are for the perf window to read; a smoke run only checks that the table is printed with 0, 8 and 32 stamps, that the wall times are numbers, and that no stamp flags no node and 32 stamps flag some.

Verify: C
Status: active
Source: opus-planner (2026-10-20), REND-033, VIEW-036, TEST-041, TEST-042

#### Scenario: The smoke run
- **WHEN** the scene runs in smoke mode on the software adapter
- **THEN** it prints the preview cost table with the rows 0, 8 and 32 for the altitude, the wall times are numbers, 0 stamps flag 0 nodes and 32 stamps flag at least one

### Requirement: TEST-044 The regional, ridge and region cases of the edit-latency scene
The `edit-latency` scene (TEST-019, TEST-041 to TEST-043) SHALL also run, for each altitude, regional stamps (hill stamps of the radii 5 km and 40 km, the largest an item can reach, `CELL_EDGE_M`) from the altitudes 2 km and 20 km, one ridge of 5 km (17 points, 30 m high, 200 m of half-width, straight, centred on the place the views look at) and one region of 2 km (a square, the layer `regions`, labelling only) from the altitudes 200 m and 2 km. The region case SHALL put the region with the surface type rock into the world first and edit its surface type to forest in place (the edit names its tiles by the region's anchor and reach, and the earlier state is taken out again after the repeats). The rows of these cases SHALL print the size as `<r> m` (the regional stamps), `<n> m ridge` and `<n> m region` in the budget, stages and refreshed-set tables, and their verdict SHALL read `recorded` with no budget (the regional stamps over 1 km, the ridge and the region are not gated; a number is set after measuring). A smoke run SHALL add the region at 200 m (not the regional stamps and not the ridge: they stay in the measured scene, and their construction is tested at tier A, so that the smoke fits the time limit of the software adapter on a runner), and fail when an edit never becomes exact.

Verify: C
Status: active
Source: opus-planner (2026-10-20), M6 gate evidence G2 and G3, TEST-019, TEST-041, TEST-042, TEST-043

#### Scenario: The smoke run
- **WHEN** the scene runs in smoke mode on the software adapter
- **THEN** it prints the row `| 200 m | 2000 m region |` in the budget table with an exact time and the verdict `recorded`, and `edit-latency.md` holds it

### Requirement: TEST-045 The edit-scale scene
`planet test-render --scene edit-scale --store DIR` SHALL make synthetic item sets of the counts named by `PLANET_SCALE_COUNTS` (default 100, 1,000, 5,000 and 20,000) from `PLANET_SCALE_SEED` through the editor session (every put pays what an edit pays) into `PLANET_SCALE_DIR/n<count>` as item files, and for each set measure on the CPU (no GPU context, no readiness gate, indicative): the load of the files into an editor with time and working set, the clone and swap of the definition, the field's `height`, `height_bounds` and `inputs_hash_for` per call over the cluster and over empty ground, the plan job cold and warm at 2 km, 200 m and 30 m over both, the generation of tiles in the cluster, and the editor's lists and frame with the mode on. The sets SHALL be a function of the seed (the same counts, kinds and strokes for the same seed), 80 % of the actions in a disc of 25 km round the place the edit-latency scene edits and the rest over the planet, a mix of hills, craters, plateaus, ridges, channels, regions and brush piles of 1 to 64 strokes (`PLANET_SCALE_NOBRUSH` leaves the brushes out). `PLANET_EDIT_ITEMS=DIR` SHALL load a set into the definition of the edit-latency scene. A set that exists is reused.

Verify: A
Status: active
Source: opus-planner (2026-10-22, SPIKE-29: the owner asked how far authored edits scale), ADR 0066 (the revisit trigger of 20,000 items), TEST-041

#### Scenario: A set is a function of the seed
- **WHEN** 60 actions are made in an in-memory editor twice with the same seed, and once with another
- **THEN** the first two sets have the same kinds, counts and strokes, the other differs, and the sets hold at least four kinds of edit

#### Scenario: The mix and the cluster
- **WHEN** 10,000 kinds and 4,000 places are drawn
- **THEN** the shares of the kinds are within two points of the declared mix (hills 22 %, craters 18 %, plateaus 12 %, ridges 8 %, channels 5 %, regions 5 %, brush piles 30 %), and 80 % of the places (within two points) are within 25 km of the cluster centre

#### Scenario: The counting field
- **WHEN** a field is wrapped by the scene's counting field and asked for heights, bounds and hashes
- **THEN** the values are those of the field and the counts and times of each kind of call are reported

### Requirement: TEST-048 Pose stills
`test-render --scene capture-stills --poses FILE --out-dir DIR` (a world source as in TEST-027; `--size WxH` default 2560x1440; `--views A,B` selects poses by name) SHALL draw each pose on the lit path over the base terrain of the world and write `DIR/<pose>.png` and `DIR/stills.txt` (pose, size, eye latitude, longitude and height, heading, pitch, sun hours, plan nodes, capped nodes). A bad file or call SHALL be refused before it draws. The tool is not a measurement: no gate, no timestamp query, no perf log. The eye SHALL be `altitude_m` over the ground of the world's field.

Verify: A, C
Status: active
Source: opus-planner (2026-10-24), M8-4 and M8-8 look reviews, TEST-027, ADR 0086, ADR 0085

#### Scenario: Two poses
- **WHEN** the scene runs on the software adapter over a small store with two poses on the ground
- **THEN** it writes one PNG of the requested size per pose and `stills.txt` with a line per pose, and the two images differ in their sun

#### Scenario: A bad call
- **WHEN** `--poses` is missing, `--views` names no pose, or `--poses` is given to another scene
- **THEN** the run is refused before it draws

### Requirement: TEST-050 Poses file
The poses file (TOML) SHALL hold the keys of the table; a bad value SHALL be refused naming the key and the value. A key the table does not list (`chunk_timeout_s`, `horizon_cell_m`, `coarse_horizon`) SHALL be ignored.

| Key | Meaning | Default |
|---|---|---|
| `[place]` `anchor = "largest-river"` | largest river, at least `min_height_m` high (0) | or `lat`, `lon` |
| `[[pose]]` `name` | names the PNG | required |
| `altitude_m`, `back_m` | eye over the ground; behind the anchor | required |
| `heading_deg`, `pitch_deg` | clockwise from north; down | required |
| `sun_local_hours` | local solar time, or `sun_from` an F9 file (VIEW-084) | required |
| `sun_declination_deg` | degrees | 0 |

Verify: A
Status: active
Source: TEST-048, lead 2026-12-03 (E5 follow-up)
Detail:
- `[place] items_from = "FILE"`: an F9 bundle (beside the poses file, or absolute) whose recorded edits are put into the world before the poses, and the lakes flood over them (TEST-187); a value that is not a file name is refused naming the key

#### Scenario: A bad value
- **WHEN** `heading_deg` is a string, or `pitch_deg` is missing, or a name is given twice
- **THEN** the file is refused naming the key and the value

### Requirement: TEST-053 Look override and views in the poses file
The poses file (TEST-050) SHALL take the keys of the table; a bad value SHALL be refused naming the key and value. The override is a sample look, never stored or keyed.

| Key | Meaning | Default |
|---|---|---|
| `[[pose]]` `view` | a view of the viewer's J cycle, drawn instead of the lit one | `lit` |
| `[look]` `ground_detail` | detail strength, 0 to 1 | the environment's (0) |
| `[look]` `ground_patch` | the patch break-up (REND-055, LOOK-012), 0 or 1e-6 to 0.5 | 0 (off) |
| `[[look.curve]]` `material`, `input`, `lo`, `hi` | one curve of the ground materials (LOOK-008), replacing the pair | the look's |

Verify: A
Status: active
Source: opus-planner (2026-10-26), look review 2, TEST-050

#### Scenario: A look table and a bad name
- **WHEN** the file gives a `[look]` table and a pose `view`, or a `view`, `material` or `input` names nothing, or `ground_detail` lies outside 0 to 1 or `ground_patch` outside 0 and 1e-6 to 0.5
- **THEN** the plan carries the detail, the patch, the curves and the view, and a bad name or value is refused naming the key and the value

### Requirement: TEST-051 Anchor relief
The `[place]` table of the poses file MAY give `relief_radius_m` and `relief_min_m` (together) and `relief_max_m` (default unbounded); the `largest-river` anchor SHALL then be the largest river among the cells whose coupled-run heights within the radius span `relief_min_m` to `relief_max_m`. Giving one of the pair alone SHALL be refused.

Verify: A
Status: active
Source: opus-planner (2026-10-25), look review 1 second site, TEST-050

#### Scenario: A relief window
- **WHEN** the `[place]` table gives `relief_radius_m`, `relief_min_m` and `relief_max_m`, or only one of the pair
- **THEN** the `largest-river` anchor is the largest river among the cells whose heights within the radius span the window, and a lone limit is refused

### Requirement: TEST-052 Anchor on the steepest river
`[place] anchor = "steepest-river"` (`slope_radius_m`; optional `ground_min_m`, `ground_max_m`, `min_area_m2`) SHALL anchor on the coupled run's river cell of at least that drainage area, with ground on the base field in the range, whose surroundings within the radius have the steepest slope; it prints the slope. `slope_table_stride` SHALL write `slopes.txt`: per ground band, the land share and the slope percentiles of land and river cells.

Verify: A
Status: active
Source: opus-planner (2026-10-25), look review 1 second site, TEST-050, ADR 0086

#### Scenario: The slope table
- **WHEN** the northern half of the ground is a plateau of 600 m and the southern half is sea
- **THEN** all the land is in the band of 600 m with no slope, and the same table comes out every time

### Requirement: TEST-054 The envelope scene runs the horizon jobs
The envelope scene (TEST-047) SHALL run the horizon jobs from the base terrain when its world has a store (ADR 0086: no stage runs on top of the base). The jobs are driven every frame from the plan's tiles and every flight starts with no horizon map resident. A world without a store SHALL keep the tile-only scene.

Verify: A
Status: active
Source: M8 plan, TEST-047, STRM-064, ADR 0086

#### Scenario: The stage of a flight
- **WHEN** the envelope scene is set up with a store and with an in-memory bake
- **THEN** the first runs the horizon jobs from the base terrain, and the second has none

#### Scenario: A frame waits for the horizon jobs
- **WHEN** a frame has a horizon job in flight, and when it has none
- **THEN** the frame is busy in the first case and not in the second, and the settle before a flight waits for a frame that is not busy

### Requirement: TEST-055 The envelope log gives what the horizon jobs did
The log of the envelope scene (TEST-047) SHALL say `"chunk_stage": false` (the stage is removed, ADR 0086; `accept M8` reads the field) and, for each trial, give the horizon maps landed, the horizon jobs in flight at the end and the counters of the horizon step (TEST-058).

Verify: A
Status: active
Source: M8 exit criterion 7 (owner, 2026-10-23, D4), TEST-054, planner decision 2026-10-26, ADR 0086

#### Scenario: The log
- **WHEN** the scene's log is written for a flight with the horizon jobs and for one without them
- **THEN** the first holds the per-trial facts and `"chunk_stage": false`, and the second says `stage: null`

### Requirement: TEST-057 The envelope scene flies a steady curve beside the cold one
With the horizon jobs the envelope scene (TEST-047) SHALL search each altitude twice: the cold trial of TEST-054 (the first visit after a stop) and a steady-flight trial that flies a run-in at the speed under test before its measured stretch, with the horizon jobs running. The stretch SHALL be `--steady-window-s` long (60 s by default) over ground the run-in did not cover, and the bound SHALL be judged over every 1 s window of the whole stretch. The log SHALL give both curves, the run-in and the stretch.

Verify: A, C
Status: active
Source: opus-planner (2026-10-27, m8-chunk-lead: the cold trial measures the start-up), owner (2026-10-27, #790: the floor applies to steady flight), TEST-047, TEST-054, ADR 0086

Detail: The run-in is 12 s and is not judged. A stretch of 12 s is the quick trial. The steady curve is not part of the smoke run beyond one short trial per altitude. The owner decides the floor applies to the steady curve.

#### Scenario: Steady and cold
- **WHEN** the scene runs with the horizon jobs
- **THEN** the log holds the cold curve and the steady curve with its run-in and stretch

### Requirement: TEST-058 Every frame loop runs the same horizon step and an enabled feature must act
The viewer and every perf scene that drives the horizon jobs SHALL run the per-frame step through one function (`horizonstep::frame_step`), and each scene SHALL report the counters of its enabled features (horizon maps baked and landed, plan-cache announcements). A scene SHALL fail, naming the feature and the counter table, when a feature it has enabled counted 0 where the scene expects it to act.

Verify: A, C
Status: active
Source: owner (2026-10-27: one frame loop for the viewer and the scenes), TEST-047, ADR 0086

Detail: A scene MAY turn the `horizon` feature off and says so in its log; an off feature is not checked. Which counters a scene expects is a table in this requirement's design: flights expect horizon bakes; the edit scenes expect plan-cache announcements; a settling loop that is not a frame runs the step with the horizon on or off by call.

Per-scene table (the counters each scene checks; a scene with the feature off checks nothing for it and logs `off`):

| Scene | Horizon step ran | Plan-cache announcements | Where logged |
|---|---|---|---|
| envelope flights (not smoke) | > 0 | not checked | `perf/logs/envelope.json`, per trial `stage.counters` |
| edit latency | > 0 | > 0 | report line per altitude |
| stills settling loop | on | not checked | not logged |
| viewer window (`editor --smoke`) | reported, not judged | not checked | the smoke summary, `horizon step:` |

#### Scenario: A feature that never acted
- **WHEN** a scene enabled the horizon step and its counters show 0 horizon frames, and again with the feature turned off
- **THEN** the first fails the check naming the horizon and the counter table, and the second is not checked and logs `off`

### Requirement: TEST-060 Milestone M8 acceptance
`cargo xtask accept M8` SHALL run the automated steps of `accept M5`, the discrete-GPU tier C run and `gate --small` (TEST-063), and SHALL judge M8's criteria 4 to 7 only from the logs of a valid window, never from a measurement of its own. A missing, smoke, other-scene or overridden log SHALL be MISSING, not a pass; a failed row fails the command, otherwise a MISSING row makes it incomplete. Criterion 3 (`cargo xtask gate` on the real store) SHALL be listed as a manual item.

Verify: A
Status: active
Source: opus-planner (2026-10-28), TEST-026, GEN-042, REND-044, TEST-042, TEST-047, TEST-061 to TEST-063, owner fallback 2026-10-28, owner decision 2026-10-29 (criterion 6)

Detail: The logs in `perf/logs/` or `--logs DIR`: `coupled-make.json` (at most 600 s from the 16384 bake), `shadow-cost.json` (every pose at most 1.5 ms by the compiled-out draws), `edit-latency.md` (criterion 6, amended by the owner 2026-10-29: no row over in the M6 table headed `verdict`, the drawn tiles within budget; the horizon tables and the chunk table `verdict (10 s, drawn tiles)` are not judged) and `envelope.json` (steady speed at 300 m at least 200 m/s; its `chunk_stage` SHALL be false, its `horizon` true and its `source` the production store, not an in-memory bake: otherwise, or when a field is absent, the row is MISSING).

#### Scenario: Logs against the budgets
- **WHEN** the four logs are within their budgets, then one is over, then they are missing, smoke or of another scene
- **THEN** the rows pass, the over row fails and names its number, and the others are MISSING; the outcome is pass, fail and incomplete, and a failure wins over a missing log

#### Scenario: The edit log's tables
- **WHEN** the chunk table has an over row, the horizon table is absent, then present with an over row
- **THEN** criterion 6 passes in all three cases while the M6 table is within budget, and the horizon rows are not judged; an over row of the M6 table FAILS and a log without the M6 table is MISSING

### Requirement: TEST-061 The no-degradation gate counters and limits
The window SHALL, when `PLANET_GATE` is set, count the main-thread time of every frame, the tiles the plan holds back (ADR 0074), the horizon maps baked, the bake blocks the main thread decodes itself (VIEW-061) and the panics caught, and the gate SHALL fail the run on a frame over 100 ms, a held-back tile with no edit in reach, a decoded block, no horizon map over a lit run with the horizon jobs, a caught panic, or a step between levels over the bound of M8 exit criterion 3. A failure SHALL name the counter, the frame, the phase or the tile IDs.

Verify: A, C
Status: active
Source: owner (2026-10-28), owner test 2026-10-27 findings 7, 11 and 16, ADR 0074, TEST-058, VIEW-061

Detail: A frame's time is its phases without the waits for the GPU, and the phase of the longest one is named. Held-back tiles are listed with their IDs and whether an edit is in reach; those under an edit are reported and not failed. The first 20 frames are not judged. On the software adapter (`PLANET_GATE_SOFTWARE`, the CI run) frame time, decoded blocks and horizon maps are reported and not judged, because its rendering shares the CPU with the main thread; held-back tiles and panics are always judged. The step between levels is measured by `cargo xtask gate` (the field-side `base_steps_report`, levels 12 to 16), not by the window.

#### Scenario: A held-back tile away from an edit
- **WHEN** the counters record a frame whose plan holds back 3 tiles and no edit reaches them
- **THEN** the verdict fails naming the 3 tile IDs, and the frame

#### Scenario: A held-back tile under an edit
- **WHEN** the counters record held-back tiles all within the reach of an edit
- **THEN** the verdict passes and the report lists the tiles as flagged

#### Scenario: A slow frame
- **WHEN** a frame takes 140 ms of main-thread time in the phase "chunk frame"
- **THEN** the verdict fails naming the frame, 140 ms and the phase

#### Scenario: A block decoded by the main thread
- **WHEN** the main thread decodes a bake block in the phase "plan and residency (begin_frame)" of frame 31
- **THEN** the verdict fails naming the count, frame 31 and the phase

### Requirement: TEST-062 The gate runs the real window path
`cargo xtask gate` SHALL run the editor window path over `C:/DEV/SeriousPlanetData/global16384` (opened read-only, outputs under `target/gate/`), script one large edit (a 400 m hill), and replay the camera paths of the owner test (`frame-*-path.txt`) over the capture sites, reporting the counters of TEST-061 per site. `cargo xtask gate --small` SHALL run the same counters and verdict on a generated 32-cell world with its coupled run and coarse horizon on the software adapter. Neither SHALL run a perf measurement.

Verify: C
Status: active
Source: owner (2026-10-28), TEST-061

#### Scenario: The small world in CI
- **WHEN** `cargo xtask gate --small` runs on the software adapter
- **THEN** it prints the counter table and exits non-zero exactly when the verdict of TEST-061 fails

### Requirement: TEST-063 The gate is part of the pre-push run and known failures are quarantined
`cargo xtask prepush` SHALL run `gate --small` when the diff against `origin/main` touches `generators`, `streaming`, `render`, `editor`, `frame`, `app` or `cache` (the shaders are under `render`). A check that fails on main at the gate's landing SHALL be listed in a known-failures table of the gate with a Tracked entry in `docs/status.md`; the run reports it as known and fails on any other failure; no limit changes.

Verify: A
Status: active
Source: owner (2026-10-28), CLAUDE.md prepush rule

#### Scenario: Paths that trigger the gate
- **WHEN** the changed paths include `crates/streaming/src/chunks.rs`
- **THEN** the pre-push run includes the small gate; for `docs/status.md` alone it does not

### Requirement: TEST-064 The gate runs on the base terrain
`cargo xtask gate` SHALL run the sites of TEST-062 over the base terrain and SHALL measure the step between levels on the base field: the tiles under one river's tile at levels 12 to 16 are generated and each vertex they share with their parent is compared with the parent's height, p99 and maximum in metres, with the bound 0.25 m (`base_steps_report`). The row names the figures ("measured on the base field"). The stage-on run (`gate --chunks`) no longer exists (ADR 0086). `gate --small` SHALL run the small world once.

Verify: C
Status: active
Source: opus-planner (2026-10-28), owner fallback 2026-10-28, TEST-061, TEST-062, ADR 0086

#### Scenario: Base terrain
- **WHEN** the window runs over a store with a coupled run
- **THEN** no chunk job is computed and the gate line names the horizon jobs and no chunk jobs; the levels row says it was measured on the base field

### Requirement: TEST-065 The gate reports the horizon re-bake after its edit; the edit-latency scene tabulates it
The gate SHALL fail a lit run with the horizon jobs on when no horizon map was baked. It SHALL report, and not judge, the time from the scripted edit to the first landing of a map the edit touched, or that none landed (owner decision 2026-10-29: the horizon-map shadows are redone after SPIKE-56, M8 criterion 6 is decided by the drawn tiles). The edit-latency scene SHALL print a table headed `edit to map ms`, one row per touched map, with no verdict column.

Verify: A
Status: active
Source: opus-planner M8-F step 2, TEST-061, owner decision 2026-10-29

Detail: A map is on screen with its landing plus the frames of its upload; the window puts one landed map on the GPU per frame (`HorizonRig::decide`), so within one frame of landing when it is the only one pending. The window gate logs the time and frame at which the first re-baked map is drawn after its edit. A touched map is one whose edit word changed at the edit. Window 28 for reference: 131 of 269 maps over 10 s while every drawn-tile case was within budget.

#### Scenario: A slow re-bake
- **WHEN** the first map landing after the edit comes 11 s after it, or none comes
- **THEN** the gate passes and its report line names the time or that none landed

#### Scenario: No map baked
- **WHEN** a lit run with the horizon jobs on baked no horizon map
- **THEN** the gate fails naming the horizon maps

### Requirement: TEST-066 The edit-latency horizon rows are measured on a quiet horizon
The edit-latency scene, with the horizon jobs, SHALL:
1. make each edit of the table `edit to map ms` only after the horizon jobs have had no bake in flight and no start for at least 1.5 s;
2. wait for the same quiet after taking the edit back;
3. run the first case of each altitude once more, right after the view settled, into a table without a verdict column.

Verify: A
Status: active
Source: opus-planner (2026-10-29), TEST-065, window 27 per-bake log, owner decision 2026-10-29

Detail: A bake in flight when an edit lands is dropped and started again (STRM-060). The quiet window is longer than the jobs' settle window (`HorizonConfig::default().settle_ms`, 1 s); a unit test pins that. Neither horizon table is judged (TEST-065); a budget for an edit during a wave needs an owner decision. The bake diagnosis block of an edit names the bakes already running when it landed and the seconds waited for quiet. `accept M8` reads only the M6 table (TEST-060). With a chunk stage the wait is not made.

#### Scenario: The wave rows
- **WHEN** the scene ran with the horizon jobs and an informational wave run exists
- **THEN** the wave table has a row per touched map with its edit-to-map time and no `verdict` column

#### Scenario: Quiet
- **WHEN** a bake is in flight or a start happens, then neither for 1.5 s
- **THEN** the wait goes on, then ends

### Requirement: TEST-067 No point is drawn coarser than the frame before while the camera nears it, through the managed loop
Over a scripted slow approach run through the managed loop with its streamer and residency manager on manual spawners, no ground point that stays in the probe cap and nears the camera by more than 1 m SHALL be drawn at a coarser level than in the frame before. The approach SHALL be run twice: with tiles streamed 2 a frame, and under a tight pool that evicts. Each run SHALL prove it exercises the case: more than 20 frames that draw the cover or a stale plan instead of the exact plan, and at least one eviction.

Verify: A
Status: active
Source: owner live test 2026-10-19/20 (P1-4, P2-8), opus-planner (2026-10-29), STRM-016, LOD-007, TEST-018

Detail: 2000 probe directions within 0.45 rad of the dive direction; the drawn level of a probe is the level of the drawn node whose tile contains it. The camera descends from 3000 km, 2 % per frame, turns 0.3 degrees per frame and looks 1.2 rad down. A failure names the frame, the probe, both levels and the tile. `cover.rs` holds the same rule over a hand-built lagging plan and residency (TEST-018).

#### Scenario: Slow streaming
- **WHEN** the camera dives over tiles that finish 2 a frame
- **THEN** no probe that neared the camera is drawn coarser than in the frame before, and more than 20 frames did not draw the exact plan

#### Scenario: Eviction
- **WHEN** the pool is tight enough to evict while the camera dives
- **THEN** no probe that neared the camera is drawn coarser than in the frame before, and at least one tile was evicted

### Requirement: TEST-068 A still camera draws the same pixels frame after frame once streaming has settled
With the camera still and the streaming settled (the edit-latency scene's settle), 6 consecutive frames of the same request on the software adapter SHALL be pixel-identical (`Tolerance::Exact`) in the level, relief and normals debug views. A change SHALL fail the test naming the changed pixels, their box and the drawn tiles that differ between the two frames, and SHALL write both frames and the diff image to `target/review/still-flicker/`. Each run SHALL prove it can falsify: more than one colour in the picture and more than 8 drawn tiles.

Verify: C
Status: active
Source: owner live test 2026-10-22 (orbit flicker and dark-pixel flicker, not reproduced), opus-planner (2026-10-29), STRM-016

Detail: the lit path (atmosphere, water glint, exposure, the hover overlay) is not drawn by these views; the lit path is TEST-069. The scene is the first view of the edit-latency scene at 200 m over a small memory bake; the software adapter is deterministic, so no tolerance is allowed.

#### Scenario: A still camera
- **WHEN** the scene is settled and 6 frames of the same request are drawn and read back in each of the three views
- **THEN** every pair of consecutive frames has zero differing pixels

#### Scenario: A changing frame
- **WHEN** two consecutive frames differ
- **THEN** the failure names the differing pixels, their box and the differing tiles, and the two frames and the diff image are written under `target/review/still-flicker/`

### Requirement: TEST-069 The lit path draws the same pixels frame after frame for a still camera
On the software adapter, 6 consecutive frames of the coast view at 2 km on the lit path (atmosphere, water, adaptive exposure), drawn from one plan at one water time with the exposure at its target, SHALL be pixel-identical (`Tolerance::Exact`) in three cases: the plain view, the sun ahead of the camera, and the terrain debug overlay on the tiles. A change SHALL fail the test naming the changed pixels, their box and the tiles, and SHALL write the frames and the diff image to `target/review/still-flicker/`.

Verify: C
Status: active
Source: owner live test 2026-10-22 (orbit and dark-pixel flicker, not reproduced) and the glint report, opus-planner (2026-10-29), TEST-068, VIEW-014, ATMO-017

Detail: The world is the in-memory bake with a sea. The exposure is read back, not assumed: a case whose exposure is not at its target after 60 one-second steps fails. A case starts from the exposure the case before left, so it has to adapt and stop on its own. The look's own sun is below the horizon at this coast (night: the lit target is all zeros and the picture black), so every case sets a sun above it: from the side at 35 degrees, or ahead of the camera at 17 degrees for the glint. Each case proves it can falsify: plan nodes that carry water, more than 4 drawn tiles, more than 16 colours in the picture, light in more than half of the lit target, and a sun-ahead picture that differs from the plain one; the first frame of each case is kept in `target/review/still-flicker/`. The tile format is the compact one, the only format (the Tracked WARP device removal with compact plus atmosphere did not show in these frames); the adapter is WARP on Windows and lavapipe on Linux. The meshes are all resident: streaming stability is TEST-068. The renderer has no 3D hover highlight; the editor's hover is a UI composite after tonemap and is not covered. Water time is held; the live window's water moves with the wall clock and is not still by design.

#### Scenario: A still lit camera
- **WHEN** the exposure has reached its target and 6 frames of the same plan are drawn and read back in each of the three cases
- **THEN** every pair of consecutive frames has zero differing pixels

#### Scenario: An exposure that does not settle
- **WHEN** the exposure is not at its target after 60 one-second steps
- **THEN** the case fails naming the adapted and the target EV100

### Requirement: TEST-070 The lit path over streamed tiles draws the same pixels for a still camera and after a small turn and back
On the software adapter, the coast view at 2 km of the lit scenes drawn by the streaming loop (tiles arriving over frames) SHALL give, once the loop is exact and idle and the exposure is at its target at a held water time, 6 consecutive frames that are pixel-identical (`Tolerance::Exact`). After the camera turns 2 degrees about its up axis and back, with the loop settled and the exposure at its target again, the frame SHALL equal the frame before the turn. A change SHALL fail the test naming the changed pixels, their box and the drawn tiles that differ, and SHALL write the frames and the diff image to `target/review/still-flicker/`.

Verify: C
Status: active
Source: owner live test 2026-10-19/22 (tiles flash while moving, orbit flicker), opus-planner (2026-10-29), TEST-067, TEST-068, TEST-069

Detail: The rig is the streaming scenes' with the lit path (`streamperf::Driver`): the in-memory bake with a sea, the tiles loaded by the streamer, the water plan on each frame. The exposure is read back and steps one second a tick until it is at its target (60 steps at most); the water time is held. The look's own sun is below the horizon at this coast (night, a black picture), so the run sets a sun from the side at 35 degrees. The run proves it can falsify: plan nodes that carry water, more than 4 drawn tiles, more than 16 colours, light in more than half of the lit target, and a turned view that differs from the held one; the first frame is kept in `target/review/still-flicker/`. The tiles listed on a change include a tile that changed level or was dropped. The tile format is the compact one; the adapter is WARP on Windows and lavapipe on Linux. Not covered: the frames during the turn (only settled frames are compared, so a flash that lasts frames while the camera turns is not seen; TEST-067 covers the level choice while moving), the editor's hover composite and wall-clock water.

#### Scenario: A still camera over streamed tiles
- **WHEN** the loop is settled and the exposure is at its target
- **THEN** 6 consecutive frames have zero differing pixels

#### Scenario: A small turn and back
- **WHEN** the camera turns 2 degrees and back and the loop settles again
- **THEN** the frame has zero differing pixels from the frame before the turn

### Requirement: TEST-072 A descent draws no level pop
`planet_frame::popcheck::judge` SHALL take the per-frame trace of fixed probes (level, drawn height, distance to the eye) and the focal length in pixels, and SHALL measure the jump of a probe's drawn height, in pixels, at every level change. The verdict SHALL be FAIL when the p99 is over 0.5 px or the largest over 2 px, NOT EXERCISED when fewer than 10 level changes occurred, PASS otherwise. A failure SHALL name the frame, the probe, both levels and the jump in metres and pixels. A scripted descent over the morph model of `LodParams` (3000 km to 2 m, 2 % a frame) SHALL pass, and the same descent without morphing SHALL fail.

Verify: A
Status: active
Source: opus-planner (2026-10-30), owner test 2026-10-27 (level boundaries), B4-2

Detail: The pixel bounds are proposed from the morph design (LOD-008: a node is fully morphed into its parent where the parent stops splitting) and are not an owner number: the owner's metre condition (step under 0.25 m p99) is the gate's, at its sites. The drawn height of a probe is `(1 - m) * h_own + m * h_parent` with `m = clamp((d - start) / (end - start), 0, 1)` over `LodParams::morph_interval`. A sample with a NaN or infinite height, or a distance that is not positive and finite, FAILS the verdict (it never passes by being skipped); a probe is compared with its last covered frame. A later change feeds the trace from the real plan on the real store.

#### Scenario: Morphing hides the switch
- **WHEN** a descent runs through the morph model
- **THEN** at least 10 level changes occur and the verdict is PASS

#### Scenario: A hard switch
- **WHEN** the same descent draws each level on its own grid without morphing
- **THEN** the verdict is FAIL naming a frame, a probe and the levels

#### Scenario: Nothing exercised
- **WHEN** a trace has fewer than 10 level changes
- **THEN** the verdict is NOT EXERCISED, never PASS

### Requirement: TEST-071 A bundle of a stored bake replays from the store
A terrain bundle that records a bake of more than 1024 cells per face edge SHALL replay with `--store DIR` (opened read-only) and be refused without it, naming the recorded size and `--store DIR`; the recorded definition hash, field id and radius are checked (TEST-008). A bundle SHALL record its build's commit (`commit <sha>`, `+dirty` for a dirty tree; optional on read). A version mismatch SHALL name that commit and `--at-commit`, or how to find the build. `cargo xtask repro <bundle> --at-commit` SHALL replay in a worktree of the commit under `target/repro-worktree/`, handing the build the bundle without the line, and SHALL refuse a bundle without a commit or of a dirty tree, saying how to go on.

Verify: A
Status: active
Source: opus-planner (2026-10-30, B5; 2026-11-01, SPIKE-84 fix 5), CON-19, TEST-008

#### Scenario: A bake beyond the memory limit
- **WHEN** a bundle records a bake of 4096 cells and is replayed without a store
- **THEN** the replay is refused naming 4096 cells and `--store DIR`, before any replanning

#### Scenario: From the store
- **WHEN** a bundle of a small bake is replayed with the stored bake of the same size and again with the bake made in memory
- **THEN** both worlds give the same heights bit for bit, and a directory that is no store is refused naming it

#### Scenario: The recorded commit
- **WHEN** a bundle is written with a commit, read back, and then written and read without one
- **THEN** the first reads the same commit, the second reads none, and neither is refused for the line

#### Scenario: Replay at the commit
- **WHEN** `repro --at-commit` is given a bundle with a commit, and then one without
- **THEN** the first is replayed in the worktree of that commit, and the second is refused naming the file, the versions to look for and `git log -S`

### Requirement: TEST-046 The coarse share of a frame
`planet_frame::scenes::detail_lag` SHALL also give the coarse share of a frame: the share of the screen, weighted by the projected pixels of the nodes of the fresh selection ([`node_weight`]), whose node is drawn from a tile coarser than the selection wanted or is not covered at all. A node drawn at its own level, or covered by finer tiles, counts 0; a node drawn from an ancestor or uncovered counts its whole weight. The share is a number in `[0, 1]` (0 for a selection without weight) and a pure function of the fresh plan and the drawn set.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-V), M8 exit criterion 7

#### Scenario: The share
- **WHEN** a fresh plan of nodes with known weights is judged against drawn sets that draw every node, one node from its parent, finer tiles under one node, and nothing
- **THEN** the shares are 0, the weight of that node over the total, 0, and 1

### Requirement: TEST-047 The speed-envelope scene
`planet test-render --scene envelope` (`cargo xtask perf envelope`) SHALL, for each altitude of the table below, fly level over ground that is not in the cache at a constant speed along a meridian, 8 degrees below the horizon, and find the highest speed whose worst window of 1 s of frames has a coarse share (TEST-046) of at most the bound. It SHALL search the speed as the table states, write the log named below, and judge the coarse share. The scene runs the readiness gate and the reference-adapter check (ADR 0020), and is never run by an agent without the architect's window.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-V), M8 exit criterion 7 (owner, 2026-10-23, D4)

Detail:

| Item | Value |
|---|---|
| Altitudes | 30 m, 100 m, 300 m, 1 km |
| Start place | one of its own per trial, an empty tile cache |
| Bound | default 1 % (`--share-bound`) |
| Search | start at 10 m/s; double while a trial passes, up to 3,000 m/s; then halve the gap between the highest passing and the lowest failing speed four times; a trial that fails at the first speed reports no speed |
| Log | `perf/logs/envelope.json` (or `--out`): per altitude the highest speed, the worst window's share at it, the trials (speed and share), whether the cap was reached, the bound, the window, the frame step, the source and the adapter; a one-line summary per altitude on the output |
| Log fields | `coarse_share` (pixel-weighted) and its weighting in words |
| `--smoke` | one short trial per altitude on the software adapter; measures nothing |

#### Scenario: The search
- **WHEN** the search runs against a fake trial that passes below a limit speed and fails above it, against one that never fails, and against one that fails at the first speed
- **THEN** it returns a speed within one bisection step below the limit, the cap with the capped flag, and no speed, with the trials listed in the order they ran

#### Scenario: The worst window
- **WHEN** the shares of a series of frames are judged over windows of 1 s, with a spike shorter than the window, a spike of the window's length, and a series shorter than the window
- **THEN** the worst window's mean is the spike spread over the window, the spike's own value, and the mean of the whole series

#### Scenario: The flight and the log
- **WHEN** the cameras of a flight are built at an altitude and a speed from two start places
- **THEN** consecutive cameras are the speed times the frame step apart along the surface, each stands the altitude above the field, the two flights share no place, and the log text holds every altitude with its speed, share, trials and the bound

#### Scenario: The judged share
- **WHEN** the measure of a flight is made from per-frame coarse shares, with a missing value among them, and the log is written
- **THEN** the judged share is the worst window of the coarse share (NaN when a value is missing), and the log names the pixel weighting and holds no chunk share

#### Scenario: The scene on the software adapter
- **WHEN** the scene runs with `--smoke` over an in-memory bake
- **THEN** it ends without error, writes the log with four altitudes, and says it is not a measurement

### Requirement: TEST-078 The GLO-30 reader
`planet_testkit::glo30` SHALL read a Copernicus GLO-30 COG GeoTIFF tile: the TIFF tags, deflate (through `miniz_oxide`) with the floating-point predictor, tiles or strips, the georeference (origin and pixel scale) and the no-data value, into an f32 raster with marked no-data cells. It SHALL refuse a tile with any other compression, predictor or sample format, naming the tag. `planet-testkit` stays a dev-dependency.

Verify: A
Status: active
Source: SPIKE-55 (reader in Python, outside the repo), SPIKE-57, GLO-30 licence notes, ADR 0009

#### Scenario: Round trip
- **WHEN** a test writes a small TIFF with deflate and predictor 3 in two tiles and reads it back
- **THEN** the floats, the georeference and the no-data cells equal the input, and a tile with LZW compression is refused naming the compression tag

#### Scenario: A real tile
- **WHEN** `PLANET_GLO30_DIR` names the sample tiles and N47E011 is read
- **THEN** the p50 slope of the whole tile (central differences at the true metric spacing) lies within 0.5 degrees of SPIKE-55's 19.3, which checks the decoder; without the variable the check is NOT RUN, never a pass

### Requirement: TEST-079 The terrain scorecard run
The scorecard run SHALL compute, for each landform of the sites file, the seven descriptors (GEN-089 to GEN-092) on three rasters: the real tile's central 0.5-degree square and the generator's two matched sites (`world.field()` of the store), each 1,853 x 1,853 cells at 30 m on an east-north grid. Per site and descriptor it SHALL give a distance to the tile: Wasserstein-1 over percentiles p1 to p99 divided by the real p5-to-p95 range for continuous descriptors, L1 between class histograms for geomorphons, and the generator-to-real ratio for drainage density.

Verify: A
Status: active
Source: SPIKE-57 (seven descriptors, about 1 minute), SPIKE-55 (sites, 30 m windows), ADR 0009

#### Scenario: Distances
- **WHEN** two identical percentile sets and two sets shifted by a quarter of the real p5-to-p95 range are compared, and two class histograms with disjoint support
- **THEN** the distances are 0, 0.25 and 2

#### Scenario: SPIKE-55 reproduced
- **WHEN** the ignored test `the_scorecard_reproduces_spike_55` runs over the store (`cargo test -p planet --release --test it the_scorecard_reproduces_spike_55 -- --ignored --nocapture`)
- **THEN** each generator site's slope and 1 km and 5 km relief p50 and p99 lie within 2 % of SPIKE-55's generator rows (`crates/app/data/spike55-generator-rows.toml`); the real rows are re-stated on the central 0.5-degree square (N47E011 slope p50 is 23.7, not the whole tile's 19.3), not compared; without the store the check is NOT RUN, never a pass; it is run by hand (by the lane that changes the scorecard or the generator rows, or the owner), not by a tier, `gate` or `accept`

### Requirement: TEST-080 The scorecard report reads on a phone
The run SHALL write `report.md` and `report.json` under `target/review/terrain-score/<date>/`. `report.md` begins with the Copernicus WorldDEM-30 notice for derived data and the no-liability sentence (`LICENCE-NOTES.md` of the tiles), then the run's inputs (date, commit, store, tiles, sites file), then one section per landform holding one table per generator site (at most four columns: descriptor, real p50, generator p50, distance) and, under each table, one line naming that site's three descriptors with the largest distance. `report.json` holds every percentile, histogram and distance with the run's inputs and the wall time per phase.

Verify: A
Status: active
Source: SPIKE-57, GLO-30 licence (Art. 6), owner (2026-10-28: honour the licence for derived data)

#### Scenario: Notice and width
- **WHEN** a report is written from a synthetic run result
- **THEN** the notice follows the title, the inputs follow it, every landform has one table per site with at most four columns, and a line naming three descriptors follows each table

### Requirement: TEST-077 The preview pair comparison
`planet_testkit::pair::compare_pair` SHALL take the stale frame, the preview frame and the exact frame of one pose and a grey threshold, and SHALL report the pixels the stale frame has more than the threshold from the exact frame, the pixels the preview frame has, the mean and largest channel difference of the preview and the bounding box of its differing pixels. The verdict SHALL be Within when the preview leaves at most a twentieth of the changed pixels, Over otherwise, and TooSmall, never a pass, when the edit changes 50 pixels or fewer. Frames of different sizes SHALL be refused.

Verify: A
Status: active
Source: opus-planner (2026-10-30), REND-033, B4-4

Detail: The bound and the 50 pixels are those of `gpu_preview.rs`. A difference is the largest of the three colour channel differences of a pixel. `first_over` gives the first view of a list, in the order given, whose pair is Over; the pair scene (TEST-076) draws the normals, relief and lit views to name the cause.

#### Scenario: At the bound
- **WHEN** an edit changes 400 pixels and the preview leaves 20, then 21
- **THEN** the verdict is Within, then Over

#### Scenario: Nothing to judge
- **WHEN** the edit changes 49 pixels
- **THEN** the verdict is TooSmall

### Requirement: TEST-076 The edit pair
`planet::editperf::pair_frames` SHALL draw, per debug view, the stale frame of an edit case at an altitude, the first frame after the edit as the editor makes it (the definition swapped, the edited tiles named, the REND-033 preview set), the exact frame once the refresh has settled, and a control frame after the edit is taken back, which SHALL equal the stale frame bit for bit. Each pair SHALL be judged by TEST-077 and its verdict reported, not asserted. The tier-C test over the smoke world SHALL assert the control and that the edit is seen in at least one view.

Verify: C
Status: active
Source: opus-planner (2026-10-30), owner test 2 (drag against rest), REND-033, REND-045, B4-4

Detail: The pair is a measurement of the preview, not a gate: a pair over the bound is a finding with its pictures in `target/review/edit-pair/`. The real-store scene with the lit frame, the horizon off and on and `pair.md` extends this requirement.

#### Scenario: A trustworthy pair
- **WHEN** a 50 m hill is edited at 200 m on the smoke world
- **THEN** the control equals the stale frame in every view and the edit changes more than 50 pixels in at least one

#### Scenario: A verdict over the bound
- **WHEN** the preview leaves more than a twentieth of the changed pixels in a view
- **THEN** the test still passes and the verdict is printed

#### Scenario: The pair over a real store (by hand)
- **WHEN** the ignored tests `gpu_edit_pair::the_pair_over_a_real_store` (the discrete GPU, `PLANET_ADAPTER=hardware`, and an unlocked desktop) and `…the_plan_over_a_real_store_is_reported_per_parameter_set` (CPU only) run with `PLANET_PAIR_STORE` naming a store
- **THEN** each case's pair and plan are printed, with the pictures in `target/review/edit-pair/`; this is run by hand for the owner's drag report, not by a tier, `gate` or `accept`, and the owner checks the pictures

### Requirement: TEST-075 The definition hash and the production store survive the removal
A world definition SHALL hash to the value it had before ADR 0086's removal: without items, with an item and the default `Under` setting, and with the layer set `OnTop`. The `chunk_stage` setting SHALL stay parseable and hashed, so a store built before the removal opens without a rebuild. The production store (`C:/DEV/SeriousPlanetData/global16384`) SHALL open with the current build, read only: `cargo xtask gate` runs the ignored `the_real_store_opens_without_a_rebuild` and prints MATCH, NOT RUN (the store is absent; the gate is then incomplete, exit code 3, never a pass) or a failure.

Verify: A
Status: active
Source: opus-planner (2026-10-31), ADR 0086 decision 3, GEN-039, WDEF-018

Detail: The expected values were computed on main before the generator cut; the test pins them as literals. The store records no whole-definition hash: a record is found by the keys its definition derives, so the check opens the store as the viewer does (the packs load without a problem, the bake, ocean channel, wet floor and water summary open) and loads the stored coupled run by its key; it writes nothing.

#### Scenario: The pinned hashes
- **WHEN** the three definitions are built and hashed
- **THEN** each equals its pinned value and `CHAIN_ORDER_ERA` is 2

#### Scenario: The production store
- **WHEN** the default world (seed 1, Earth radius) is opened over the store of 16384 cells and its coupled run is loaded by key
- **THEN** both succeed with no rebuild, or the check says NOT RUN when the store is absent and the gate exits as incomplete

### Requirement: TEST-074 The owner package says what ran
`cargo xtask package` SHALL run the `capture stills` of the default look of each look-review site and `capture flights` into `target/review/owner-package/<date>/` and SHALL write `package.md` there with one row per item: PASS, FAIL or NOT RUN, with its reason, and its files. An item with no store SHALL be NOT RUN, a failed command FAIL with its message, a command that wrote no file FAIL. A failed item SHALL NOT stop the others, and the command SHALL fail when an item failed.

Verify: A
Status: active
Source: opus-planner (2026-10-30), B4-5

Detail: The command is a tool, never a measurement. `package.md` ends with the counts and says a NOT RUN item is not a pass. `--dry-run` prints the steps without running them. The directory is sent to the owner by the planner; the command has no upload.

#### Scenario: No store
- **WHEN** no `--store` is given
- **THEN** every item is NOT RUN, none is PASS, and no capture command runs

#### Scenario: A failed step
- **WHEN** one capture command fails
- **THEN** its row is FAIL with its message, the other steps run, and the command fails

### Requirement: TEST-073 Real-GPU window checks are NOT RUN on a locked desktop
While the Windows session is locked (the lock screen process `LogonUI.exe` is running), a real-GPU window check (the `gpu_window` tests on the hardware adapter, `editor --smoke` on the discrete GPU, `cargo xtask gate` on the real store) SHALL print a `NOT RUN` line with the reason and the time, leave a marker, and return, never a pass. A failure of such a check with the desktop locked by the end of the run SHALL be a NOT RUN with the times. `cargo xtask` SHALL count the NOT RUN checks of a run, and `accept` SHALL mark a step with any INCOMPLETE and fail. The software adapter, headless scenes and CI are not affected.

Verify: A
Status: active
Source: owner (2026-10-30), explorer's measurement of the locked-session stalls, CLAUDE.md

#### Scenario: Locked at the start
- **WHEN** the detector says the desktop is locked and a hardware check is guarded
- **THEN** the check does not run, a NOT RUN line with the reason and a marker are written, and the software adapter runs the check as usual

#### Scenario: Locked mid-run
- **WHEN** the desktop is unlocked at the start, the check fails and the desktop is locked at the end
- **THEN** the result is a NOT RUN naming when the run started and ended, and a failure with the desktop unlocked stays a failure

#### Scenario: Cut off by the timeout
- **WHEN** a hardware window test is still running after 240 s and the desktop has been seen locked meanwhile
- **THEN** a watchdog reports the NOT RUN with the times and ends the process with success before nextest's timeout kills it; a desktop never seen locked leaves the test to its own limit

#### Scenario: Exit code
- **WHEN** `cargo xtask test gpu --real` or `cargo xtask gate` on the real store has NOT RUN checks and nothing failed
- **THEN** it prints the summary and exits with code 3, incomplete and not a pass, while a failure keeps code 1

#### Scenario: Known limits
- **WHEN** a UAC or sign-in prompt shows the lock screen process, or the display is off without the lock screen
- **THEN** the first is a NOT RUN, which errs towards reporting, and the second is not detected and the check fails as before

#### Scenario: Accept
- **WHEN** an acceptance step has NOT RUN checks
- **THEN** its row says INCOMPLETE and not pass, and the acceptance run returns an error

#### Scenario: A step that gave no verdict
- **WHEN** an acceptance step ends `INCOMPLETE:` and left no marker (for example `perf wallclock` refused by the readiness gate, BUILD-003)
- **THEN** the text of its error is the step's NOT RUN line, its row says INCOMPLETE and not pass, and the run returns an error; a step with markers keeps its markers

### Requirement: TEST-085 The gate smokes the real store on the software adapter
`cargo xtask gate` on the real store SHALL also run `editor --smoke --edit --no-vsync --adapter software --store DIR` once and print its PASS or FAIL whether or not the desktop is locked. The run passes when it exits successfully and prints its `[smoke ok]` line. The store SHALL stay read only: the gate compares the store's top-level entries (names, sizes, modification times) before and after the run, and any addition, removal or change SHALL fail it, naming the file. The gate's exit SHALL be the worst of its parts: a failed software smoke exits 1, a passed one beside a locked desktop leaves the hardware part NOT RUN and exits 3 (TEST-073).

Verify: A
Status: active
Source: opus-planner (2026-11-01, SPIKE-84 fix 6), TEST-073, CON-19

#### Scenario: The verdict
- **WHEN** a smoke run exits successfully with a `[smoke ok]` line, then without the line, then with an error status
- **THEN** the first passes and the others fail, naming the last line of stderr

#### Scenario: The store is opened read only
- **WHEN** a run adds, resizes, touches or removes a file of the store, and when it changes none
- **THEN** the first is named by file and fails the gate, and an untouched store passes

#### Scenario: Locked desktop
- **WHEN** the desktop is locked and the software smoke passes
- **THEN** the hardware part is NOT RUN and the gate exits 3, and a failed software smoke exits 1

### Requirement: TEST-090 The streaming smoke's scheduler limit follows the run's frame time
The streaming smoke (TEST-035) SHALL judge the median of the scheduler step against the larger of 0.5 ms and 0.1 of the same run's frame-record median (`record_ms`), and a log without that median SHALL be judged against 0.5 ms; the other checks of TEST-035 (concurrency, jobs, resident slots, pool, upload median) are unchanged. This supersedes the scheduler bound of TEST-035.

Verify: A
Status: active
Source: oracle_stream_smoke failures on #1078, #1072 and #1180 (docs/status.md), planner 2026-11-05, TEST-035

#### Scenario: A loaded runner and a dear scheduler
- **WHEN** the findings are read from logs with a scheduler median of 1.516 ms and a frame of 132.7 ms, of 0.10 ms and 2.5 ms, of 1.0 ms and 2.5 ms, of 14 ms and 132.7 ms, and of exactly 13.27 ms and 132.7 ms, and from a log without a frame median at 0.6 ms
- **THEN** the first, second and fifth give no finding, the third, fourth and last each give one finding naming `scheduler_ms`

### Requirement: TEST-172 The streaming smoke judges concurrency only over a pool that ran
The streaming smoke (TEST-035) SHALL judge `load_running_max` only over a dive whose pool ran its jobs as a pool: the median queue wait of a finished job (`load_wait_us_median`) at most `ahead` times the median run time (`load_run_us_median`), `ahead` from the log's `protocol.gen` (`planet_perf::smoke::concurrency_precondition`). This adds to TEST-035's stop rule: a dive that fails it SHALL be run again until the cap runs out, with twice the frames only while TEST-035's liveness also fails; at the cap the test SHALL fail with the readings, not with a finding. A log without a run, `ahead` or a median SHALL fail it, naming the gap. The other limits of TEST-035 are unchanged; a one-worker pool passes it and is still found.

Verify: A, B
Status: active
Source: oracle_stream_smoke on #1229 (`load_running_max` 1, 2 expected; median queue wait 4.7 s against run times of milliseconds), lead 2026-11-29, TEST-035

#### Scenario: A starved dive and a pool that ran
- **WHEN** the precondition is read from logs with `ahead` 6 and a median wait of 855 us against a run of 902 us, of 5,000 us against 1,000 us, of exactly 6,000 us against 1,000 us, of 6,001 us against 1,000 us, and of 4,700,000 us against 1,100 us
- **THEN** the first three pass, the fourth and the fifth fail naming the wait, the run and the limit, and `ahead` 18 and 2 move the limit with it

#### Scenario: A log that cannot be read
- **WHEN** the precondition is read from text that is not JSON, from a log without a run, without `ahead` and without a median wait
- **THEN** each fails and names what it lacks

### Requirement: TEST-098 The preview's tests run on small planets in tier A
The tier-A tests of the level-1 preview (AUTH-007 to AUTH-010, GEN-157) SHALL run on planets of at most 32 cells a face edge, cite their requirement and need no store and no GPU.

Verify: A
Status: active
Source: Architect order 2026-11-09 (inbox #95), BUILD-003

#### Scenario: The size
- **WHEN** the preview's tests run
- **THEN** none builds a grid over 32 cells a face edge

### Requirement: TEST-099 The latency of level 1 is measured at the H0 grid
`cargo xtask perf preview` SHALL run the `preview_latency` example in release: at the H0 grid (3,072 cells a face edge, 3.26 km) it SHALL time, after a warm run and over three runs, the level-1 preview of a height stamp, of a rainfall region and of both, and report per edit kind the median and maximum seconds, the phases (stamps, route, discharge, overlay), the process peak and the resident bytes, and once the base's build time. `--smoke` SHALL run at 96 cells a face edge and label the table as no measurement. The height-stamp median is the number the briefing's exit list needs; a timing read needs a quiet machine and an authorised perf window.

Verify: D
Review: the perf window's report for the scene, `target/perf-window/<time>/` (the seconds and the peak per edit kind), read by the planner against the briefing's exit list
Status: planned
Source: Architect order 2026-11-09 (inbox #95), A3 11.1 (F6: 7 s)

#### Scenario: The scene
- **WHEN** the scene runs in a perf window
- **THEN** it reports the seconds and the peak per edit kind

### Requirement: TEST-103 The numbers of every stage keep their invariants
The fixture's run SHALL satisfy, on every run of the manifest test: the landmass has land and sea and as many values as cells; the rounds do not raise the sum of the land heights; thermal and the pit spreading keep the height volume (relative change at most 1e-9); the deposition's eroded column equals deposited plus exported (relative error at most 1e-9); H1 has channel cells and segments and at least as many basin cells as basins.

Verify: A
Status: active
Source: Architect order 2026-11-09 (inbox #100), BUILD-047

#### Scenario: The invariants
- **WHEN** the fixture runs
- **THEN** each invariant holds, and a change that breaks one fails the test with the values

### Requirement: TEST-104 Two definitions of one quantity agree
The pit cells of a surface (the land cells whose fill depth reaches H1's pit limit, from the sediment pass's flood and outlets) SHALL equal the cells of H1's basins on the same surface, on the fixture's landmass, on what the rounds left and on what the sediment pass left, and at least one of these surfaces SHALL have pits, so the equality is not 0 = 0.

Verify: A
Status: active
Source: Architect order 2026-11-09 (inbox #100: pit cells = H1 basin cells), BUILD-047

#### Scenario: Pits and basins
- **WHEN** both are computed on the three surfaces
- **THEN** the counts are equal on each, and the landmass has pits

### Requirement: TEST-105 The stage manifest fixture runs K7 on one tile
The stage manifest fixture SHALL run the K7 stage on one tile with the probe on. Its line is named by the tile (`k7-f<face>-t<ti>-<tj>`) and carries the hash of z and `pits_after_pass`. The manifest's up-to-date check covers the line. The fixture's run time stays within the tier it runs in; if one tile does not fit, the change reports the time and comes to the architect.

Verify: A
Status: active
Source: Architect 2026-11-10 (inbox #102), BUILD-047, GEN-161

#### Scenario: The K7 line
- **WHEN** the fixture runs
- **THEN** the manifest has a line `k7-f1-t3-4 | z | ...` with the hash of z and `pits_after_pass`, and a change of the K7 tile's data fails the up-to-date check naming that stage

### Requirement: TEST-108 The lake producer's tests
The lake producer SHALL be tested on small fixtures at tier A: the level in the three cases of A3 section 5.5 (full to the sill, below the sill with the hand-computed level to 1e-9 relative, no inflow), the bounds of the level and the outflow, the lake count and ids, the dropped channel cells with the continuation at the spill cell, the independence of the order of the basins, the phase of the build plan, a gentle shore under the level, an endorheic lake below its sill and a dry lake.

Verify: A
Status: planned
Source: GEN-163, architect 2026-11-10

#### Scenario: Cases
- **WHEN** the tests of `bake_lakes` run
- **THEN** each of the cases above has a test that cites GEN-163 and fails without the producer

### Requirement: TEST-109 The lake water mask's tests
The lake water mask SHALL be tested at tier A on an analytic surface: the valley below the sill and the valley sides dry, another hollow dry, every wet cell under the level and an island above it dry, every partition into tiles equal to the whole grid in any order, one and eight threads equal, the encoding's round trip with its refusals and byte count, and the diagnostic of cut-off wet cells.

Verify: A
Status: planned
Source: GEN-167, architect 2026-11-10

#### Scenario: Cases
- **WHEN** the tests of `bake_water_mask` run
- **THEN** each case above has a test that cites GEN-167 and fails without the mask

### Requirement: TEST-116 G-PROFILE holds along the stored channels at tier A
A tier-A test SHALL show that along every stored channel piece the surface does not rise downstream by more than 0.25 m, in K7's heights and in the stored read `B + L`, with the regional change off and on and across tile borders, on a fixture with `cutoff_binds` 0.
- A deep-fixture test asserts every tile with a rise over 0.25 m reports cutoff cells and the report counts at least every rise.
- Production runs report `cutoff_binds`; a non-zero count goes to the architect.

Verify: A
Status: active
Source: Architect 2026-11-11, A3 12.1 (G-PROFILE)

#### Scenario: Shallow fixture
- **WHEN** the fixture's channels are burnt into a ground that falls with the flow
- **THEN** no step along a stored piece rises over 0.25 m and no cutoff binds in any tile

#### Scenario: Deep fixture
- **WHEN** the trenches are deeper than the carry
- **THEN** each rise over 0.25 m lies in a tile whose final pass reports cutoff cells

### Requirement: TEST-117 The river scene
A tier-C scene SHALL draw a river over the lit terrain at a near pose and check: bank positions move at most 1.5 px per pixel line beyond a straight line; one level coarser changes the wetness of at most 10 % of the river's pixels; the picture is a golden per adapter.
- Flying out, the wet pixels form one connected line, the wet mass falls and the strength never grows; while at least 50 px are wet, no step lowers mass times altitude squared by over half.
- The first river goldens go to the owner's /bless (ADR 0017).
- The report gives the REND-061 boundary difference and a thin river across two levels (not gated).

Verify: C
Status: active
Source: Architect 2026-11-12 (REND-059 part C), REND-059, REND-061, ADR 0017

#### Scenario: Banks and levels
- **WHEN** the near pose is drawn with the river, and again with the finest level one coarser
- **THEN** the bank second difference is at most 1.5 px and at most 10 % of the river's pixels change wetness

### Requirement: TEST-123 The flight over a graph world stays within the reader's cache bound
A flight over a small one-face world baked with a channel graph SHALL plan rivers through the reader at levels 6 to 14 along the longest channel, twice, and the reader's cache SHALL hold at most its byte bound at every step; the flight reports the peak bytes and the decodes.
- An ignored variant flies a stored region named by `PLANET_RIVER_STORE` and reports the peak and the time.

Verify: A
Status: active
Source: Architect 2026-11-12, STRM-085

#### Scenario: The cache peak
- **WHEN** the flight runs twice over the same course
- **THEN** some node carries a river and the cache never exceeds its bound

### Requirement: TEST-125 The region bake test
A tier-A test SHALL bake a fixture region and check that the commit names a graph, the reader gives the channels of the fixture's known H1 segments at their local cells, the L tiles of the land tiles are present, two bakes give the same bytes and one and eight threads give the same bytes, and a region near a face edge is refused.

Verify: A
Status: active
Source: GEN-177

#### Scenario: Determinism
- **WHEN** the fixture region is baked twice and at one and eight threads
- **THEN** every stored record is byte-equal

### Requirement: TEST-110 The burn width tests
The burn SHALL be tested at tier A on a straight line (off and on a cell row), a diagonal and a curved channel at w = 0.5, 1.5, 2 and 3 cells: no gap on the line, no cell raised, the mean burnt width within the tolerance of GEN-168, and at least floor(max(1, w)) burnt cells in every column across a straight line.

Verify: A
Status: active
Source: GEN-168, architect 2026-11-11

#### Scenario: Cases
- **WHEN** the tests of `bake_burn_width` run
- **THEN** each shape and width has an assertion that cites GEN-168

### Requirement: TEST-112 The monotone burn tests
The monotone burn SHALL be tested at tier A on a straight, a diagonal and a curved channel over a surface with holes under the profile: no cell of the line above its upstream neighbour after the burn, no cell raised, and the lowest hole carried down the channel.

Verify: A
Status: active
Source: GEN-169, architect, 2026-11-11

#### Scenario: Cases
- **WHEN** the tests of `bake_burn_width` run
- **THEN** the monotone case fails on the burn without the running minimum and cites GEN-169

### Requirement: TEST-113 The partition and order tests of the profile
The burn and the final pass SHALL be tested at tier A for partition independence: the same channel tree through two overlapping windows (the same halo) gives bit-identical core cells, and the unbounded carry does not (the test has teeth); and for order: channels listed in any order are burnt in the tree order. The whole K7 under two tilings is reported (core cells differing, largest difference), not asserted: its general halo difference is A3's open tile-continuity item.

Verify: A
Status: active
Source: GEN-169, architect, 2026-11-11

#### Scenario: Cases
- **WHEN** the tests of `bake_burn_width` run
- **THEN** the partition and order cases cite GEN-169

### Requirement: TEST-118 The window-cut outlet tests
The outlet kind SHALL be tested at tier A: (a) a closed bowl with a window-cut rim has no floor behind the cut (the breach goes down to the depression) through the round solver and through the region carve, and the same bowl with the rim as a basin rim keeps the floor of GEN-162; (b) a region bounded by the sea has no window-cut outlet and the flag moves no bit on it; (c) the catchment key changes with the outlet kind.

Verify: A
Status: active
Source: GEN-172, architect 2026-11-12

#### Scenario: Cases
- **WHEN** the tests of `bake_round` run
- **THEN** each of (a), (b) and (c) has an assertion that cites GEN-172

### Requirement: TEST-119 The flat-grade tests
The flat grade SHALL be tested at tier A: (a) a square pit has no straight diagonal run over 12 cells where the chessboard flood has one of 29; (b) the grade is `epsilon d / sqrt 2` within 5 % of the distance, never above the chessboard count, every cell drains; (c) to (f) as in the detail.

Verify: A
Status: active
Source: GEN-173, architect 2026-11-12

Detail: The cases are (c) the same bits on a rerun and on a translated window; (d) a flat of diameter exactly at the bound is graded and one cell wider keeps the chessboard grade, and on two tilings (a tile corner inside the flat) the partitioned surface equals the resident one bit for bit; (e) the tests of GEN-159 and GEN-162 assert the exact grade and keep their intent; (f) on a rough low plain (seeded, heights up to 64 epsilon) with a cell planted beside a flat, no graded cell stands above its chessboard level and every cell drains.

#### Scenario: Cases
- **WHEN** the tests of `bake_flats` and `bake_round` run
- **THEN** each of (a) to (f) has an assertion that cites GEN-173

### Requirement: TEST-124 The K7 bed and fixed-channel tests
The K7 channel rules SHALL be tested at tier A: (a) a line across a low coastal plain has no land bed below the sea level and the profile holds; (b) a burned trench in steep terrain keeps its depth through the whole pass, fixed cells are bit-unchanged by thermal, deposition and pit spreading, and the exported volume equals what would have entered them; (c) the cutoff counts include sub-sea cells and the burn's own; (d) the G-PROFILE tests of TEST-116 hold their properties.

Verify: A
Status: active
Source: GEN-176, architect 2026-11-12

#### Scenario: Cases
- **WHEN** the tests of `bake_k7_beds` and the G-PROFILE tests of `l_graph` run
- **THEN** each of (a) to (d) has an assertion that cites GEN-176
- **AND** (a) starts at -4 to +20 m and fails without the floor; (b) fails without the fixed cells, the deposition ledger closes, and pit spreading leaves fixed cells alone and keeps the volume; (c) an unbounded carry reports no burn cutoff and K7 reports both counts; (d) the rise stays under 0.25 m along and across tile borders, no cutoff is over 0.25 m, cutoff_binds is 0 on the shallow fixture, and the non-vacuity is restated (channel steps, tiles with a burned channel, steps across a tile border; the deep fixture holds holes farther upstream than the carry so that a genuine cutoff rise exists and the final pass has work)

### Requirement: TEST-128 Owner-facing review images carry a scale bar and the pose
Every owner-facing review picture written by the review tooling SHALL carry a scale bar (the longest round length of 1, 2 or 5 times a power of ten that fits a quarter of the width, in metres or km) and the pose (altitude, pitch, vertical field of view, metres per pixel at the centre), drawn on the `target/review` copy, never on a golden.
- The metres per pixel are `2 d tan(fov / 2) / height_px` for the distance `d` along the axis to the ground or sea.
- A view whose axis meets no ground has the label and no bar.
- Golden-review's difference sheets carry no pose and are not annotated.
- Notes (`--note`) go above the label.

Verify: A
Status: active
Source: Owner via architect, 2026-11-12 (ADR 0118 point 5)

#### Scenario: A still
- **WHEN** a still or a flight frame is written for the owner
- **THEN** it shows the bar and the label, and the golden of the same view is unchanged

### Requirement: TEST-120 The f32 round surface tests
The f32 round surface SHALL be tested at tier A: (a) the narrowing is the f32 value widened, idempotent, and refuses a height that does not fit; (b) on the near-degenerate fixtures (flats, shallow pits, narrow channels, spill levels, low gradients) the whole-region carve and the round solver on 1, 3 and 8 threads are bit-identical under the flag, leave f32-representable heights, and every land cell drains; (c) the memoised solve under the flag is the fresh solve, and with the flag off the f64 solve; the catchment key changes with the flag; (d) the memoised solve refuses a run without the canonical flood; (e) the layer key changes with the flag; (f) pass 2 and K7 refuse the flag.

Verify: A
Status: active
Source: GEN-166, architect 2026-11-10

#### Scenario: Cases
- **WHEN** the tests of `bake_round_f32`, `bake_rounds` and the layer store run
- **THEN** each of (a) to (e) has an assertion that cites GEN-166

### Requirement: TEST-126 The f32 height storage tests
The f32 storage SHALL be tested at tier A: (a) the f32 and the f64 form of the height trait read the same bits, on slices, vectors and arrays; (b) the flood (plain and canonical), the weighted route, H1, the river pieces and the channel graph give the same bits on f32 and f64 heights; (c) the plan stores the heights f32 between the rounds and the sediment pass under `round_f32` (the allocation marks in order) and not with f64 rounds; (d) the plan equals the steps run by hand on f64 heights.

Verify: A
Status: active
Source: GEN-178, architect 2026-11-10

#### Scenario: Cases
- **WHEN** the tests of `bake_heights` and the phase plan test of `bake_compact` run
- **THEN** each of (a) to (d) has an assertion that cites GEN-166 and GEN-178

### Requirement: TEST-133 The lake mask scene
A tier-C scene SHALL draw the aerial coast's water as a lake with a mask wet everywhere, and with a mask of diagonal stripes 8 cells wide, in the class view, and check: the full mask changes no pixel against the sea; the striped mask's water pixels are a subset of the sea's and between a fifth and four fifths of them; the striped picture is a golden per adapter.
- The first lake mask golden goes to the owner's /bless (ADR 0017); until then it is listed in `tests/goldens/pending.txt`.

Verify: C
Status: planned
Source: Lead 2026-11-13 (E1), REND-065, ADR 0017

#### Scenario: Stripes
- **WHEN** the coast is drawn as a lake with the striped mask
- **THEN** the water ends at the stripes' edges and is a strict part of the sea's

### Requirement: TEST-086 The world preview runs and reports the class shares
A tier-B check SHALL run the preview for seed 1 (at a reduced size) and report the class shares of land under 60 degrees latitude, the shares of land above 2 and 4 km, the highest land and the largest step of the untapered `k` between lattice points and the shape metrics S1 to S7 of SPIKE-91, each beside TEST-082's band or its Earth reference. The report is not judged here (TEST-082 judges with the bake); the check SHALL fail if the shares do not sum to 1 or the report omits a measure.

Verify: B
Status: active
Source: opus-planner (2026-11-01, inbox #37), GEN-103, TEST-082

#### Scenario: Seed 1
- **WHEN** the preview of seed 1 runs
- **THEN** the class shares of land sum to 1, badlands and the sand sea are 0, and the report names every measure with its band

### Requirement: TEST-087 The continents hold the land fraction, mass count, largest share and coastline bands
A tier-B check SHALL score the land mask of seeds 1 to 5 on a 1440 x 720 grid (0.25 degrees; row 0 north, longitude wrapping, 8-connected masses, cell areas by latitude): the land fraction 27 to 31 %, the number of masses of at least 1 Mkm2 (S1) 4 to 7, the largest mass's share of land (S2) 45 to 62 %, and the coastline's box-counting dimension over boxes of 2 to 32 cells (S3) at least 1.18. It SHALL name every seed and measure that is outside its band.

Verify: B
Status: active
Source: SPIKE-91 (gates S1 to S3), SPIKE-92, planner (2026-11-02, inbox #41), GEN-104

#### Scenario: Seeds 1 to 5
- **WHEN** the land masks of seeds 1 to 5 are scored
- **THEN** every measure is inside its band, or the failure names the seed, the measure, its value and the band

### Requirement: TEST-088 The continents hold the compactness, elongation, island and polar bands
A tier-B check SHALL score the same masks for S9 (the area-weighted median over the masses of at least 1 Mkm2 of `4 pi A / P^2`, `P` the contour length at the level 0.5 of the mass's land fraction on a 1 degree grid, by marching squares, east-west steps scaled by the cosine of the latitude), at most 0.20; S10 (the median of `sqrt(l1 / l2)`, the eigenvalues of the area-weighted second moment in the tangent plane at the mass's mean direction), 1.5 to 2.5;

Verify: B
Status: active
Source: SPIKE-92 rounds 2 and 3 (S9 to S11, the polar rule), planner (2026-11-02, inbox #41), GEN-104, GEN-106

Detail: S11 (the masses of 10^4 to 10^6 km2), 35 to 70 islands holding 1.9 to 6 % of the land (SPIKE-92's lower bound of 2 % is relaxed by 0.1 point: seed 4 is 1.99 %); and at most 1 mass of at least 1 Mkm2 centred poleward of 70 degrees.

#### Scenario: Seeds 1 to 5
- **WHEN** the land masks of seeds 1 to 5 are scored
- **THEN** every measure is inside its band, or the failure names the seed, the measure, its value and the band

### Requirement: TEST-082 The default classes and the base elevation match Earth's shares
A tier-B check SHALL evaluate the default source (GEN-094 to GEN-097) of seeds 1 to 5 and report each measure per seed, with the median, against its band. Unless a row says otherwise, it samples at 0.25 degree over land under 60 degrees latitude, area weighted. Earth's values are from ETOPO 2022 (SPIKE-93). The class bands (plains / hills / mountains 45-62 / 15-30 / 20-32 %) are approved (owner, 2026-11-02); the other bands are the planner's, from SPIKE-93 (2026-11-02). They replace the single-seed bands of SPIKE-80.
| Measure | Earth | Band |
|---|---|---|
| Land under 500 m | 58.4 % | 50-65 % |

Verify: B
Status: active
Source: ADR 0089 decisions 3, 5 and 7, ADR 0088/0089 accepted 2026-11-01; SPIKE-69, SPIKE-78, SPIKE-79, SPIKE-80; SPIKE-93 (Earth's bands from ETOPO), planner (2026-11-02, inbox #69 and later); the class bands (plains / hills / mountains 45-62 / 15-30 / 20-32 %) approved by the owner, 2026-11-02

Detail: | Median land elevation | about 410 m | 300-550 m |
| Median elevation of land within about 55 km of the sea | 82 m | under 200 m |
| Land above 1 km / 2 km / 3 km / 4 km | 21.6 / 6.5 / 3.5 / 2.2 % | 17-27 / 5-10 / 2-5 / 1-3 % |
| Highest land | 8.16 km | 7-9 km |
| Relief classes, plains / hills / mountains | 45.7 / 24.6 / 29.7 % (R7 at 1') | 45-62 / 15-30 / 20-32 % |
| Belt land (range of +-50 km at least 1,000 m), 0.25 degree | 17.6 % | 13-23 %; reported, gated with the convergent-only arc round (seed 4 holds 5.4 %, the median 9.7 %) |
| p99 of the step of `k` between 40 km cells | 3.3 | reported, at most 3.5 (realism; SPIKE-93) |
| p99 of the lattice steps of the untapered `k` (the largest step is reported) | p99 3.3 (largest 5.4) | at most 2.0 (GEN-097; gated on every seed) |
- **Gate form:** the median of the five seeds SHALL lie within the band widened by 10 % of its width, and no seed SHALL lie outside the band by more than one band width. Earth is one sample and some worlds are more mountainous than others: the seed spread is a feature and the median carries the realism.
- A point's relief class comes from the class weights; its elevation is the base elevation of GEN-096 before any bake or erosion.
- Until the bake is wired the check reads the base elevation of the default source (the preview, before any bake or erosion) and its result is not the baked field's; with the bake it SHALL read the seed's global bake, and without that bake it SHALL be NOT RUN, never a pass.
- The preview report prints each measure beside its band (TEST-086).

#### Scenario: Seeds 1 to 5
- **WHEN** the check runs on seeds 1 to 5
- **THEN** every gated row passes the gate form, and each seed's value is printed with the median and the band

### Requirement: TEST-083 Steep classes plan without a capped tile
A tier-B check SHALL plan at production parameters (`LodParams::earth_1080p`) over a store with the erosion layer and its pyramid (STRM-066). It SHALL plan at one high-mountain, one mountain and one hill pose of the scorecard sites, each at 200 m and 2 km above the ground. At every pose:
- no tile SHALL be capped (ADR 0074);
- the deepest level SHALL equal today's field's (the layer switch off) at the same pose and altitude;
- the node count SHALL be at most 1.1 times today's.

Verify: B
Status: planned
Source: ADR 0088 point 8, ADR 0089, ADR 0088/0089 accepted 2026-11-01; SPIKE-82 (level 13-15 and 28-85 capped tiles without the pyramid), SPIKE-83 (no capped tile, 5-8 % more nodes with it); M9 criterion 6 (no degradation)

Note: fails on R3a today: held-back tiles (ADR 0074), P3 E3 (lead, 2026-11-14).

Detail: The report SHALL give, per pose, the nodes, the capped tiles and the deepest level against today's. The poses' altitudes and the 1.1 bound are start values. Without the layer and its pyramid the check SHALL be NOT RUN, never a pass.

#### Scenario: High-mountain pose
- **WHEN** the plan is made at the high-mountain pose at 200 m
- **THEN** it has no capped tile, its deepest level is today's, and its node count is at most 1.1 times today's

### Requirement: TEST-084 The erosion layer has no seam at tile or cube edges
A tier-B check SHALL bake, at each of the four bake sites of SPIKE-70, the face carve (GEN-100) of the face that holds the site and two neighbouring tiles of pass 2 (GEN-101).
- **Judged:** the p99 of the height step across the tiles' shared core edge SHALL be at most the p99 of the step between neighbouring cells one cell off the edge.
- **Reported, not judged:** the step across a cube edge of the face carve.
The report SHALL give both p99 and the maximum per site. The p99 comparison is a start value. Without the store the check SHALL be NOT RUN, never a pass.

Verify: B
Status: planned
Source: ADR 0088 point 4, ADR 0088/0089 accepted 2026-11-01; SPIKE-68 (a per-tile carve leaves p99 134-172 m), SPIKE-70, SPIKE-72 (the two passes are seam-free at four of four sites once the local carve only incises)

Note: a tier-B test is owed (lead, 2026-11-14).

#### Scenario: Four sites
- **WHEN** the check runs at the four bake sites
- **THEN** at each the core-edge p99 is at most the off-edge p99, and the face carve's cube-edge step is reported

### Requirement: TEST-114 The channel graph's tests
The channel graph SHALL be tested at tier A: the codes (monotone, round trip, clamps, the stated error), the arrays against the routing's chains with the bed running minimum and the byte count, the cube-edge resolver on every face, the blocks through a store (every vertex in its block, the margin, the unit flag, refusals, the same bytes twice), and the bake that reads its channels back through the commit.

Verify: A
Status: active
Source: GEN-170, STRM-084, architect 2026-11-11

#### Scenario: Cases
- **WHEN** the tests of `bake_channel_graph`, `graph_store` and `l_graph` run
- **THEN** each case above has a test that cites GEN-170 or STRM-084

### Requirement: TEST-111 The commit layer's tests
The commit layer SHALL be tested at tier A on a small baked face: the source returns the stored core (a commit without channels has no fill to add back, STRM-089) and `B + L` equals K7's surface within half a quantisation step, a tile outside the commit is no land and a named tile the store lacks is an error, a tile is decoded once and the cache is bounded, and the drawn commit changes only when the tiles and tables of the new one are ready while a frame in flight keeps the previous one.

Verify: A
Status: active
Source: STRM-083, architect 2026-11-10

#### Scenario: Cases
- **WHEN** the tests of `l_layer` run
- **THEN** each case above has a test that cites STRM-083

### Requirement: TEST-136 The river gate's measures on fixtures
Tier-A fixtures SHALL check the river gate (BUILD-055): a draining valley has no basin, valley depth, burn, erosion depth or lake; a pit on its river is a closed basin only from 0.5 m and 16 cells, while SPIKE-114's reference counts a 0.3 m pit; a basin over D is a lake with no burn below it, and the same basin breached is a burn; a 60 m trench is valley depth, no burn; a surface lowered 60 m everywhere only erosion depth; half the relief reads 50 %; an H1 crossing is matched only by an L crossing of its direction within 2 km; the same input gives the same report; the xtask refuses bad arguments.

Verify: A
Status: active
Source: Lead 2026-11-14, BUILD-055

#### Scenario: The pit limits
- **WHEN** a 25-cell pit 3 m deep lies on the river
- **THEN** it is one closed basin with a cell minimum of 4 or 16, none with 26, and a 9-cell or 0.3 m pit is none

#### Scenario: A store's border and the sea
- **WHEN** a burn ends at the edge of the counted tiles above a higher start surface, or the sea stands over the valley
- **THEN** the drained border leaves no basin there, and no cell under the sea is a river cell

### Requirement: TEST-137 The river gate's measurement suite on fixtures
Tier-A fixtures SHALL check each metric of the suite (BUILD-057) against a fixture whose value follows from its geometry, and that the same input gives the same report.

Verify: A
Status: active
Source: Lead 2026-11-15, BUILD-057, lead 2026-11-15, BUILD-059 (lead 2026-11-16), BUILD-060 (lead 2026-11-17, lead, owner 2026-11-18: kept interiors and cells above a head)
Detail: a draining valley has no uphill step and a 3 m pit on its river has one; the width at 10 m of a valley with sides of 2 m a cell is 1,000 m, narrower for 4 m a cell and capped on a flat floor; a symmetric valley has asymmetry 0 and sides of 4 and 2 m a cell 1/3; the density is the river length over the land area; an H1 crossing matched at the region's edge gives one catchment pair and ratio 1, a seam of 1 m steps reads 40 pairs against 2 m inside, and a 50 m step at the edge shows in the seam only; edge pairs take the nearest crossing of the direction within 2 km; the narrowness is under 0.7 for a V and over 0.85 for a trench; a small baked store read through the reader lays B plus each tile's change at its cells, on any thread count and without the key check, and gives the report of the same surface laid by hand, a window short of a tile column leaves its tiles outside and another face reads none and is refused; every number is one named field with a count before every percentage; the table's rows parse from the fields line and render to markdown and CSV; a trunk down a draining floor needs no burn, one over a 60 m dam needs 59 m at the dam, not counted at a 60 m bar or outside the counted cells; a 2-cell corridor cannot pass a 60 m dam across the valley floor (57 m, stepping onto it from beside the floor), a 6-cell one routes around it over the side, a dam across the whole valley stays over in any corridor; a corridor of 4 cells bypasses a pit on the line whose low minimum would make a later 45 m ridge a 105 m burn, one of 1 cell cannot, and the same input gives the same bits; the corridor bar of a relief of 54.9, 5 and 400 m is 27.45, 10 and 50 m; a raw end on a 170 m spike fails and snapped to the plateau passes; a wall along the region's edge with a gap 5 cells off the line passes raw in a 6-cell corridor and fails snapped (60 m), the crossing held to the edge cells within 3 cells; a crossing carries the running minimum into the next leg (a pit before it makes a ridge after it an 85 m rise, not 45 m), a corridor holds counted cells only: a reach ending outside them is not counted, and a wall whose one gap is not counted is crossed at 60 m; a reach from the sea floor at -45 m onto land at 5 m passes the 10 m bar, the rise taken above the water surface; the bar reads the start relief over the region's box, not the counted cells; a surface lowered 60 m everywhere has every land cell lowered, one lowered 40 m none; the slope-area exponent is 0 for a ramp and positive for a profile steeper upstream; a sinusoid of period 8 cells peaks at octave 2 and of 16 cells at octave 1, and a flat surface has no power; one line per metric is printed and the same input gives the same report; the network (BUILD-059) of four heads pairing into two order-2 streams that meet in an order-3 trunk, with a fifth head joining it, counts 5 / 2 / 1 Strahler streams and gives R_b 2.5 over orders 1 and 2, its density the step length over the land area; at 75 km2 only the trunk below the confluence is a channel (one order-1 stream, no R_b); an outlet under the sea drops its inflowing steps and keeps the counts; counted over the top two rows only, 4 / 2 streams and their 6 diagonal steps; a raw grid target becomes the gate's grid input and a table row labelled by its file's stem; a raw grid argument splits from the right (a path may hold commas) and refuses a grid within twice the 10-cell border or a missing part, its heights are read as little-endian f64 and a wrong byte count is refused, and a 25 x 23 grid counts the 5 x 3 cells at least 10 cells from each edge; the G2 columns (BUILD-060) on a hand graph in a 12 x 12 window (two sources meeting at a confluence that runs to the sea, a tributary ending at a junction marker on it): no violation, three of three sources reach the outlet through the marker, Strahler streams 3 / 1 with no R_b, the length 5 diagonals and 6 straight steps over 1.44 km2, a bed rise of one code a 0.5 m residual, an exception counted by its reason; agreement 6 of 7 routed and 8 of 12 graph cells within 1 cell; a step 4 cells from two block centres gives a 50 m budget, a flat start the 10 m floor, and stage fields of 12 m and 10 + 0.1 m on a 10 m budget two overruns, a 15 m fill one fill over; one region against itself is identical, a changed q_w one attribute change named by reach and field, a removed reach a topology change; a row without G2 inputs prints no G2 column or classes line, one with them prints each column with one class; the stage reader refuses a directory without a lowering field and a field of another size, reads a stage without a fill file as lowering only and counts the residual records under the header, and the graph reader round-trips the canonical form and refuses another header; the surface reader reads the window's f64 cells and refuses a wrong size or a non-finite height, and a row's `#surface=` suffix becomes the gate's `--surface`; a kept basin's floor in a depression of nine cells makes them its interior whose four river steps and two uphill ones leave the uphill bar, and routed cells above a graph head and in a kept interior leave both agreement shares

### Requirement: TEST-138 The corridor measure at the coast
A tier-A fixture SHALL check that the corridor measure (BUILD-057) snaps a non-mouth node and routes over land only, and ends a route at the first sea cell it meets.

Verify: A
Status: active
Source: Lead 2026-11-16 (review B F2), BUILD-057
Detail: on land falling to an open sea with a 0 m bay 450 m from a confluence (node radius and corridor 800 m, bar 5 m), the sea-blind measure snaps the confluence into the bay and records a false rise of the 10 m shore on the reach below; at sea level 0 the confluence keeps a land cell and both reaches pass with no vertex over; a raw reach crossing a 0 m strait onto land rising to 29.5 m is over by 29.5 m sea-blind and passes at sea level 0, its route ending at the strait.

### Requirement: TEST-139 The G0 minimum fixture
A tier-A fixture SHALL provide the G0 minimum landscape of the river-graph plan (its minimum fixture) as terrain and expectations only: `B`, `z_b`, `z_s` and `S0` on a cube sphere whose H1 cell is 814 m and whose L cell is an eighth of it, two partition layouts as data, and a plain-table expectations file; it SHALL build with the same bits on any thread count, and its measured features SHALL equal the recorded table.

Verify: A
Status: active
Source: Lead 2026-11-16, owner 2026-11-16 (G0 approved; G0 contracts agreed)
Detail: the features are one trunk and two tributaries, one explicit confluence, one antecedent river crossing a ridge that `z_s` cuts and `B` keeps, one closed basin meant as a protected lake (at least 2 m deep and 0.25 km2 at L), one divide on a tile line, one tributary crossing that tile line (64 L cells a tile; a trunk reach is never cut at tiles) and one reach crossing a cube-face edge; they are checked with the round-rules routing and the graded flood, never with graph code; the recorded values (outlets, confluences, crossings, the basin's floor, spill and cells, the ridge's rise in `S0`) match within 0.006; the one-region layout puts every H1 cell in region 0 and the two-region layout is whole tiles cut along the tile line through the divide and the tributary's crossing (the G0 contract's fixture section).

#### Scenario: Same bits, recorded features
- **WHEN** the fixture is built on 1, 2, 4 and 7 threads and measured
- **THEN** every surface has the same bits, each feature holds, and every measured value is within 0.006 of the recorded table

### Requirement: TEST-140 The river graph's validators and the fixture's expected graph
Tier-A tests SHALL check each validator of GEN-189 with an injected failure, the canonical form's round trip, the diff, the rasterisation, the budget validator and the open slice's missing owners, and the G0 fixture's expected graph (TEST-139). The fixture's graph is built by hand in the contract's types: it SHALL validate, round-trip, give the same bytes on any thread count, and run under both partition layouts.

Verify: A
Status: active
Source: Lead 2026-11-16, the river-graph plan's G0 contracts (agreed, owner 2026-11-16) sections 8 and 11, lead 2026-11-17; lead 2026-11-23 (the orphan lake inlet)
Detail: injected, each found: a cycle; a duplicate id, a kind changed under a kept id, and a basin's spill moved under a kept id (a parent on its deepest child's floor has its own id, no spill cell is not cell 0, a basin with a spill of +inf validates, and a NaN or -inf spill or a NaN floor is not finite); two nodes on one anchor, two junctions on one vertex of one reach, two junctions with inflows on one anchor on two reaches, a junction on its reach's last vertex (exception markers on one anchor on two reaches pass, and a junction without inflow beside the one with it), a marker at an inflow's end on a node's anchor (a junction at vertex 0 and an exception beside a junction pass); a marker off its reach, out of range, on another vertex, a marker kind without and a non-marker with the field; a `lake_inlet` that no reach ends at and no basin spills to (one a basin spills to, one a reach ends at, and an open slice pass); an unresolved endpoint; a chain without an outlet, followed through a junction; a confluence with one inflow, two inflows into a tile crossing; a node with zero or two outgoing reaches; an edge from an outlet, from a marker, into a source, into an exception marker, at another level at either end; a chain not 8-connected, not starting or ending at its nodes' anchors, an empty reach (reported, no panic); a tributary leaving its tile core (a trunk image passes); a bed rise (passing at an exception marker), a bed not shared at a confluence, and a tributary off the trunk's bed at its junction; `a_geo`, `a_run`, `q` and `q_w` each falling along a reach; a confluence below its inflows, `a_run` and `q_w` not shared there; a NaN; a cell owned twice; a lowering overrun reported once and never excused, a fill overrun excused only by its residual, a raise in KS, a clamp without its residual, a residual whose feature is not flagged, a residual with the clamp's or the fill's numbers wrong, one where nothing clamped, one naming a stage that did not run or a cell outside the surface, and a duplicate; one cell clamping and over-filling in one stage passes with one residual for each event, and fails with the clamp's record alone or twice (the fill unrecorded) or the fill's alone; a residual where the stage's output is not finite, NaN and short inputs; a fill held under its wanted fill without its residual, with the wanted fill or the budget wrong, or recorded twice, while a fill that reached its wanted fill needs none and a fill overrun under a larger wanted fill is one event, a wanted fill NaN, negative or short, a wanted fill on a stage that may not fill, and a stage with a bad wanted value whose lowering still counts toward a later overrun; a residual's feature carrying `rise_over_budget` and `budget_residual` passes, one carrying `rise_over_budget` alone does not; a reason twice on one reach, an exception value NaN. Also: the canonical form parses back to the same bytes in any input order and the parser refuses an unknown outlet, representation or face; a reach's exceptions are written by the reason's name in any list order, the graph parsed back equals the sorted graph, a signed zero is written as +0.0, and the parser refuses an unknown reason, an exception without its value, exceptions out of order, and short or upper-case hex; an attribute change is one named field, a kind change retires the node and its reach, and with them a junction on that reach and the tributary ending there; a marker's id is `marker_id` (its plain node hash, or another reach's, is an id mismatch); every vertex cell is rasterised, a junction cell goes to the downstream reach whatever the `q_w`, otherwise the larger `q_w` and on a tie (also -0.0 against +0.0, either way round) the lower id, the same for any input order; an open slice validates and names its missing owners. The fixture's graph holds one H1 trunk reach; its L image's exceptions are `rise_over_budget` alone, across the ridge, with exception markers where its bed rises, over two faces, and is the only exceptional reach; it holds the explicit confluence, tributaries cut at tile lines, two sea outlets, and the protected basin at both levels. Under each layout every tile-owned item lies in one slice, the landmass items lie in every slice with the same bytes, every slice validates open and names only items the other region holds, and a tributary crosses the two-region cut at a `tile_crossing`.

#### Scenario: One injected failure, one violation
- **WHEN** a valid graph is changed to break one rule
- **THEN** the validator reports that rule's violation, and the unchanged graph reports none

### Requirement: TEST-141 The cross-section sheet on fixtures
Tier-A fixtures SHALL check the cross-section sheet's measures (BUILD-061) against a valley whose depth and widths follow from its geometry, and its table, stale flag and refusals.

Verify: A
Status: active
Source: Lead 2026-11-19, BUILD-061
Detail: a V valley of 10 m a cell on 100 m cells, crossed over 56 L cells: 113 samples from -2,800 to 2,800 m, river level 0 at `d = 0`, depth 280 m, widths 200 m and 1,000 m, not stale at a stored relief of 300 m; a profile flat on one side has an open 10 m width and depth 0, stale at 300 m, and no verdict without `S0`; with a stored pick depth of 20 m a depth of 3 m is not stale and 0 m is, and a pick depth of 0 m gives no verdict; a GLO-30 profile of five samples (40, 20, 0, 5, 30 m) has depth 30 m and a 10 m width of 170 m; the sheet and table are written for the one transect inside face 3's window, the final surface's river 5 m lower, and the label's space written as `-`; a flat `S0` makes the transect stale in the table and a missing `final.f32` is tabled as missing; no face line without `--face` is refused, a face holding no transect is refused naming it, an `s0.f32` of 12 bytes is refused naming it, and a csv without a column or with a non-number names it; the command passes `--chain`, `--face` and `--out` to the example and refuses an unknown option, a missing value, a second `--chain` and no `--chain`.

### Requirement: TEST-142 The runtime height-field chain matches its declared catalog
Tier-A contract tests SHALL instantiate `field_chain_erosion` across every `HeightFieldKind`, `ErosionSwitch` option (both M9 layer and K5-K7 commit), ADR 0007 stamp stack, and `WaterBounded` combination and SHALL assert that walking `HeightField::upstream()` equals `pipeline_catalog::resolve_runtime_chain`, while unsupported `--erosion` combinations fail on both paths. Tier-A checks SHALL also verify live `openspec/specs/` resolution of every catalog `spec_ids`, 1-to-1 `probe::Stage` and `docs/tools/stages/manifest.txt` hook parity, preview filename parity, deterministic emission to `target/review/stages/pipeline.json`, and absence of a committed `docs/tools/stages/pipeline.json`.

Verify: A
Status: active
Source: ADR 0021 point 7, BUILD-063, owner (2026-11-20)

#### Scenario: Walked chain equivalence and catalog contracts
- **WHEN** `field_chain_erosion` builds a stack or `pipeline_catalog` exports its schema, probe hooks, and cited spec IDs
- **THEN** `walk_height_field` equals `resolve_runtime_chain`, every `probe::Stage` and cited `spec_id` resolves cleanly, `target/review/stages/pipeline.json` is written deterministically, and no committed JSON copy exists

### Requirement: TEST-121 The basin breach tests
The basin breach SHALL be tested at tier A: (a) a closed noise basin is drained by the cheapest path (the cells and the depth cut are stated), nothing is raised and a second pass changes nothing;

Verify: A
Status: active
Source: GEN-174, architect 2026-11-12

Detail: (b) a basin deeper than the breach limit stays a lake, untouched, and drains within a limit that covers it; (c) the path stays inside the halo with the basin (the same basin drains at halo 9 and stays a lake at halo 8) and a basin on the border ring stays a lake; (d) a closed bowl with no lower cell is unchanged; (e) the whole-region carve, the round solver on 1, 3 and 8 threads and the memoised solve on two tile sizes are the same bits with the breach on, and the breach moves the result; (f) more passes leave no more closed basins than fewer, raise no cell and repeat to the same bits; the fixed point is the result of N passes after which pass N+1 drains nothing, and a cap below N is reported; (g) the layer key changes with the parameters; (h) a sill breached by three donors in one round is lowered by at most the cap in the whole-region carve and the round solver (and the test fails without the cap).

#### Scenario: Cases
- **WHEN** the tests of `bake_breach` and the layer store run
- **THEN** each of (a) to (g) has an assertion that cites GEN-174

### Requirement: TEST-122 The world precision tests
The per-world epsilon of the f32 rounds SHALL be tested at tier A: (a) Earth's span gives `epsilon_w = epsilon_profile` and f32; (b) a 60 km span stays f32 and a chain of `epsilon_w` steps at the top of R's exponent bin, from a grid value and from a rounding tie, above and below the sea, is strictly descending after the narrowing;

Verify: A
Status: active
Source: GEN-175, architect 2026-11-12

Detail: (c) the precision is a function of the bounds only; (d) above `epsilon_max`, and for bounds that do not fit an f32, the rounds are f64; (e) one round in f32 differs from the f64 round by at most 2 x the f32 spacing at R; (f) `s(R)` at 0, -0, 1, a power of two, just below it and a value that does not fit an f32; (g) the plan sets every epsilon that acts on an f32 surface (the carve, H1's fill, the sediment pass, and K7 through `apply_k7`), Earth's plan keeps today's values and the f64 choice keeps the profile epsilon; (h) a height outside the bounds, or a NaN, is refused naming the cell and `R`, an inactive cell is not checked, `build_resident` refuses the landmass before the rounds, and a narrowing with an epsilon under the spacing of its summit is refused; (i) H1's fill on a 60 km world descends strictly in f64, and a fill narrowed to f32 collapses at `epsilon_w`; (j) the surface gate refuses a filled surface and narrows a round surface, and the plan has no constructor without the bounds of its world.

#### Scenario: Cases
- **WHEN** the tests of `bake_world_precision` run
- **THEN** each of (a) to (j) has an assertion that cites GEN-175

### Requirement: TEST-127 The band rule tests
The band rules SHALL be tested at tier A: (a) the capped noise with no cap, and with a cap that never binds, is the plain sum bit for bit; (b) every octave is held to its cap for any signals, and a base with no slope has no band;

Verify: A
Status: active
Source: GEN-179, architect 2026-11-12

Detail: (c) a larger `c` never lowers the band, and the weight of the 8 km octave scales its term; (d) with the rules off, and with a cap that never binds, `elevation_m` is the same bits on a spread of directions; (e) a cap and the weight lower the relief, a smaller `c` lowers it more, and the slope is finite and not negative; (f) the identity word is unchanged with both rules off and moves with each rule and value; (g) a negative `c` and a weight over 1 are refused.

#### Scenario: Cases
- **WHEN** the tests of `band_rules` run
- **THEN** each of (a) to (g) has an assertion that cites GEN-179

### Requirement: TEST-149 The window draw on fixtures
Tier-A fixtures SHALL check the window draw (BUILD-066): its strata rules on boxes in no band, one edge's band and two edges' bands; its candidates on a face; and the draw's quota, its seeding and its refusals.

Verify: A
Status: active
Source: Lead 2026-11-23, BUILD-066
Detail: the rules at their bounds (a corner box at 19 % and 20 % land, an edge box classed by its band before its relief, mountain, arid, flat coast before mixed, no stratum at 10 degrees or at full land); a face's candidates cover both far edges; a draw over every candidate of two faces meets each quota, overlaps none of the five windows and no earlier drawn window, is the same for the same seed and differs for another, refuses a stratum with no candidate, and its data file names the seeds and every window.

#### Scenario: The draw's fixtures
- **WHEN** the tests of `window_draw` run
- **THEN** each check above has an assertion that cites BUILD-066 and TEST-149

### Requirement: TEST-150 The look sheet on fixtures
Tier-A fixtures SHALL check the look sheet (BUILD-067): a crop store's bytes and shade against the full window's, the sheet's fixed layout and scales, the pair's difference, the per-sheet cap and the cockpit's index.

Verify: A
Status: active
Source: Lead 2026-11-23, BUILD-067
Detail:
- the fixture: a 256 x 192 chain window with H1 cells of 8 L cells and three crops, at the window's corner, inside it and at its far corner;
- every L, H1 and `stages/` field of a crop is the full field's cut of the box, byte for byte;
- a crop's shade is the full window's over the same cells, bit for bit, under both suns;
- a field of no known size and a crop outside the window are refused;
- SPIKE-143's crops file reads its pairs in order;
- a sheet has the fixed size of its rows, and the same store gives the same bytes;
- a flat cell is the shade's mid grey under both suns;
- in a pair, a stage raised past 10 m is the full raise colour, and an unchanged stage's difference panel is its switch panel;
- `look.txt` has the numbers, and none for a stage not dumped;
- a pair of other crops, or of the same crops of another window, is refused;
- three rows of the largest crops of noise stay under the per-sheet limit; eight rows are refused, naming the limit, and not written;
- the cockpit indexes a look sheet with the stage sheets.

#### Scenario: The look sheet's fixtures
- **WHEN** the tests of `look_sheet` and the cockpit's look test run
- **THEN** each check above has an assertion that cites BUILD-067 and TEST-150

### Requirement: TEST-151 TEST-139's partition layouts as data
TEST-139's fixture SHALL carry its partition layouts as a data file (`crates/generators/tests/support/g0_layouts.txt`): each a name, a region count, a tile size, a halo and the region of every tile of the six faces, regions of whole tiles of GEN-182's grid on the fixture's L lattice; every layout SHALL tile the cube with no gap and no overlap, each tile a `CubePatch` (COORD-012).

Verify: A
Status: active
Source: Lead 2026-11-24 (owner O2; DEC on the halo: 24, lead 2026-11-24), TEST-139, GEN-182, COORD-012
Detail:
| Layout | Regions | Seam |
|---|---|---|
| `one-region` | 1 | none |
| `two-regions` | 2 | face 0's tile line at longitude -15 (TEST-139's layout) |
| `four-regions` | 4 | `two-regions` split by the sign of each tile centre's latitude |
| `shifted-seam` | 2 | `two-regions` with its cut one tile column east, face 0's tile line at +15 |
| `face-edge-seam` | 2 | face 0 against the other faces: face 0's four cube edges |
- tiles of 64 L cells (3 x 3 a face), halo 24: GEN-182's bounds, `DISC_RADIUS_MAX + PROFILE_CARRY_MIN` (16 + 8) at least, `n / 8` (192 / 8) at most, tile more than twice the halo.

#### Scenario: Whole tiles, no gap, the declared seams
- **WHEN** the layouts are read and each tile is built as a `CubePatch` with the layout's halo
- **THEN** every L cell lies in exactly one tile's core, each region holds a tile, `two-regions` equals TEST-139's layout, face 0's seam is its tile line 64 in `two-regions` and 128 in `shifted-seam`, every pair across `face-edge-seam` lies on two faces (4 n pairs), and `four-regions` cuts a face in both directions

### Requirement: TEST-152 The cube cell's solid angle against independent references
Tier-A tests SHALL check COORD-013's solid angle against references independent of the form under test, its sums, its symmetry and its thread independence, each test naming its reference.

Verify: A
Status: active
Source: Lead 2026-11-24 (the plan's references), COORD-013
Detail:
| Check | Reference | Levels |
|---|---|---|
| a cell within 1e-9 | the exact four-term `atan` solid angle of the gnomonic patch (its rounding at most about 5e-11 here) | every canonical cell of n 1 to 64, 128, 256, 512 |
| a cell within 1e-9 | 8 x 8 Gauss-Legendre in the angles on the whole cell (not exact at n of 1 to 4, so only above 512) | n 513, 1,000, 1,024, 4,096, 98,304, 2^20, 2^30; corner, edge, centre and 20 scattered cells |
| a face sums to 4 pi / 6, the cube to 4 pi, within 1e-9 | the fixed reduction (pairwise per row, rows, faces) | n 1, 2, 3, 4, 5, 7, 8, 16, 64, 512, 1,024 (the cube at 1, 7, 1,024) |
| the same bits under the 24 rotations | the rotated cell's own value | every cell of n 5 and 6; 200 cells of n 1,024 |
| the same bits on 1 and 7 threads | the fixed reduction | face 0 of n 1,024 |
- GEN-138's `Metric::area` against COORD-013 at 98,304 is measured and printed, not judged (report only).

#### Scenario: A form that drops the fold or the subcells
- **WHEN** the octant fold or the subcells (`k = 1` at every `n`) are removed
- **THEN** the rotation test, or the small-level and closure tests, fail

### Requirement: TEST-153 The lit shading against the cell diagonal through the real renderer
A tier-C test SHALL render a smooth scarp through the centre of face 0 through the compact renderer's lit stage and its lit-with-atmosphere stage, at 45 and at 135 degrees to the tile grid, each lit by a sun 10 degrees high across it, and compare the 45-degree picture with the 135-degree one turned back by a quarter turn.

Verify: C
Status: active
Source: Lead 2026-11-24 (#200: the evidence row through the real renderer, before and after), REND-068
Detail:
| Item | Value |
|---|---|
| field | `30 tanh(d / 60 m)`, `d` the distance from the line through the face centre, in face 0's gnomonic plane |
| view | a nadir camera at 530 m with its up on face 0's v axis, 256 x 256 px, levels capped at 14 (cells of about 38 m, about 16 px), fixed exposure EV 11, no ground detail |
| measure | the absolute luminance difference over the picture's central half |
| bounds, lit stage | mean at most 0.3 and p99 at most 5 (0-255) |
| bounds, lit-with-atmosphere stage | mean at most 0.6; the p99 is printed, not bounded (a residual of single spots on the scarp's centre line, one a cell, does not come from the normal) |
| seed | one for both angles |
- At the face centre the equiangular grid, the camera and the field are symmetric under the quarter turn, which maps each cell's `a-c` diagonal to `b-d`: a difference measures the triangulation's direction in the shading.
- The pictures and the difference go to `target/review/quad-split/`.

#### Scenario: The bias is gone
- **WHEN** the test runs on the software adapter
- **THEN** the difference is within the bounds, and the scarp shows (a lit and a shaded side)

### Requirement: TEST-154 The declared prepush mode's tier-A tests
Tier-A tests SHALL check BUILD-068 on synthetic nextest logs and proposals: the declared list's parsing (notes and repeats skipped, a missing section refused), the golden-check panic location from the real testkit source, a pass on exactly the declared candidates with known classes, a failure naming an extra and a missing candidate, a failure for a test that panicked elsewhere and for an unfinished run, and the unchanged verdict without the flag.

Verify: A
Status: active
Source: Lead 2026-11-25 (#204), BUILD-068

#### Scenario: Each verdict
- **WHEN** the judge reads a log with a golden check failure and a known abort against declared, extra and missing candidate sets
- **THEN** it passes only the exact set, and names the difference otherwise

### Requirement: TEST-155 Geometric metrics on synthetic valleys and on S0
`planet_cache::metric_calibration` SHALL build, deterministically, a reference surface and a valley surface for every case below, and SHALL run a `GeometricMetric` on each. A metric's calibration SHALL pass only when every smooth case reads inside the metric's declared band (angle-invariant) and every defect case reads outside it (detects its defect). The harness SHALL write each metric's table to `target/review/metric-calibration/<metric>.txt`.

The cases:
- angles 0, 22.5, 45, 67.5 and 135 degrees;
- profiles V and round;
- floors: smooth, and the defects stair4, stair8 and sawtooth;
- backgrounds: none, fBm and S0.

Verify: A
Status: active
Source: Lead 2026-11-25 (after the owner's caution and the external process review: M4, in-zone Xdiag and D8 sinuosity would have failed this), spikes #184f, BUILD-069
Detail:
- the grid:
  - 256 x 256 cells of 101.802 m, the R1h L cell;
  - one straight valley whose axis passes 0.37 cells across itself from the grid's centre, so that no floor lies on cell centres;
  - its zone is the cells within 12 cells of the axis;
  - the box is the grid less 16 cells at each edge; the counted cells are the box's cells whose reference is above 0.
- the carve, at along-axis coordinate `s` and floor distance `d` (m):
  - depth `D(s) = 80 + 0.002 s`, so the floor falls downstream at 0.002 (the wall top stays within 11 cells of the floor everywhere on the grid);
  - V: `reach = d`; round: `reach = sqrt(d^2 + L^2) - L`, L one cell;
  - `carve = min(0.12 reach, D(s)) - D(s)`; the surface is the reference plus the carve.
- the floors:
  - smooth: `d` to the true axis;
  - stair4 / stair8: `d` to the nearest of the axis's 4- / 8-connected raster cells (the cell under the axis at quarter-cell steps; for stair4 a diagonal step is split by the axis step whose cell lies nearer the axis);
  - sawtooth: the smooth floor plus `5 m x (x mod 8) / 8` (the cell's x index) on the cells within 1.5 cells of the axis;
  - a defect case is a defect floor at an angle where it does not repeat with the lattice step along the axis: stair4 and stair8 off multiples of 45 degrees (along a lattice direction a raster is a straight floor of another cross-section), sawtooth at every angle.
- the backgrounds:
  - none: a flat 200 m;
  - fBm: 200 m plus integer-hashed value noise with a quintic fade, lattice spacings 37, 19, 11 and 7 cells, amplitudes 20, 10, 5 and 2.5 m, seed 155;
  - S0: `crates/cache/tests/support/s0-r1h-river-256.f32`:
    - 256 x 256 little-endian f32 of r1h-def's S0 (R1h window `1,8056,8675,760,1379,14`, chain e3799ec5, the commit that wrote r1h-def's dump);
    - its window cell (3088, 3576), global L (65936, 8056) on face 1; both multiples of 8, so its 8-cell phases are local;
    - SHA-256 `be1687ade107ebea9a52f9b874bf1bdf401470431617c69a14111264802ba09e`; the test pins its CRC32C;
    - derived project data: the generator chain's own start surface, no external dataset.
- the channel path (for path metrics), walked on the carve (the surface minus the reference, a router on a well-formed valley):
  - it starts at the counted zone cell within 0.75 cells of the axis with the least `s`;
  - each step goes to the counted zone 8-neighbour with a larger `s` and the steepest descent (drop over step length, possibly negative; ties by cell index), until it reaches the box's edge downstream of the centre (`s > 0`) or has no such neighbour.
- determinism: integer hashing; `libm` for `sin` and `cos`; the same case gives the same bits; the test pins the CRC32Cs of the fBm background's bits and of in-zone Xdiag's readings on it.
- the table: one row per background, profile and floor; one column per angle; each value marked `in` or `out` of the band, a defect case starred; the verdict names the first smooth case out of the band or the first defect case inside it.
- a NaN reading is outside every band, and it is not a detection: a NaN smooth reading fails "angle-invariant", a NaN defect reading fails "detects its defect".
- a metric without a band is `report only`: its table is written, and it does not pass.
- the harness's own checks:
  - a control metric that reads the floor class passes;
  - a constant metric fails "detects its defect";
  - a metric that reads the angle fails "angle-invariant".

#### Scenario: A metric's calibration
- **WHEN** a metric with a declared band runs on the case grid
- **THEN** it passes only if every smooth case is in the band and every defect case is out of it, and its table names each case's value and the first case that breaks the rule

### Requirement: TEST-177 X8 is registered under BUILD-069; the lattice pull and the chord share are not
`planet_cache::metric_calibration` SHALL register X8, SPIKE-143's lattice excess of the 8-cell lattice (814 m), read over the box's land cells outside the valley's zone, with the band -1 to 0.10. It SHALL be calibrated on TEST-155's smooth floors and on a facet floor (a 4 m pyramid on the 8-cell lattice, a defect at every angle); S0 SHALL count as a defect background for it. A metric MAY declare its own floors. The lattice pull and SPIKE-108's chord share SHALL stay unregistered, each with its table.

Verify: A
Status: active
Source: Lead 2026-11-29 (S-Erosion-2 E3; owner: E4's gate X8 <= 0.10 on M1 and R1h), BUILD-069, TEST-155, SPIKE-143, SPIKE-108
Detail:
- X8 = `lattice_excess_at(z, w, h, mask, 8)`: the share of the squared second differences `d_xx` held by the two adjacent phases `x mod 8` that hold most (cyclic), the same for `d_yy` against `y mod 8`, their mean over `2 / 8`, minus 1; a cell counts when it and its two neighbours along the axis are in the mask. The phase of the lattice does not enter (any 8-periodic line structure scores alike, up to the grid edge's partial period). A flat surface (cells counted, no energy) reads 0; no cell counted, or a non-finite height in a counted cell's stencil, reads NaN, outside every band, so that a gate window that measured nothing does not pass.
- the mask: the box's land cells outside the zone. A straight valley along an axis puts all its kink energy on one phase of the other axis (it would read as a lattice line), so the zone is left out and X8 judges the surface the valley sits in: the profile changes nothing inside the mask, the angle only through the zone's own edge.
- the facet floor: the smooth surface plus `4 m x tent(x) x tent(y)`, `tent(i) = 1 - |2 (i mod 8) / 8 - 1|`, on every cell (creases on the lines whose index is 0 and 4 mod 8). The floors X8 reads are smooth and facet; the sawtooth and the staircases are not its defects.
- readings (256 x 256, 101.802 m): flat 0.000; fBm 0.026 to 0.047 (the lattice-free noise); facet 1.01 to 1.04 on flat and 0.90 to 0.92 on fBm; S0 1.03 to 1.05, smooth floors included (SPIKE-143: S0 reads X8 0.74 to 1.07 on the windows, GLO-30 at most 0.019). 0.10 is 2 times the largest lattice-free reading of the smallest grid and 9 times below the facet; a gate window has more cells, so less noise.
- the lattice pull (`lattice-pull`, band -0.15 to 0.15 in its table): over the channel path's cells, `cos(8 phi_small) - cos(8 phi_large)`, `phi` the principal axis of the curvature tensor `H H` summed over 3 x 3 and 17 x 17 cells of the surface (`cos(8 phi)` is 1 along a multiple of 45 degrees and -1 halfway between); a round window (no axis) reads 0, no path cell reads NaN. Over flat and fBm backgrounds smooth floors read below 0.03 in size and staircases at least 0.27. Over S0 smooth floors read -0.13 to 0.13 and three round-profile staircase cases (stair8 at 22.5 degrees, stair4 and stair8 at 67.5) read inside the band: this band fails, and a narrower one fails S0's smooth cases (no band was swept). The pull does not meet the sanity condition (a metric reads outside its band on main's S0), so it stays unregistered, an owner item: E4's lattice-lock judgement is the look.
- the chord share (`chord-lattice-share`, no band): the share of the channel path's 8-step chords within 2.5 degrees of 0, 45, 90 or 135 degrees (SPIKE-108: uniform 0.089, GLO-30 0.139). A smooth valley along a lattice direction reads 1 and one between two reads 0, so it has no angle-invariant band.
- the path alone cannot tell a smooth valley from a staircase one: the steepest-descent path of a smooth valley is the staircase's cells.
- the harness extends TEST-155: a metric's `floors()` default is TEST-155's four and the harness builds the union, each metric reading its own; a metric may declare a defect background (all its cases are defects, judged on detection only), and only on an independent measurement that the background carries the defect (S0: SPIKE-143's X8 0.74 to 1.07) and with the metric passing on the backgrounds that remain; the tables of the unregistered entries are written beside the others; the S0 fixture and the pins of TEST-155 are unchanged.
- determinism: integer hashing; `libm`; the test pins the CRC32C of X8's readings on the fBm background.

#### Scenario: X8's calibration
- **WHEN** X8 is calibrated on the flat, fBm and S0 backgrounds
- **THEN** it passes: every smooth case on flat and fBm reads inside -1 to 0.10, every facet case and every S0 case reads outside it

#### Scenario: A pyramid on the lattice
- **WHEN** a pyramid of 4 m on the 8-cell lattice is read, and the same pyramid with its creases moved by 3 and 5 cells, and a flat surface, an empty mask and a surface with one NaN height
- **THEN** the pyramids read above 0.9 and within 0.05 of each other, the flat surface reads 0, and the empty mask and the NaN height read NaN

#### Scenario: The lattice pull on S0
- **WHEN** the lattice pull is calibrated on the flat and fBm backgrounds, and on S0
- **THEN** the first passes with band -0.15 to 0.15, the second fails (a staircase reads inside the band) and the pull is not registered

#### Scenario: The chord share's angle
- **WHEN** the chord share is read on smooth valleys at 0, 22.5, 45 and 67.5 degrees
- **THEN** it reads 1, 0, 1 and 0, and it has no band

### Requirement: TEST-179 X8 convex is registered under BUILD-069
`planet_cache::metric_calibration` SHALL register X8 convex (`lattice_excess_convex_at`): TEST-177's lattice excess of the 8-cell lattice over the convex second differences only (`d < 0`: ridges, terrace edges), apart from the banks of a one-cell valley floor, with the band -1 to 0.30, over the same cells, floors and defect background as X8 (S0 counts as a defect background). The band is about twice the largest lattice-free reading of the 256 x 256 grid. A non-finite height reads NaN, an empty mask reads NaN and a surface with no convex energy reads 0.

Verify: A
Status: active
Source: Lead 2026-11-30 (S-Erosion-3 E2: X8 convex through TEST-155 before any E3 row; E3's gate: X8 convex in its band), BUILD-069, TEST-155, TEST-177
Detail:
- the convex part: the `d_xx` and `d_yy` of TEST-177's X8 with `d = z(x+1) - 2 z(x) + z(x-1)`; a cell counts its energy `d^2` only when `d < 0` and neither neighbour along the axis is a strict local minimum along that axis (lower than its own two neighbours). A trench one cell wide has a positive `d` at its floor and a negative `d` at each bank: the banks belong to the trench, not to a ridge. A neighbour whose own neighbour lies outside the grid or outside the mask is not tested: a cell outside the measured set does not decide a bank.
- the share and the excess are TEST-177's: the two adjacent phases mod 8 that hold most of the convex energy, `(share_x + share_y) / 2 / (2 / 8) - 1`. Convex energy at one phase only reads 3 (a facet's creases at one phase); a lattice-free surface reads about 0.
- readings (256 x 256, 101.802 m): flat 0.000; fBm 0.129 to 0.155 (the lattice-free noise: noisier than X8, whose noise is 0.047, because half of the second differences are left out); facet 3.00 on flat and 2.745 to 2.747 on fBm; S0 1.12 to 1.43, smooth floors included. The band 0.30 is 1.9 times the fBm noise; a window of more cells has less.
- sanity reads of the gate windows (`cargo run --release -p planet-cache --example x8_read -- DIR`, the land cells of the box, S0 of the window dump, margin 1,600 L cells): main R1H X8 0.739, X8 convex 0.6705; main M1 0.610 and 0.532; r3b (SPIKE-145's round 3 switches, the dumps regenerated 2026-11-30) R1H 0.160 and 0.082; M1 0.088 and 0.040. Main reads outside the band on both windows; r3b reads inside it (its convex lattice, the ridges and terraces, is already gone; the X8 that is left is concave).
- the same cells as X8 (the box's land cells outside the valley's zone), the same floors (smooth and facet) and the same defect background; TEST-177's pins, the S0 fixture and TEST-155's list are unchanged.
- determinism: integer hashing; `libm`; the test pins the CRC32C of the readings on the fBm background.

#### Scenario: X8 convex's calibration
- **WHEN** X8 convex is calibrated on the flat, fBm and S0 backgrounds
- **THEN** it passes: every smooth case on flat and fBm reads inside -1 to 0.30, every facet case and every S0 case reads outside it

#### Scenario: Trench banks are not ridges
- **WHEN** the convex excess is read from a surface with a one-cell trench, and from the same surface with one ridge line 5 m high at one phase
- **THEN** the first reads 0 and the second reads 3, while the full lattice excess counts the trench

#### Scenario: Nothing measured
- **WHEN** the convex excess is read with an empty mask, with one NaN height, with one -inf height, and from a bowl
- **THEN** the first three read NaN and the bowl reads 0

### Requirement: TEST-156 The planet bake tests' slot rule is checked
A tier-A test SHALL check BUILD-070's overrides: the 4-slot one (`threads-required = 4`, no slow-timeout, no test group, at least 20 names, no name twice, and each name's function a `#[test]` function of `crates/app/src`) and the run-alone one in `oracle_all`, which comes before it in the file (`threads-required = "num-test-threads"`, no slow-timeout, no retries, no test group, at least 3 names, each a `#[test]` function of `crates/app/tests/oracle_*.rs`).

Verify: A
Status: active
Source: Lead 2026-11-26, lead 2026-11-30 (S4), ag2 companion `EFF B` F6 (2026-12-22: region-bake tests moved to `oracle_region_bake.rs`), BUILD-070

#### Scenario: A renamed test
- **WHEN** a name in the 4-slot override is not a function of `crates/app/src` or a name in the run-alone override is not a function of `crates/app/tests/oracle_*.rs`
- **THEN** the test fails, naming it

### Requirement: TEST-157 The lean wave-1 paths are checked bit for bit
Tier-A tests SHALL check GEN-192's four scenarios. Each SHALL be able to fail on a broken lever.

Verify: A
Status: active
Source: Lead 2026-11-26 (the RG park plan, step 3), GEN-192
Detail:
| Test | Fails when (the first and third checked by a mutation) |
|---|---|
| `bake_lean_memory::k5_with_the_in_flight_cap_is_k5` | a capped chunk is not written back |
| `bake_lean_memory::hydrology_on_initiation_bits_with_the_area_freed_is_hydrology` | a channel cell, basin or segment differs |
| `bake_lean_memory::the_partitioned_route_s_filled_surface_and_weighted_routing_are_the_resident_ones_on_b_s_grid` | a tile border changes the filled surface, a receiver, the order or the weighted area |
| `region_bake::the_region_front_on_the_lean_paths_is_the_resident_pipeline` | the initiation threshold of the bits differs from hydrology's (the 2,048-cell face; at 64 cells every cell is above it) |

#### Scenario: A broken write-back
- **WHEN** the in-flight cap's chunk is not written back before the next chunk gathers
- **THEN** `k5_with_the_in_flight_cap_is_k5` fails, naming the cap and the cells that differ

### Requirement: TEST-158 The look sheet's step rows on fixtures
Tier-A fixtures SHALL check BUILD-071's step rows on a crop store of three stages written by `CropWriter::stage`.

Verify: A
Status: active
Source: Lead 2026-11-26 (the river-graph park plan, step 4), BUILD-071
Detail:
- the fixture: TEST-150's 256 x 192 window and three crops; the stages `k5`, `k6` and `k7`, where `k6` lowers the hills by 5 m and `k7` raises them by 5 m;
- `stages.txt` lists the stages in the order written;
- each crop and azimuth has one sheet named `<crop>-step-az<A>.png`, of the fixed size of three rows;
- a step past 2 m is the full lower colour when it lowers and the full raise colour when it raises; the first row's difference panel is grey;
- in a crop no stage changes, each difference panel equals its stage panel, pixel for pixel;
- `steps.txt` has one line a crop and step, with the step's signed mean;
- the same store gives the same bytes;
- a store without `stages.txt` takes BUILD-067's columns that it holds;
- refused: a listed stage missing from a crop, a store of one stage, a surface of another size, a name given twice (also in another case), and a list naming a stage twice;
- a new writer at a store's root leaves no `stages.txt`;
- a step sheet of 48 noise stages on one crop of the largest side is refused, naming the limit, and is not written;
- xtask refuses `--steps` with `--against`.

#### Scenario: The step rows' fixtures
- **WHEN** the tests of `look_steps` and xtask's `looksheet` tests run
- **THEN** each check above has an assertion that cites BUILD-071 and TEST-158

### Requirement: TEST-159 The milestone archive command on a fixture docs tree
Tier-A tests SHALL run BUILD-072 on a fixture docs tree and check its table's steps. A dry run, a malformed fragment and a header without its pointer sentence SHALL leave every file of the tree unchanged.

Verify: A
Status: active
Source: Lead 2026-11-27, BUILD-072

#### Scenario: Refused before any write
- **WHEN** the fixture holds a malformed fragment, or `docs/log.md` has no sentence listing the archives
- **THEN** the command fails naming the file, and every file of the tree is byte for byte as before

### Requirement: TEST-160 The retired IDs are checked and never issued again
Tier-A tests SHALL check BUILD-073: next-id on a fixture with an ID only in the file and one only in the change archive, each of spec-lint's three failures and its passes, and the repository's own file against its specs and archive.

Verify: A
Status: active
Source: Lead 2026-11-27, BUILD-073

#### Scenario: An archived requirement missing from the file
- **WHEN** the change archive removes VIEW-073, no main spec holds it, and the file does not list it
- **THEN** spec-lint fails naming VIEW-073 and the archive's file

### Requirement: TEST-161 The plan command's sprint checks are tested on fixture files
Tier-A tests SHALL check BUILD-074 and BUILD-053's draft state on fixture files in `xtask/src/fixtures/`: a sprint file that passes and the mutations of the scenarios below, `--pr`, the selection of milestones, and an active sprint read from a temporary repository with its record. The old milestone form keeps BUILD-053's tests.

Verify: A
Status: active
Source: Lead 2026-11-27, BUILD-074

#### Scenario: A mutation per failure
- **WHEN** the passing fixture is changed in one cell at a time: dates and the 7-day cap, each header line, the exit cap, cells, modes, gate classes (and `-`), states, a missing record for a promoted and a parked row, a failed, empty or numerical-exception verdict, the decision cap, a missing Default or By, an unsafe default taken
- **THEN** each change gives an error that names its cell, and the unchanged fixture gives none

#### Scenario: Notices, paths and the PR check
- **WHEN** the tests run the A1 notices, whole-word safe defaults, `overdue`, the docs-only path set, `--pr`'s firewall, change-branch and overdue cases, its arguments (`--branch`, `--body-file`'s `Exit:` lines, `--files`) and its no-op without an active sprint file
- **THEN** each gives the result BUILD-074 states

#### Scenario: The selection
- **WHEN** the tests select one active file, one active and one draft (also an old-form draft), a draft alone (with and without a queue row), two drafts and two actives
- **THEN** each passes or fails as BUILD-053 states

### Requirement: TEST-163 Spec-lint's sprint checks are tested on fixtures
Tier-A tests SHALL check BUILD-076 on fixtures (`xtask/src/fixtures/`) and in-memory files: each scenario's failure and its pass, the exemptions, a temporary repository read through spec-lint's entry point, and the repository's own `docs/routing.md` table.

Verify: A
Status: active
Source: Lead 2026-11-27, BUILD-076

#### Scenario: Each failure and each exemption
- **WHEN** the tests run the three byte caps (with a draft), a closed sprint, the old milestone form, the routing table (empty Check cell, a list, a loose numbered rule, missing columns, no section), the research header (a missing and an empty label, an older spike, a SPIKE-145-or-later title, a bad decision, a missing finding, a promotion with and without its review) and the diff check (a changed gate, a logged change, a State move, an added row, a malformed line, a new file, a draft)
- **THEN** each failure names its file and cell, and each pass and exemption gives no error

### Requirement: TEST-164 The sprint files' archive move on a fixture docs tree
Tier-A tests SHALL run BUILD-077 on a fixture docs tree: a closed sprint with a report and records, a sprint that is not closed, the old milestone form, and a move onto an existing file. A refused run SHALL leave every file of the tree unchanged.

Verify: A
Status: active
Source: Lead 2026-11-27 (the combined sprint process plan's item 7), BUILD-077

#### Scenario: A sprint not closed, then closed
- **WHEN** the fixture's `P3.md` says `Status: active, closing`, then `Status: closed`, and later `docs/archive/P3/P3-report.md` already exists
- **THEN** the first run keeps both files and says why, the second plans both moves, and the third is refused naming both paths with no file changed

### Requirement: TEST-162 The PR-body review lines on fixture bodies and paths
Tier-A tests SHALL check BUILD-075's table row by row on fixture bodies, commit lists and changed paths: each line missing, naming no commit of the PR, and present; a docs-only PR; a record, a promoting and a rejecting research package, a deleted and an archived record; the `Sprint:` line with no, the wrong and the active sprint; the active sprint found only in the sprint form; and every problem listed together with the active sprint's firewall refusal (`plan --pr`) on a fixture sprint.

Verify: A
Status: active
Source: Lead 2026-11-27 (the combined sprint process plan's item 6), BUILD-075

#### Scenario: A record PR
- **WHEN** a docs-only PR adds `docs/milestones/S1/E1-record.md` with no review lines, then with `Research-Review: READY <sha>` of a commit of the PR and `Owner-Look: yes (<date>, <sheet>)`
- **THEN** the first gives two problems naming the record, and the second none

### Requirement: TEST-165 A region of a regions file bakes and opens as a commit
A tier-B test (`oracle_region_bake`) SHALL write a regions file with one 2x2 land box, read it back, bake the box with `bake_entry` over the production base of a single-planet definition on a small layout of the production shape, and open the commit with `--commit`'s in-memory path (VIEW-069).
It SHALL check the derived states before and after the bake, and after a moved box, another layout and an item put into the world from an `--items` folder.
Tier-A tests SHALL also check the format's refusals, the shared box rule against `RegionSpec::check` in the production layout, and `bake-region`'s options and plan.

Verify: B
Status: active
Source: owner 2026-11-28 (S-Region-Authoring E1 gate), ag2 companion `EFF B` F6 (2026-12-22: moved multi-second region-bake test to tier B `oracle_all`), WDEF-019, BUILD-078

#### Scenario: End to end
- **WHEN** the box is baked and opened
- **THEN** its state goes `unbaked` to `ready`, the commit opens in memory with the bake's `base_id`, `bake-region`'s plan skips it and bakes it with `--force`, and the moved box, the other layout and the edited world each read `stale`

#### Scenario: The rule and the refusals
- **WHEN** every size of box is checked at the corners and the middle of each face, and one tile further out
- **THEN** each accepted box passes `RegionSpec::check` and each box outside the band is refused naming the solve margin

### Requirement: TEST-166 The editor's region boxes are checked headless
Tier-A tests SHALL drive `planet::regionedit` and `EditRuntime` headless: snapping and clamping against `check_box` at every face and band edge, place, move, resize and delete with the file reread, the refusals, the lines on the ground, and the Regions events in the panel rig.
A tier-A test SHALL bake a placed box with `bake_entry` on a small layout of the production shape and see its row go `unbaked`, `ready`, then `stale` after an item edit, with its open command.
A tier-A test SHALL check that the editor's inputs id for `--seed N` with `--items` equals `bake-region`'s.
A tier-B test SHALL bake two adjacent boxes in turn, open both together (VIEW-079), and see both drop out after an item edit.

Verify: A, B
Status: active
Source: owner 2026-11-28 (S-Region-Authoring E2 gate; D2), ag2 companion `EFF B` F6 (2026-12-22: moved two-region bake test to tier B `oracle_all`), VIEW-077, VIEW-079, TEST-165

#### Scenario: End to end headless
- **WHEN** the tests run in tiers A and B
- **THEN** every box the editor put passes `check_box`, the states follow the bake and the edit, and the editor's and the bake's inputs ids agree

### Requirement: TEST-167 The epic checks are tested on files and on the repository
Tier-A tests of `xtask/src/epiclint.rs` SHALL cover the shape (size, labels with and without a note, status words, the four outcome states and the refused ones), the Item link, the lifecycle both ways with an active, a closed and a draft sprint, an active epic with nothing left, a finished epic in `docs/epics/`, `plan`'s line per epic and `archive-milestone`'s moves.
A test SHALL run the checks on this repository's epics and sprints and see none, so `docs/epics/landform-erosion.md` passes as it is.

Verify: A
Status: active
Source: lead 2026-11-28 (S-Erosion-1 E5), BUILD-079, ADR 0131

#### Scenario: The repository's epic
- **WHEN** the checks and `plan` run on the repository
- **THEN** `landform-erosion` passes and `plan` prints its line

### Requirement: TEST-168 A region's identity holds the stage versions and the rivers flag
Tier-A tests SHALL check that `region_inputs_id` holds the version constants `region_stage_versions` lists (each equal to its stage's own), that raising any one moves the id, and that the fixture commit's bytes stay pinned while every version is as measured.
They SHALL bake the TEST-125 fixture with `rivers` off and check the scenario below, that rivers on keeps the identity it had before the flag, that `bake-region` takes `--rivers on|off` (BUILD-078), and that a commit of one mode is not `ready` for the other.
The editor tests SHALL bake two regions in the default mode (rivers off), open them together (VIEW-079) and see an editor asked for rivers open none.

Verify: A
Status: active
Source: lead 2026-11-28 (S-Erosion-1 E1), GEN-193, WDEF-019, GEN-177, BUILD-078, TEST-125, TEST-165
Detail: the entry `channel lines` is a frozen constant, `LEGACY_CHANNEL_LINES_VERSION`, until the next stage version change replaces it (the legacy chain that owned the version is retired).
- a version list that differs from the pinned one fails the pin test and names the versions and both hashes, so that every version raise re-pins in its own change.

#### Scenario: A stage changes
- **WHEN** one of the K5, H1 or K7 version constants is raised
- **THEN** every region commit of the world reads `stale` with no other edit

#### Scenario: Rivers off
- **WHEN** the fixture region is baked with `rivers` off and with it on
- **THEN** the first has no graph and no burnt channel, both are the same bytes at any thread count, and each commit is `stale` for the other mode

### Requirement: TEST-173 An F9 capture is no stall
The stall probe (VIEW-056) SHALL take the time an F9 capture spends writing the repro files and the screenshot (VIEW-024) off the frame's clock: a frame is a stall when its time without the capture reaches the limit, and the capture's phase keeps its time in the report.
Tier-A tests SHALL show a frame of 1,300 ms with a 1,100 ms capture is no stall, a capture beside 1,000 ms of frame work is, and nothing stays excluded in the next frame.
The files still are written (VIEW-024, its smoke test).

Verify: A
Status: active
Source: lead 2026-11-29 (side track 2; the owner's F9 reports: "plan refusals, sweep, repro files and the preview end" 1,051 ms), VIEW-056, VIEW-024

#### Scenario: The capture in a frame
- **WHEN** a frame holds a 1,100 ms F9 capture and 200 ms of other work
- **THEN** the probe reports no stall, and the phase list of a stall still names the capture's phase with its time

### Requirement: TEST-174 A bad preflight report path is refused before any setup
A preflight run (`test-render --scene preflight`, smoke or measured) SHALL check its `--out` before it asks for an adapter or sets up a world: a path that is not a directory is refused with `give a directory`, the directory is made, and `--out` absent writes no file.
The check SHALL be a pure option and file-system check, so the refusal does not depend on the machine's load.

Verify: A, C
Status: active
Source: lead 2026-11-29 (side track 2; status Tracked "Local test gpu worse": the refusal took 47 s under load against its 8 s limit), TEST-040

#### Scenario: A bad path
- **WHEN** a preflight run is given `--out report.json`
- **THEN** the run returns the refusal before the adapter is asked for, and the test of TEST-040 keeps its 8 s limit

### Requirement: TEST-169 The rivers default is checked
Tier-A tests SHALL check GEN-193: `RIVERS_DEFAULT` is false, a `bake-region` and an editor option set that name no mode have rivers off, the printed open line names `--rivers on` and no other mode, a region of a regions file baked with no mode has no channel graph and reads `ready` for off and `stale` for on, and a spec with rivers off keeps the identity of one baked with `--rivers off`.

Verify: A
Status: active
Source: owner 2026-11-29 (S-Erosion-1 D2), GEN-193, TEST-168

#### Scenario: The default
- **WHEN** the tests run
- **THEN** each statement of the requirement holds, and the editor test opens two regions baked with no mode without a flag

### Requirement: TEST-170 A coarse node draws the lake it covers
Tier-A tests of the water plan's lake masks SHALL cover a lake narrower than a coarse node's sample spacing (the samples whose footprints, widened by the dilation of REND-072, hold it are wet, none farther than half a spacing plus the dilation is), a node whose samples are one cell apart (each read at its nearest cell and the 2 cells round it), the face's outer edge, another lake's body and a dry node.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-1 side track), REND-065, REND-069; owner 2026-12-06 (S-Erosion-8 E4, option B), REND-072

#### Scenario: The narrow lake
- **WHEN** a 10-column lake lies between the samples of a 32-cells-apart node
- **THEN** the coarse node's mask is wet at the two samples whose footprints hold it, where the nearest-cell read made it dry

### Requirement: TEST-175 The look-compare tool on fixtures
Tier-A tests SHALL cover the command line (a variant's options, the refusals of BUILD-085, the `capture-stills` arguments (with and without `--ground-pack`), `variants.txt` and the step-row arguments), the difference panel and its numbers on synthetic stills, the composed sheet's layout, the sheets of the poses every variant has, `index.md`, and the step scale of `look-sheet --steps` on a crop store.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-2 E1), BUILD-085, TEST-158

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of BUILD-085 has an assertion that cites BUILD-085 and TEST-175, and no test needs a GPU

### Requirement: TEST-176 The side-track route and its section on fixtures
Tier-A tests SHALL cover the section's reading and its checks (the two lists, `none`, unique `S<n>` IDs, at most three open, a source and `no, because ...`, the states), the route (an open item admitted; a done, unlisted or missing one refused; the manifest, a named golden and a named constant refused; an unnamed golden and constant allowed), the constants a diff changes, `--diff-file`, and the section's cap outside the sprint file's 4,096 bytes.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-2 E2), BUILD-086, BUILD-076

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of BUILD-086 and of BUILD-076's side-track scenario has an assertion that cites its ID and TEST-176

### Requirement: TEST-180 The F9 sun is recorded and read back
Tier-A tests SHALL cover the sun line (its round trip bit for bit, the local hours and declination of a sun and a position rebuilding that sun, malformed lines refused with their text), the path file and the bundle carrying it and reading it back, a file without it reading as before, and a pose's `sun_from` reading a path file and a bundle and refusing what cannot give a sun. A tier-C test SHALL show that the window's F9 files carry the same sun line.

Verify: A, C
Status: active
Source: lead 2026-11-30 (S-Erosion-3 E5), VIEW-084

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of VIEW-084 has an assertion that cites VIEW-084 and TEST-180

### Requirement: TEST-181 The basin reads read all land, and X8 concave is registered
`planet_cache::basin_reads` SHALL read the closed basins of a window over all land of a box (share in basins, mean fill depth, basins deeper than 500 m, deepest depth) and check a candidate's basins against a reference's; removing a basin SHALL never worsen a read. `planet_cache::metric_calibration` SHALL calibrate a smooth valley field registered to the 814 m lattice (`Floor::LatticeValleys`, a defect at 0 degrees) and register X8 concave (`lattice_excess_concave_at`: X8 over the concave second differences, `d > 0`) with the band -1 to 0.19, over X8's cells, on the smooth, facet and lattice-valley floors, S0 a defect background.

Verify: A
Status: active
Source: Lead 2026-12-01 (S-Erosion-4 E1: the gate corrections before any E3 row; E3's gate: the basin reads, X8 by sign), BUILD-069, TEST-155, TEST-177, TEST-179
Detail:
- the fill: the priority flood of the grid with the border cells and every cell at or below 0 m as outlets (8 neighbours); the fill depth is the filled height minus the height. A basin is a connected set (8 neighbours) of at least 16 cells deeper than 0.5 m, over the whole window; a read counts a basin by its cells inside the box that are land (a height above 0). A non-finite height anywhere in the window gives NaN reads; so does an empty box or mask. A surface with no concave energy reads 0 on X8 concave.
- the reads: land share in basins; mean fill depth over all land of the box (0 outside a basin: a pit of fewer than 16 cells or of 0.5 m or less is none); basins deeper than 500 m (a basin whose deepest land cell in the box is deeper) as a count and as a land share; the deepest depth (of a basin). The deepened-basin check: a candidate basin's deepest depth minus the reference's deepest depth over the same cells; it counts when above the limit (500 m in E3's gate); the reference's depth is its raw fill depth over the same cells (0 where it has no fill, so a basin it lacks reads as its whole depth; a pit of the reference that is no basin still counts as depth).
- the old statistic, the p95 of the depth over the basin cells, is conditioned on the basin population: on the synthetic surface (a plain with 20 pits of 5 m, one of 50 m and one of 700 m) it reads 50 m, and 700 m after the 20 shallow pits are removed, while every read here holds or falls.
- sanity reads and reproduction are measurements, not tests. Reproduction on the explorer's M1 dumps (`cargo xtask heavy ./target/release/examples/basin_read.exe DIR [--main DIR2]`, S0 of the window dump, margin 1,600 L cells): main 25.19 % of the land in basins, mean fill depth 64.53 m, 152 basins deeper than 500 m on 19.06 % of the land, deepest 1,375 m; r4e 16.34 %, 25.10 m, 4 basins on 2.55 %, deepest 1,384 m, and no basin deeper than main's by more than 500 m (the worst excess is 327 m). A read depends on the solve window (S-Erosion-4 E2): rows are compared on one window.
- the valley field: parallel valleys `FIELD_SPACING_CELLS` = 24 cells apart (three lattice cells), the TEST-155 profiles and carve, their floor lines at the lattice cell centre (index 3.5 of 8) when they run along x; at the other angles they cross every phase. No zone is left out: the field is the surface under read. At 0 degrees every floor line has the same phase of the lattice, which X8 reads whatever the phase.
- readings (256 x 256, 101.802 m): X8 on the registered field 0.93 to 1.88 (above its bar 0.10); X8 convex 0.33 to 1.57; X8 concave 1.36 to 1.55; the same field at 22.5, 45, 67.5 and 135 degrees 0.010 to 0.019 on all three. X8 concave on the lattice-free surfaces (smooth floors, flat and fBm): 0.000 to 0.095; facet 3.00 on flat and 2.704 to 2.720 on fBm; S0 0.46 to 1.67. The band 0.19 is 2.0 times the fBm noise; a window of more cells has less.
- sanity reads of the gate windows (`x8_read`, the land cells of the box, S0 of the window dump, margin 1,600 L cells), X8 / convex / concave: main M1 0.610 / 0.532 / 0.675, R1H 0.739 / 0.671 / 0.788, R3B 1.107 / 1.136 / 1.065 (main reads outside the concave band on all three windows); r4e M1 0.057 / 0.022 / 0.105, R1H 0.126 / 0.060 / 0.208, R3B 0.619 / 0.584 / 0.635. r4e reads inside the concave band at M1 and outside it at R1H and R3B.
- determinism: integer hashing; `libm`; the fill compares heights and takes no transcendental; the test pins the CRC32C of X8 concave's readings on the fBm background.

#### Scenario: A pit fills to its spill level
- **WHEN** a pit of 1,000 m floor in a plain of 2,000 m has a one-cell channel of 1,600 m to the border, or to a sea cell
- **THEN** the floor's fill depth is 600 m, the channel and the plain read 0, and a non-finite height gives no depth

#### Scenario: Removing a basin
- **WHEN** each of 22 pits (20 of 5 m, one of 50 m, one of 700 m) is removed in turn, and the 20 shallow ones together
- **THEN** no read worsens, the deepened-basin check against the original counts nothing, and the p95 over the basin cells reads 700 m instead of 50 m

#### Scenario: A deeper basin
- **WHEN** the 700 m pit is dug to 1,300 m, and a new pit of 800 m is added where the reference has none
- **THEN** the first is 600 m deeper (counted above 500 m, not above 600 m) and the second reads 800 m

#### Scenario: X8 concave's calibration
- **WHEN** X8 concave is calibrated on the flat, fBm and S0 backgrounds
- **THEN** it passes: every smooth case reads inside -1 to 0.19, every facet case, every registered valley field and every S0 case reads outside it

#### Scenario: A smooth valley field on the lattice
- **WHEN** the valley field is read at 0 degrees and at the other four angles, on flat and fBm
- **THEN** X8, X8 convex and X8 concave read above their bars at 0 degrees (above 0.9, 0.3 and 1.3) and every one reads below 0.02 at the other angles

### Requirement: TEST-182 B + L window reads: relief, the rib band, X8 by sign on real terrain, the one-cell trench
`planet_cache::window_reads` SHALL read a B + L window dump over the land of its box: the 10 km, 2 km and 1 km relief p50 and p95 in floats, and the RMS of a wavelength band of a 256-cell crop, and the share of a band whose ribs run along a direction of the grid. `planet_cache::metric_calibration` SHALL calibrate X8 by sign on real terrain and on main's B + L, and a one-cell trench (`Floor::Trench1`) by its floor sharpness; a metric that fails stays reported (BUILD-069).

Verify: A
Status: active
Source: Lead 2026-12-01 (S-Erosion-5 E1: the B + L reads before any E3 row; D1 sets E3's bars from them), lead 2026-12-02 (the fine band's direction share; S-Erosion-5 D1 bar 8, owner 2026-12-02), BUILD-069, TEST-155, TEST-177, TEST-179, TEST-181
Detail:
- the dump (a tool, not a requirement: its output is measured in the results package): `bl_dump NAME FACE SEED I0,I1,J0,J1 OUT [--margin M] [--s0] [--base]` runs `region_front` with the margin (the solve window holds the region plus 2 M regional cells a side; 391 gives 1,402 cells, S0 converged: S-Erosion-4 E2), K7 on the region's tiles (rivers off, as the explorer's window dumps), and writes `final.f32` (B + L, 0.25 m counts), optional `s0.f32` and `base.f32`, and `window.txt` (`L window W x H`, `origin`, `box` of the region in dump cells).
- relief: the range (maximum minus minimum) of the heights in the square of `k` cells round a cell (window `[i - k/2, i + (k - 1)/2]`, clipped at the grid's edge), `k` = 98, 20 and 10 cells for 10, 2 and 1 km of the 101.802 m cell; p50 and p95 by linear interpolation over every 7th land cell (a height above 0) of the box in row-major order, in metres as floats. Read on the explorer's M1 S0 dump (`raw/window-read-explorer-m1-s0.txt`) it reproduces his 2,399 m and 3,046 m (10 km p50 and p95); a measurement, not a test.
- the band: the RMS of the part of a 256 x 256 crop whose wavelength `n / |k|` lies in `[lo, hi)` cells, from the Hann-windowed (product of two 1D windows, mean square (3/8)^2) power with the crop's mean removed, by Parseval: RMS^2 = band power / (n^4 (3/8)^2). The fine band is 2.5 to 6.5 cells (250 to 660 m). The reads of S-Erosion-3 E1 divided by 3/8 and so read 1.633 times too low; its shares and ratios are unaffected. At spot 3555 main's B + L reads fine 4.479 m (4.44 m from that package's 2.72 m, corrected).
- X8 by sign on real terrain (GLO-30 N40 W078 at about 93 m, the 256-cell crop `glo30-n40w078-256.f32`): the smooth valleys read inside every band (X8 0.043 to 0.059, convex 0.078 to 0.091, concave 0.100 to 0.116) and the 4 m facet of TEST-177 reads inside them too (X8 0.046 to 0.062, convex 0.110 to 0.138, concave 0.068 to 0.086): the calibration misses its defect. A facet of 8 m reads X8 0.056, convex 0.242, concave 0.177 (inside); of 16 m 0.121, 0.509, 0.428 (outside). On main's B + L at the S0 fixture's place (`bl-main-r1h-256.f32`) the smooth valleys read outside every band (X8 0.21 to 0.26, convex 0.48 to 0.55, concave 0.49 to 0.56): the crop carries the lattice. X8 by sign stays registered on S0 (TEST-177, TEST-179, TEST-181) and is reported on B + L.
- the one-cell trench: `Floor::Trench1` (the sharp V floor and a 6 m notch on the axis's 8-connected raster cells, whatever the profile; a defect at every angle). `floor_sharpness_at`: the median over the mask's floor cells (a cell whose best-direction `g1` exceeds 3 m) of `S = 2 g1 - g2` (`g1`, `g2` the rise to the mean of the heights one and two steps either side, the direction of the largest `g1` of the four grid directions); for a V with linear walls of `a` m a cell it is the notch minus `a` times the kink's offset from the cell centre (0 for a kink on the cell: `a` is 12.2 m in the harness, so an offset kink reads down to -6), about -5 across a one-cell rounded floor along an axis and down to -10 across a diagonal step, +6 across the notched V on a cell. On flat and fBm the smooth valleys read -8.0 to -1.6 and the trench 1.0 to 4.4 (band -1000 to 0: passes); no single band passes across TEST-155's backgrounds: on S0 the trench reads inside the smooth band at every angle (-5.7 to -11.4: it misses its defect), on the B + L crop the trench reads above the smooth valleys at every angle (1.5 to 3.7 against -4.5 to +0.64) but the smooth cases read outside the band at 0 and 67.5 degrees (not angle-invariant), on real terrain the smooth valleys read up to +0.73 and the trench down to -0.67. It stays unregistered. The trench compared is the sharp V floor with a 6 m notch against the smooth floors of TEST-155 (a one-cell point floor and a one-cell rounded floor); a V with a 2.5 to 3 cell floor is not calibrated, and the notch is a free parameter, not main's measured groove.
- the direction share (S-Erosion-5, D1 bar 8): the share of the band's windowed power whose ribs run within 20 degrees of a direction, in the crop's grid frame (0 along +x, y down; a rib runs across its wave vector: angle `atan2(kx, -ky)` mod 180). `axis_share`: the larger share of the two grid axes (ribs along x, along y); `lattice_share`: the largest of the axes and the diagonals (0, 45, 90, 135). An isotropic field puts 0.222 in each window (hashed noise reads 0.19 to 0.26); a comb along an axis or a diagonal reads 1; no band energy reads 0. `window_read` prints it for the spot's 256-cell crop (at nine angles) and over the box's non-overlapping 256-cell crops that lie wholly on land (median, p10, p90): a dump has no valley zone (rivers off), so the cells left out of the read are the sea's.
- the comb (`Floor::Comb`, a defect at every angle): the smooth floor plus a sinusoid of 4 cells and 6 m amplitude along x, everywhere; read as `LatticeShare` (band 0 to 0.30, the lead's target) on a 64-cell crop 70 cells from the valley's axis, across it (out of the valley's zone). On flat and fBm the comb reads 1.00; on S0 0.92 to 0.99; the smooth cases read 0 on flat, 0.41 to 0.57 on fBm (its lattice noise is axis-aligned), 0.39 to 0.53 on S0 and 0.32 to 0.67 on the GLO-30 crop; the comb reads 0.37 to 0.47 on the GLO-30 crop (the terrain's own fine band, 6.3 m, hides it). The calibration (the 64-cell read; the 256-cell reads of the dumps have more bins) fails (not angle-invariant): the share is a reported read with 0.30 as the target, a reduction from main's 0.324 at the spot and not a realism bar (`unregistered()`).
- measured, not tests (`spikes/b-plus-l-reads/results/results.md`): at spot 3555 on main's alpine B + L the dominant grid axis' share is 0.186 and the lattice directions' 0.324 (the comb runs at about 40 degrees in the grid frame, from the spot's grid bearings 78.7 and 0 in `stage-attribution-3555/results/raw/spot-geometry.txt`: 0.332 within 20 degrees of 40; S-Erosion-3 E1's 36.6 % in `raw/anisotropy.txt` is the owner-frame read at bearing 43.5 through the exact Jacobian, not reproduced here); GLO-30 (124 land crops of 256 cells, 19 tiles): axis share p50 0.264, p90 0.353, lattice share p50 0.294, p90 0.394.
- main's reads (nine dumps, `spikes/b-plus-l-reads/results/results.md`): the values are measurements, not tests.
- determinism: integer arithmetic on indices, `libm`; the test pins the CRC32C of the band readings of a hashed crop.

#### Scenario: Relief of a square
- **WHEN** the relief is read on a ramp, a bump on a plain, and a box with sea or a NaN height
- **THEN** a ramp of 2 m a cell reads 2 (k - 1) m inside and a clipped range at the edge, the bump's squares read 100 m, percentiles interpolate between ranks and are floats, and a box without land or a NaN height reads NaN

#### Scenario: The rib band
- **WHEN** a sinusoid of 4 and 16 cells wavelength and 3 m amplitude along x or y, and a ramp of 10 m a cell, are read in the band 2.5 to 6.5 cells, and two band waves are added
- **THEN** the first reads 3 / sqrt 2 within 2 %, the others below 0.05 m, the sum reads the root of the summed squares within 3 %, and a NaN height reads NaN

#### Scenario: X8 by sign on real terrain and on B + L
- **WHEN** X8, X8 convex and X8 concave are calibrated on the GLO-30 crop, and on the B + L crop, and the facet is swept on the GLO-30 crop
- **THEN** each misses its defect on real terrain (the smooth cases inside), reads its smooth cases outside on the B + L crop, and the facet is outside the three bands from 16 m and inside them at 8 m

#### Scenario: Where the ribs run
- **WHEN** a sinusoid along x, along y and along a diagonal (wave vector (40, 40) cycles), integer-hashed noise, a flat surface and a NaN height are read in the band 2.5 to 6.5 cells
- **THEN** the sinusoid along x reads 1 at 90 degrees, along y 1 at 0 degrees, the diagonal 1 at 135 degrees and under 0.01 on the axes, noise reads 0.19 to 0.26 in each window, a flat surface 0, a NaN height NaN

#### Scenario: The comb on the harness's backgrounds
- **WHEN** the lattice share is calibrated on flat, fBm, S0 and the GLO-30 crop with the comb floor
- **THEN** the smooth flat cases read 0, the comb reads 1 on flat and fBm and above 0.9 on S0 and 0.37 to 0.47 on the GLO-30 crop, the smooth cases of fBm, S0 and real terrain read above 0.30 (it is not angle-invariant), and it is in `unregistered()`

#### Scenario: The floor sharpness
- **WHEN** the floor sharpness is read on a V of 12 m a cell, the same V with a 6 m notch, a rounded floor, and on flat and fBm and on real terrain
- **THEN** it reads 0, 6 and about -5, passes on flat and fBm with the band -1000 to 0, does not pass on S0, B + L or real terrain, and is in `unregistered()` and not in `registered()`

### Requirement: TEST-183 The lake rim read finds a lake whose rim lies under its level
`planet_cache::lake_rims` SHALL read, over a grid of `B + L` and a lake label per cell, the rim of each lake (the dry cells with a wet cell of the lake among their 8 neighbours) and report each lake whose lowest rim cell is more than `RIM_EPSILON_M` under its `level_m`, with the lake id, the cell and the depth below the level. The rim cells in the H1 cell of `spill_id` of a lake that overflows are excepted. `commit_rims` reads a commit's box. The report counts apart the cells under the level that lie on a K7 channel; the bar stays on all cells.

Verify: A
Status: active
Source: Lead 2026-12-01 (S-Erosion-5 E2: lake rims against their levels; K5 and K7 see one surface) and 2026-12-02 (the river-mouth split), REND-069, GEN-167, REND-059
Detail:
- the epsilon is 0.25 m, one step of the stored L's grid; the mask is decided on the stored surface and the read sees it rounded to that grid
- the rim is the neighbourhood of the water mask's ring (8 neighbours); a cell between two lakes is a rim cell of both and is judged against each level; a cell outside the grid is not read; a height that is not finite is counted, not judged
- a label the lake table does not list fails the read, naming the lake; the spill cell is read from `spill_id` as the column in the low half and the row in the high half modulo the H1 cells of a face (TEST-211): the plane grid of a region commit and the compact grid alike
- one report entry per lake (its lowest judged rim cell), in the order of the lake ids; the report also counts the judged rim cells under the level, the excepted cells and the tightest rim less its level
- `commit_rims(lakes, base, face, tiles, ratio)` builds the grid from the tiles' stored change plus `base` at the cell centre, the tiles' lake masks and the six basin tables; a tile the commit lacks reads as no height and no water
- a cell is on a K7 channel when it lies within one cell and half the trench's width of a segment of a channel of the commit's graph (`ChannelReach`; the trench width as the drawing takes it (REND-059): `trench_width_cells` at the larger discharge of the segment's ends, at least one cell); `lake_rims_with` takes the predicate and gives each violation `under_on_channel`; a commit with no graph (bake `--rivers off`, the default) has none and the count is 0; `lake_rims` is `lake_rims_with` without one
- after GEN-206 (S-Erosion-7 E4, 2026-12-04; the bench re-baked with it, rivers off, seed 14): rim cells under the level alpine 0, hills 0, piedmont 0, coast 0 (from 117, 168, 90, 602), the tightest rim +0.00 m; `lake_rims` also counts the flat-dry cells of TEST-190
- sanity read on the 4-region bench (`cargo xtask bake-region --seed 14 --regions FILE [--rivers on]`, then `cargo run --release -p planet-cache --example lake_rims -- --seed 14 --regions FILE [--rivers on]`; main 77231386a for rivers off, 91f2da558 for rivers on, baked 2026-12-02). Lakes under their level of lakes with a rim, rim cells under (of them on a K7 channel), worst depth. Rivers off: alpine 3 of 4, 117, 14.54 m; hills 1 of 1, 168, 46.74 m; piedmont 2 of 2, 90, 18.93 m; coast 25 of 28, 602, 3.53 m. Rivers on: alpine 3 of 4, 122 (34), 14.54 m; hills 1 of 1, 201 (66), 148.38 m; piedmont 2 of 2, 40 (17), 7.39 m; coast 25 of 28, 370 (135), 3.10 m. Main does not pass in either mode: its lakes are cut at a block edge (hills, rivers off: the water ends at a straight line with ground 105 to 150 m beyond a level of 150.77 m) or float above the sea; about a third of the cells under with rivers on lie on a channel. These numbers are the baseline a candidate is read against; they are a measurement, not a test.

#### Scenario: A lake whose rim stands at its level
- **WHEN** a lake of 10 x 10 cells lies in a plain at its level
- **THEN** its rim is the 44 cells round it and the read reports nothing

#### Scenario: A lowered rim
- **WHEN** one rim cell is lowered 3.5 m under the level, or several by different depths
- **THEN** the read reports the lake once, with its id, the lowest cell and the depth below the level; at 0.25 m under the level it passes and 0.0625 m more fails

#### Scenario: A spill cell
- **WHEN** the lowered rim cell lies in the H1 cell of the spill of a lake that overflows
- **THEN** it is excepted and counted; a lowered cell elsewhere, or in the spill cell of a lake that does not overflow, fails

#### Scenario: A baked commit
- **WHEN** the writer's fixture is baked without K7's rim floors, whose lake of 450 m lies over land of 300 m or less
- **THEN** `commit_rims` reports that lake by its id with a depth of 100 m or more, and every judged rim cell is under the level

#### Scenario: A baked commit with floors
- **WHEN** the same fixture is baked with the floors (GEN-206)
- **THEN** `commit_rims` reports no lake under its level and the tightest rim stands at least 0.25 m above it

### Requirement: TEST-184 LOD height bounds hold every height of a cap and are tight on the bench
The `bound_read` example SHALL read, over the cap of random tiles of a bench of baked regions, the field's `height_bounds` against the heights sampled in it, per region and level, and the leaves the plan holds back (`capped`, ADR 0074) over random near-ground poses; `--contain N` checks a grid and N random points of every cap, and `--replay BUNDLE,...` plans the poses of the owner's repro bundles over the same field. Every point of a cap SHALL lie in its bound (levels 13 to 22). The bound range over the sampled range, the coast's excess, the held-back share and the replayed poses SHALL meet the bars below.

Verify: A
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E4: containment on every bench tile, tightness against today's) and 2026-12-03 (the bars), GEN-203, LOD-008, LOD-012, BUILD-069

Detail:
- the bars (lead 2026-12-03, from main's baseline): at level 20 the bound range over the sampled range at most 10 at p50 and 30 at p95 on alpine, hills and piedmont; the coast's bound range at most 2 m plus the sampled range at p50 and p95; of 100 poses 2 m to 1 km above the ground the share with a capped leaf at most half of main's (alpine 45 %, piedmont 31 %, hills 19 %, coast 15 %);
- the bench is the four regions of S-Erosion-1 (alpine, hills, piedmont, coast) baked by main for S-Erosion-2 (`regions.toml` with `regions/<name>` commits, rivers off, seed 14); the example opens them as the viewer does (`WorldTerrain::open_regions_in_memory`, `.bounding_water()`); 300 tiles a region and level from random places of the region's box, a tile whose sampled maximum is under the sea skipped; the ratio counts tiles whose sampled range is at least 1 m; the poses take the window's LOD parameters (cells 32, tau 3 at 720 px, finest level 22);
- main 77b343dc1 (baseline, 2026-12-03): level-20 bound over sampled range p50 / p95 alpine 80 / 308, hills 77 / 123, piedmont 74 / 159; coast bound range 43 m / 83 m over 0.1 / 0.3 m sampled; with the cap shrunk to a ten-thousandth of its radius the bound stays 156, 16, 77 and 40 m wide (a floor of the layer's pyramid nodes and of the pin's reach, not of the cap); poses with a capped leaf alpine 89 %, hills 37 %, piedmont 61 %, coast 29 % (8,957, 3,127, 4,908 and 2,096 capped leaves);
- E4's change (GEN-203, 1,000 tiles a region at level 20): alpine 8.5 / 20.5, hills 6.1 / 8.6, piedmont 7.5 / 17.5; coast bound 0.8 m / 2.0 m over 0.1 / 0.3 m sampled; poses with a capped leaf alpine 19 %, hills 0 %, piedmont 8 %, coast 0 %; 0 of 3,573,600 points of caps outside the bound at levels 13 to 22 (60 tiles a level and region, 1,489 points a tile);
- the replay (lead 2026-12-03, the owner's rule "replay is enough"): the poses of `frame-5545` (216 to 545 m above the ground) and `frame-10584` (68 to 216 m) of the owner's flight of 2026-12-03 plan with no capped leaf and no tile too steep to morph; the recorded plans, on the code that flew (the plan hashes match it), held 69 and 71 leaves back, with 461 and 286 tiles too steep to morph (levels 16 and 17; level 19);
- tier A: `tests/runtime_layer.rs` (the contract of GEN-203 on a synthetic bake and layer: caps of 1e-7 to 1e-3 rad, at face edges and a cube corner, hold every height and nest; the tight layer range is inside the pyramid's and narrow; the squares of a cap hold it, carry the interpolant's weights and nest across a cell line; the pin's hull holds every centre a box of up to 4 cells reads and is refused beyond; caps of 0.35 to 1.9 cells hold every height and nest, and a cap of 0.6 to 1.27 cells is at most 0.8 of the width main (f04338221) had on that world, the median of any cap under a quarter of the global range (the test's own constants); the slope constants of the cubic reads hold on adversarial stencils, the C1 base's in `global.rs`).

#### Scenario: Random caps over a synthetic world
- **WHEN** caps of 1e-7 to 1e-3 rad are bounded over a synthetic bake and layer, with caps inside them
- **THEN** every height sampled in a cap lies in its bounds and the inner bounds lie in the outer's within `MONOTONE_SLACK_M`

#### Scenario: The owner's replay (a recorded read: the bundles are the owner's F9 files)
- **WHEN** `bound_read --replay` plans the poses of `frame-5545` and `frame-10584` over the bench regions
- **THEN** no leaf is capped

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** `bound_read` runs over the four regions at levels 13 to 22
- **THEN** no point of a cap lies outside its bound and the level-20 ratios and the held-back shares are those above

### Requirement: TEST-190 Lake rims are sound on the bench and no floored cell is below its floor
On the four-region bench baked rivers off, TEST-183's read SHALL report no rim cell under its level (spill cells excepted), every cell K7 floored (GEN-206) SHALL stand at least 0.25 m above its lake's level, and the 10 km relief SHALL stay within 5 % of main's.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E4: no sub-level rim notch; no bar on the flat-dry count, 08:26), GEN-206, TEST-183; lead 2026-12-04 22:55 (the lift of the floor is read: the owner's frame-1675)
Detail:
- the bench is the S-Erosion-6 one (`regions.toml`, `cargo xtask bake-region --seed 14 --regions FILE --rivers off`); main is its bake before GEN-206 (`lake_rims` and `relief_read` read both)
- the 10 km relief is the p50 of the height range of the 98 x 98 cell blocks of the region's box whose cells are all land (`relief_read`; 805, 890, 935 and 181 blocks): main alpine 941.0 m, hills 108.1, piedmont 543.4, coast 48.9; with GEN-206 (floors that bind, version 2) 941.0, 108.1, 543.4, 48.9 (equal to main's)
- with GEN-209 and GEN-210 (version 3) the 10 km relief p50 is 931.0 m over 918 alpine land blocks, 108.1 over 890, 543.4 over 935, 27.2 over 512 coast blocks: alpine and coast gain land blocks (the sea floor lifts blocks that held cells under the sea) and over the blocks that are land in both bakes the p50 equals main's (941.0 and 48.9 m); the rim counts below are unchanged
- the rim read with GEN-206 (`lake_rims`): rim cells alpine 1,975, hills 78,154, piedmont 15,687, coast 16,532, none under its level, the tightest rim +0.00 m (the spill cells excepted, alpine 20 and coast 95). The lift of the floor (a diagnostic read of the frame-1675 window of the alpine bench, against the same bake with the floors off, which is the pre-GEN-206 bench bit for bit in L): 59 of the window's 2.36 M cells change by more than 0.25 m, all upward, median lift 3.25 m, max 15.00 m (6 cells over 5 m, each of them under its level before: the largest stood at -9.53 m under a level of 5.00 m); version 1 of the rules changed 2,463 cells (1,997 up, 466 down), median 1.50 m, max 53.0 m. A lifted cell is the depth of K7's result under its floor and no more; version 1 of the rules froze floored cells at their start surface and lifted cells by up to 53 m where the floor did not bind (the owner's flight, frame-1675)
- the flat-dry cells are reported, not barred (`flat_rim_cells`: a judged rim cell within the epsilon of its lake's level; `flat_bowl_cells`: a cell of the bowl mask that is not wet, within the epsilon of its bowl's lake level): main rim / bowl alpine 176 / 224, hills 1,331 / 1,538, piedmont 262 / 274, coast 2,928 / 3,571; with GEN-206 178 / 221, 1,407 / 1,422, 261 / 269, 2,828 / 3,422; with GEN-209 and GEN-210 178 / 298, 1,407 / 1,427, 261 / 271, 2,828 / 4,462 (the bowl cells GEN-209 adds are dry under the level: the flat bowl count rises). All the flat rim cells lie in a lake's zone, 0.000 to 0.250 m above the level: the shore of gentle ground, which the longer wet shore (the bowl cells under the level are water) lengthens
- tier A: `tests/bake_k7.rs` (a floor binds only where K7's result is under it: no floor, and a floor under K7's result, are K7's bits; a bound cell is its floor; a river through the floor keeps its cut; two tilings), `tests/bake_water_mask.rs` (the wet rule of the cell alone, any partition), `tests/lake_rims.rs` (the fixture baked with floors: no rim under the level, the tightest rim 0.25 m or more above it; baked without, the lake is reported) and `tests/l_writer.rs` (the floor of `rim_floor`: the margin, a zone cell, the spill cell, the greater of two lakes; a floors-off bake is under other keys)

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is re-baked with GEN-206 and read with `lake_rims` and `relief_read`
- **THEN** the rim cells under the level are 0 in every region, every floored cell is at least 0.25 m above its level and the 10 km relief p50 is within 5 % of main's

### Requirement: TEST-185 The bowl is stored with the lake mask and the CPU field answers it under the live surface
Tier-A tests SHALL cover the bowl from the bake to the commit's reader (GEN-163, GEN-167, STRM-081): the producer's list, the tile's footprint, the section's round trip and refusals, and the reader's `bowl_at`. The viewer's `LiveLakes` serves the bowl whole to the water pass (REND-065, TEST-194); the bowl lives in the codec-4 store.

Verify: A
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E5), lead 2026-12-03 (E5 follow-up: the render reads the live flood, TEST-187), lead 2026-12-05 (the regression of #1818: the bowl is served again, TEST-194), GEN-163, GEN-167, STRM-081, TEST-183
Detail:
- tier A: the CPU water field answers a source's cells under the live surface: a dug bay is wet, a raised island dry, ground under the level outside the source is not the lake's, and with no surface the baked water; the bowl of a tile is the footprint of the lake's water, ring and basin H1 cells, the tiles of a partition agree, the wet cells lie in it; the section with a bowl round-trips and is refused when a wet cell is outside it or it is not canonical; the producer lists the basin cells that are not water with the lake's index; a commit answers `bowl_at` with the water and the dry basin cells and `lake_at` as before, and a commit without a bowl answers the water for the bowl
- the shore margin (owner, 2026-12-02; its rim-notch clause superseded by the lead, 2026-12-05 and 2026-12-06, owner's frames 23074 and 34611, GEN-209): the bowl reaches 8 cells (one H1 cell) past the label over dry cells at or above the level; a rim notch under the level beyond the label stays out of the bowl and dry unless it joins the water or the lake's bowl closes round it; the margin is the same in every tile of a partition
- rivers off only (the raster burn is deprecated, owner 2026-12-02): the bench and the tests bake and read without rivers; the existing rivers-on tests stay green, none is added
- the L codec is 4 and the reader also reads codec 3 (a commit baked before the bowl opens and reads its bowl as its water); the lakes' version stays 1; `PINNED_VERSIONS` of the region-bake fixture and its two hashes were measured again with the codec
- the rim read (TEST-183) reads the wet mask and the basin tables only: on the 4-region bench baked rivers off its numbers equalled the baseline before GEN-206 (alpine 3 of 4 lakes, 117 cells, 14.54 m; hills 1 of 1, 168, 46.74 m; piedmont 2 of 2, 90, 18.93 m; coast 25 of 28, 602, 3.53 m) and are 0 cells under the level with it (TEST-190)

#### Scenario: The bowl bake
- **WHEN** a region is baked with the bowl
- **THEN** every wet cell lies in its lake's bowl with its label, `lake_at` answers what it answered before, and `bowl_at` answers the lake over the dry cells of its basin

### Requirement: TEST-186 The viewer's overlay text, label and F9 fields are asserted
Tier-A tests SHALL cover VIEW-085: the overlay's lines, the window title, the label's choice, F2, the key table's row for F2, the bundle's `label` and `branch` lines, the build information and the files F9 writes.
No golden image of a sprint view is made.

Verify: A
Status: active
Source: owner 2026-12-03 (S-Erosion-6 side track S2), VIEW-085
Detail:
- the overlay's lines for a label, a build, statistics, an altitude, a readiness summary and a notice: each field present, the build commit cut to nine characters, `+dirty` and `unknown` shown, a missing gpu time and a missing report said, a long status wrapped with no part lost;
- the window title with and without a notice, in its short and its long form;
- the label's choice: `PLANET_LABEL` over `PLANET_SPIKE_O3_LABEL` over `main`, blank values unset, inner white space joined;
- F2 toggling the overlay and no other switch, the key table listing F2 and the key handling taking it (VIEW-081);
- the bundle's `label` and `branch` lines round-tripping, a bundle without them reading as before, half a stamp and a bare line refused;
- the build information being the compiled-in one (the crash commit equals it; no git is asked at run time), and the font having the glyphs of an overlay line;
- F9's files: the clean scene written, the scene with the lines drawn in written second, the notice naming both, a failed clean write leaving no second file; the lines drawn only in the top left.

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of VIEW-085 that a test can reach has an assertion that cites VIEW-085 and TEST-186; the egui drawing and the real window's title are a look at the viewer

### Requirement: TEST-187 A dug bay floods from the lake through the editor's edit path and the tint is the sea's level
Tier-A tests SHALL cover the live flood (GEN-204) on synthetic lakes and the terrain shader's one tint rule (REND-070); a world test (`tests/lake_flood_edit.rs`) SHALL take an edit through `WorldTerrain::set_definition`, `refresh_flood`, the water plan's `forget` and the next plan over the world's field; a tier-C test (`gpu_water`) SHALL render a bay and an island through the flood and the tint against the water pass.

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up; the owner's frames 4604, 11912, 19035), lead 2026-12-05 (the regression of #1818), REND-065, REND-070, GEN-204, TEST-185
Detail:
- tier A, the flood: a bay dug into the bank floods from the lake's edge through the edited cells and an unedited notch beside it stays dry; a pit the lake does not reach stays dry, and so does ground the edit left above the level; the flood is the same for the discs in any order and covers a face dug everywhere; a flood stops at its caps and says so; a bay dug across the edge of a face floods on the neighbouring face; a lower lake does not keep a higher one from flooding a channel above its own level; `LiveLakes` serves the baked water, the flood and the bowl whole, counts the changes of the flood, and drops it with the edit
- tier A, the plan (`water_lake`): a lake node over the source is planned where no sample is baked wet and its mask is the source's cells; an edit makes the plan forget the named tiles only; the liquid of the source is the sea's
- tier A, the shader and the poses file: both lit fragments tint by the height above the sea's level and the tint paths read no water record or lake mask (REND-070; only REND-092's lake term reads them, under `water_wet`); the terrain shader's head declares the records once; `[place] items_from` is parsed and refused naming the key when it is not a file name
- the world test: a world with a stub lake (a disc of baked water at a level over the ground): before an edit the bank, the bay's cells and the untouched ring are dry; after a dug hollow the bay is wet through the world's water field and the plan's masks gain wet samples, the untouched ring stays dry; a ridge raised across the bay's channel dries the bay and the plan's masks lose wet samples; taking the ridge back floods it again; an island raised in the water dries; taking the edits back dries the bay; a world that opens with the items in its definition gives the same lakes as an edited one; with no item the live and the baked surface agree and nothing floods
- tier C, the flood: the unedited scene's water, then a bay of 1.5 km radius and 1,500 m depth whose disc reaches the shore: without the edit in the flood list the water is unchanged, with it the water grows by at least 40 px and keeps every pixel it had; a bay 9 km away is not reached; an island of 900 m radius raised 4,000 m removes at least 40 px and adds none
- tier C, the tint: see TEST-194 (every pixel the water pass draws no water on is the pixel of the frame without the water plan)
- replays (the owner's look rule, 2026-12-03: "Replay is enough"): `capture-stills` with `[place] items_from = "<F9 bundle>"` over the bench shows frames 4604 and 11912 flooded with the sea-level tint (REND-070), and 19035 as it was

#### Scenario: A dug bay and a raised island
- **WHEN** a bay is dug into the bank next to a lake and an island is raised in the water
- **THEN** the bay floods from the lake, ground the lake does not reach stays dry, the island dries, and the ground tint is the sea level's everywhere

### Requirement: TEST-188 The frustum cut keeps the water of a deep lake in view
Tests SHALL cover REND-071: the node selection over a field that names a lake's level and over one that does not, the world's cut level over its lakes and its flood, and the lit water pass over a deep lake seen from above.

Verify: A, C
Status: active
Source: Lead 2026-12-04 (E3: the owner's `decision: E3 = water over masked ground`), REND-071, LOD-012, GEN-204
Detail:
- tier A, the selection (`frame/tests/lake_cull.rs`): a camera 170 m over a lake whose bed lies 140 m under it looks 12 degrees down: every pixel of the lowest rows whose ray meets the water lies in a selected tile when the field names the lake's level, and some do not when it names none; a lake far from the view changes the selection by nothing
- tier A, the lakes: a channel dug 12 cells out from a lake's edge names the lake's level at its far end and none beside it, and none again once the edit is undone (`lake_flood`); the cut level of a field with lakes nests over random nested caps, wide ones included, and over caps on a face edge, a cap that reaches a lake across the edge between two of its rim points included (`bounds_monotone`); the mask tile's level memo equals the cells' maximum and the box query equals a scan (`cache/tests/lake_read.rs`)
- the world test (`app/tests/lake_flood_edit.rs`): the viewer's world names a lake's level at the lake's centre, inside and on its shore and for a cap wider than the lookup's reach, the sea's elsewhere, and a world with no lake names the sea's level everywhere
- tier C (`gpu_water`): a deep lake seen from above with the class view: every pixel of the lowest quarter of the image whose ray meets the lake is water when the field names the level, and some are not when it names none
- replay (the owner's look rule): frame-25415 over the bench shows water down to the bottom of the frame and no node-aligned edge

#### Scenario: A deep lake from above
- **WHEN** the frame of a camera over a deep lake is planned and drawn with the lake's level named and unnamed
- **THEN** the named plan draws water over every pixel that sees the lake and the unnamed one does not

### Requirement: TEST-189 The smoothed read, its water halo and its bounds are asserted
Tier-A tests SHALL cover GEN-205: the kernel read, the halo's weights and memo, the field away from water and beside a lake, its continuity, its bounds over steep ground and its batches.
No golden image is made.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E1), GEN-205, GEN-187, GEN-188, GEN-203, S-Erosion-6 D1 bars 1 to 4 and 6
Detail:
- the kernel read reproduces a plane, lies in the range of its 16 cells, has no step across a cell line and its slope is at most the largest touching difference;
- a cell weighs 0 within 3 centre distances of water, 1 from 6 and 1 with no water in reach, adjacent weights differ by at most 0.5, a block is all ones with no water and equals the cell weights with some, and the memo makes a block once, keys it by the field and keeps nothing of a failure;
- away from water the field is the band plus the faded smoothed change, and a cell centre the base plus it; on a lake and its 1-cell ring it equals the plain field bit for bit (D1 bar 4, measured on the half-cell grid and reported by cell distance), from 8 cells out the smoothed field;
- no step across the ramp, a cell line or a cube edge; every height of the checkerboard layer of +-100 m cells beside a lake lies in the bounds of caps of a tenth of a cell to a few cells; a batch equals single reads on 1 and 8 threads;
- a dry plain 30 and 40 m above the sea weighs 1 at a sea of 0 and of -200 m and one at the sea weighs 0 (the wet margin is the field's own pinned detail, not the legacy terrain's);
- the keys of a plain field are one whatever halo it was given and in whatever order of the calls, and a smoothed one's follow the lakes;
- a block far above the sea with no lake costs no wet test, and one over a source that cannot certify and one at a shore are made in full;
- the certificate's weights equal the per-cell test's bit for bit over plains from the sea to far above it, with and without the relief channels (the plain test picks places of low landform, as a coast is);
- a commit's lake source never certifies a box that holds a wet cell, over every box of a probe grid;
- a cell beyond a small face's edge is read at the clamp;
- the rim of a bowl across a cube edge is wet: three cells in from it on the neighbouring face the weight is still 0;
- a block within 7 cells of a face edge is made in full, and no weight is made under the sea or where the two reads agree bit for bit;
- a full memo starts a shard over and a block made again has the same bits, and so does the slope factors' memo;
- the water halo refuses `LiveLakes` in place of its base, and a tile that holds bowl cells is never certified lake free;
- a floored rim beyond a bowl 2 cells wide is drawn at or above its lake's level (the bowl and its rim are wet), and the water halo refuses a lake mask on another grid than the layer's;
- the falsifier of the wet estimate, tier A: the count of pixels that are wet by a direct read (the plain surface at or under the sea, or a baked lake cell) and have a halo weight over 0 is 0 over synthetic cliff coasts (a wall of 5 to 300 m straight into the sea at the production geometry);
- the falsifier of the wet estimate, reported evidence and not a tier: the same count over a random sample of each of the four bench regions (`e1_bars`, in the PR body);
- in the viewer: a bay and a long channel dug in and beside a lake leave the smoothed height at the shore the plain height and the flood, the tint and the water agreeing (the flood is decided on the drawn surface).

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of GEN-205 that fixes a result has an assertion that cites GEN-205 and TEST-189

### Requirement: TEST-192 The companion route (`ag2/*`) on fixtures
Tier-A tests SHALL cover the companion route (BUILD-087): cold-zone `ag2/*` PRs admitted during an active sprint with or without a side-track section; hot engine crates, `*.wgsl`, `docs/status.md`, `docs/milestones/`, `docs/tools/stages/manifest.txt`, `tests/goldens/`, and `Stage versions:` constants refused; `Sprint: companion` accepted on `ag2/*` only while `change/*` rejects it; review stamps (`Verifier:`, `Spec-Guardian:`, `Numerics:`), R/P exits, open/closed side-track routing, `.agents/` docs parity, and the overdue rule preserved.

Verify: A
Status: active
Source: owner 2026-12-04 (Option A; routing rule 20), BUILD-087, BUILD-074, BUILD-075

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of BUILD-087 has an assertion in `xtask/src/sprintfile.rs` or `xtask/src/prbody.rs` that cites BUILD-087 and TEST-192

### Requirement: TEST-193 Per-cell and quadtree bound aggregates on mixed stamps and a 5,000-item cluster
Tier-A tests in `crates/world-def/tests/cell_bounds.rs` SHALL cover WDEF-020: bit-identical `CellBound` values across insertion orders, remove/re-put, and radius `reindex`; exact non-summing ridge/channel and additive/seek containment over all stamp kinds and cross-face caps; `<= 64` visited quadtree nodes on a 5,000-item dense cluster; and error refusal for invalid angles, halos, or missing body radii plus conservative fallback on a zero centre.

Verify: A
Status: active
Source: owner 2026-12-04 (1D / SPIKE-29), WDEF-020

#### Scenario: Fixtures
- **WHEN** `crates/world-def/tests/cell_bounds.rs` runs
- **THEN** every clause of WDEF-020 has an assertion citing WDEF-020 and TEST-193

### Requirement: TEST-195 The halo reads the baked lakes a window at a time, with the same bits and one lock a tile
Tier-A tests SHALL cover GEN-205's batched lake read: the window flags equal the cell reads, the weights equal the cell by cell read, and a window takes the mask lock once a tile.

Verify: A
Status: active
Source: Lead 2026-12-05 (the tile-streaming regression of #1822, bisected: the halo's per-cell locked lookups; the owner's flight), GEN-205
Detail:
- `CommitLakes::window_flags` equals `lake_at` and `bowl_at` cell by cell over windows of many sizes and places, on the fixture's face and one it lacks, beyond the face's edge on every side, over water and dry bowl cells;
- a window that meets k tiles takes the mask lock k times (the tiles cached), and the same cells read one by one take it once a read (`CommitLakes::lock_takes`);
- the window of `MultiLakes` is made tile by tile: each tile is asked once, a tile no region holds is dry and a cell outside the face is dry;
- over a lake inside a face and one on its edge column the weights of a halo reading windows equal those of a halo whose source refuses the window (the cells one by one), and a block's wet tests make a twentieth of the cell reads inside a face;
- the bench in the real window at the owner's pose reaches a stable `view 100%` (the stall of #1822 is gone), and the time from `ready` to it is reported against the build before #1822 (in the PR, not a tier; a lag beyond it is for a follow-up change).

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-205's batched read has an assertion that cites GEN-205 and TEST-195

### Requirement: TEST-198 The region bake reads its body, sea level and H1 parameters from named places
Tier-A tests SHALL show that the region bake reads its body and sea level from its spec (GEN-212), that the definition's sea reaches the spec, that a body other than the planet is refused, and (BUILD-088) that no production source names a silent default driver outside the list.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E3 part 1, the K1-K8 wiring audit), GEN-175, GEN-177, GEN-212, BUILD-088
Detail:
- a definition without a sea gives body 0 and sea level 0; a definition with a sea at 120 m gives 120 (`RegionSpec::of_definition`);
- a region baked with the sea at 150 m is another commit than one at 0 m, its commit spec carries 150 m (K7's sea level), the rounds' carve parameters carry it, and the land tiles or the hydrology differ;
- the H1 parameters carry the spec's body, a body other than the planet and a sea level that is not a number are refused by `check`, and a region spec's height bounds are the Earth preset's;
- the default bake keeps its bytes (the TEST-168 pins hold without a stage version);
- the scan of BUILD-088 finds a silent default in a production file outside the list, and ignores comments, test modules and the listed files.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement above has an assertion that cites GEN-212 or BUILD-088 and TEST-198; not tested: that `bake_entry_progress` applies `of_definition`, that the base ignores the definition's items, and that the outlets, the climate's land test and the land tiles each read the sea level separately (one assertion covers them together)

### Requirement: TEST-196 The sea's second wet test leaves no false wet in a deep trench and meets the falsifier
Tier-A tests SHALL cover GEN-205's second wet test at the sea: ground high over the sea in a trench the layer cuts deep below its base is dry, a cell whose centre surface is at or under the sea is wet, and the falsifier of the wet estimate holds.

Verify: A
Status: active
Source: Lead 2026-12-05 (the owner's look at frame-11645: the bead chain in a zero-weight blob made by the margin at the steepest slope in a trench; the tile-streaming lag), GEN-205, TEST-189
Detail:
- over a layer whose change cuts about 450 m below a high base (a trench floor 100 to 170 m over the sea, steep ledges between), no place whose plain surface stands 40 m or more over the sea within 8 cells weighs under 1;
- a cell whose centre plain surface is at or under the sea is wet (weight 0 at it);
- TEST-189's falsifier still counts 0 wet-by-direct-read pixels with a halo weight over 0 over the synthetic cliff coasts (tier A: in a face and 4 cells from a cube edge on either side), and over the four bench regions in the PR (`e1_bars`, reported, not a tier);
- a block that reads its neighbours' wet flags from the memo weighs, bit for bit, as one that tests its whole window (over a lake and over the sea's coast);

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-205's second wet test has an assertion that cites GEN-205 and TEST-196

### Requirement: TEST-197 The driver channels are the codes of the regional fields and K7's deposit, equal on any thread count
Tier-A tests SHALL cover GEN-208 and STRM-088 on a fixture region bake and on the codes.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E2), GEN-208, STRM-088, ADR 0135 (accepted, owner 2026-12-06)
Detail:
- a region bake names a channel record for every L tile of its commit, the commit text reads back to the same commit, and each tile's area and moisture planes are the region front's codes of the tile's block of regional cells;
- on one L layout the planes, the deposit included, are the same bytes on one, two and eight threads and on a second run (GEN-182, CON-14); the regional planes are equal across L tilings (another tile size and halo) and threads; the area plane reads the climate's runoff weight (it is the discharge) and the moisture plane does not;
- K7's deposited depth is never negative, zero where nothing settled, the same bits on one and two threads, and the GEN-160 digests of the heights and the change hold;
- a commit without channels keeps its text and id; naming the channels changes the id and only as a function of the keys;
- a record round-trips; another ratio or tile is another key; a reader whose spec makes another key, and a record of another version, tile size or codec, with a cut stream or whose payload names another key, are refused with what was found and the key;
- the codes are monotone, fixed and round-trip within half a step, and the erosion depth is STRM-075's removal from the deposit and the change.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-208 and STRM-088 that a fixture can reach has an assertion that cites it and TEST-197; not tested: that the stored deposit plane is the code of K7's deposit tile by tile, the refusal by a build older than STRM-088, and the smooth read at a tile edge (no reader yet)

### Requirement: TEST-194 The bowl and the tint leave no straight cut at a mask or a record
Tier-A tests SHALL cover the bowl served whole by `LiveLakes` and the node mask over it, and the terrain shader's sea-level tint (REND-065, REND-070); a tier-C test SHALL show that the water pass's mask leaves no cut in the tint.

Verify: A, C
Status: active
Source: Lead 2026-12-05 (the regression of #1818; the owner's frames 55698, 7317, 19035, 27391, 11912), REND-065, REND-070, GEN-204, CON-28
Detail:
- tier A (`lake_flood`): `LiveLakes::bowl_at` answers the water and the flood first and the commit's bowl whole otherwise, none past its rim or on another face; `lake_at` stays the water
- tier A (`water_lake`): a node over the bowl carries the lake and every sample over the bowl is in its mask, up to the rim and not beyond it
- tier A (`lake_water`): the lake producer over `LiveLakes` with the live surface answers wet in a bowl cell the bake left dry where the surface is under the level, dry where it is above and past the rim (CON-28)
- tier A (`terrain`): the lit fragments tint by `in.height - g.extra.x` and the tint paths (the lit tail, the atmosphere path) read no water record; only REND-092's lake term reads one
- tier C (`gpu_water`): with the mask wet on stripes over ground under the level, no pixel the water pass draws no water on differs from the frame without the water plan
- replays: `capture-stills` over the S6 bench (`items_from` is not read by builds before #1818, so the reference ignores the edits) shows 55698, 7317, 19035, 27391 and 11912 as the build before #1818 (3c70983f1) draws them, plus the water over the dug ground

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each clause of REND-065's bowl and REND-070 has an assertion that cites TEST-194

### Requirement: TEST-199 No hole under a lake's level joins its water outside its bowl
Tier-A tests SHALL cover GEN-209 and GEN-214: the bake's bed and pockets and a census of holes that floods on its own; on the bench baked rivers off the census SHALL read 0 holes (within and beyond the fill's reach) and 0 pockets closed in by one lake's bowl in every region.

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: bowls without holes; the owner's frames 23074 and 34611) and 2026-12-06 (the gate is not true by construction), GEN-209, GEN-167, TEST-183; owner 2026-12-06 (option B), GEN-214
Detail:
- the census (`lake_holes`, `commit_holes`) is a flood of its own, from the wet cells of each lake over cells under the lake's level that no other lake's mask holds (8 neighbours, to any distance in the box), with GEN-214's sea guard on a cell no mask holds: it does not enter a cell whose `B` is at or under the sea level, and keeps its own guard on the H1 cell of the spill of the lake it walks for (GEN-214 no longer has one); a hole is a reached cell in no bowl; heights are f64
- the census counts the cells joined through corners only apart, and the holes farther than the bake's reach of 64 steps apart (after GEN-214 none is left)
- a pocket is a cell under the level of the lake that closes its piece: a piece of unmasked ground that one lake's bowl closes round and that is at most 55 cells across is inside; a cell under the highest level of a bowl within 16 cells in any other piece is outside. A cascade's higher neighbour does not count for a closed piece
- the rim census (`lake_rims`) judges a rim cell against the lake beside it only when the cell is in no other lake's bowl: GEN-206 floors the cells in no zone, and two lakes of a cascade meet at a dam cell of one zone (coast: 7 cells in 2 lakes stood 0.31 and 1.33 m under the other lake's level)
- the `lake_rims` example prints `lake holes: N cells in K lakes (W within the fill's reach, B beyond it; D joined through corners only); pockets under a level: I closed in by one lake's bowl, O in open ground`, then the dry cells in another lake's bowl beside a lake's water (a record: the dam cells the rim census skips, and how many of them lie under that lake's level), then the wet cells beside the sea's water at another level (a step in the water surface; expect 0) and the wet cells next to a cell of no baked tile (the region-edge limit of GEN-214, a record); it fails on any hole, any pocket inside or any rim under its level
- tier A (`bake_lake_bowl`): the pockets (24, 48 and 56 cells across, across tile edges, one closed by one lake and one between two lakes), another lake's mask stopping a flood, the lower id, a halo under 64 refused, the shore alone at halos 8 and 16, every tile of a partition and a longer halo equal; these run on `lake_bowl`, the bowl of version 3 with its 64-step flood, which the writer no longer calls (`lake_bowl_beds` replaces it): it stays as the test oracle of the pockets and the shore until those tests are ported
- tier A (`lake_holes`): the census on grids of `B + L`: a bay, a pocket, a corner join, another lake's mask, two lakes, the guards (the sea, the spill H1 cell), the sea-step, lake-step and region-edge counters
- tier A (`lake_rims`): a dry cell in another lake's bowl is no rim of the lake beside it, a dry cell in its own bowl or in none is judged
- tier B in a tier-A file (`lake_holes_baked`): the fixture on a 512-cell face baked with and without the rim floors, in one tile and in four (the hole at the edge between two), and the writer's refusal; the H1 cell the zone surrounds is bowl in both
- bench after B (GEN-214, rivers off, seed 14): holes 0 in every region (before B, with the same census: alpine 949 and coast 11,604 cells beyond the reach, hills and piedmont 0); pockets closed in by one lake's bowl 0; open pockets alpine 1,691, hills 26, piedmont 46, coast 2,173; wet cells beside the sea at another level 0; dry cells in another lake's bowl beside a lake's water (`other_bowl_cells`, one count per lake and cell: the dam cells the rim census skips) coast 837, of them more than 0.25 m under that lake's level (`other_bowl_under`) 7, none elsewhere; wet cells beside another lake's water at a level more than 0.25 m apart coast 1,324, none elsewhere (a record: GEN-214's lowest-id rule); wet cells next to a cell of no baked tile alpine 98, hills 617, piedmont 87, coast 21

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is re-baked with GEN-214 and read with `lake_rims`
- **THEN** the census reads 0 hole cells and 0 closed-in pockets in every region; the sea-step line reads 0; the open pockets, the lake-step cells and the region-edge cells are reported

### Requirement: TEST-200 The sea floor leaves no dry inland cell under the sea
Tier-A and tier-B tests SHALL cover GEN-210: K7's floor on land outside every zone, and a baked commit whose land K7 leaves under the sea; on the bench baked rivers off the dry inland cells with `B` above the sea level at or under it are read and recorded (their number is a record, not a gate).

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: the sea floor), GEN-210, GEN-206, TEST-190
Detail:
- tier A (`bake_k7`): no sea floor is `k7_tile`'s bits; a land cell under the floor is its floor, a cell of `B` at or under the sea and a cell above the floor are K7's bits; the greater of a rim floor and the sea floor binds; a channel cell keeps its cut; a second tiling reads the same rule
- tier B (`sea_floor`): a plain of land sunk under the sea is above it by more than 0.25 m outside the lake's zone and, baked without the floors, under it; the zone keeps K7's surface; the floor's height and its absence in a zone
- bench (rivers off, seed 14, `frame_map` windows of 3,072 cells): dry inland cells of `z` at or under 0 with `B` above 0: alpine 56,154 to 0, coast 333,680 to 0, hills 3,254 to 0, piedmont 1,455 to 0 (the cells with `B` at or under 0 remain: alpine 7,677, coast 78,038: the base under the sea behind a sill); alpine raised 87,392 cells (p50 0.5 m, p99 27.5 m, max 80.5 m); family 3 (raised cells with `B` above 100 m): 17,542 cells in 365 pits whose rims stand at 0.3 m, hollows at most 4.0 m deep

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-210 that fixes a result has an assertion that cites GEN-210 and TEST-200

### Requirement: TEST-201 K5's drivers: arid erodes less, the exponent 0 is K 1, and the bench holds D1's bars
Tier-A tests SHALL show that the regional solve with the drivers (GEN-211) erodes an arid region materially less than a humid one, that the exponent 0 is the uniform K bit for bit and the thread count enters no bit, and that a spec and a call which disagree about the drivers are refused, and that a commit baked without the drivers reads stale; the recorded read of the bench (not a test) SHALL hold D1's bars.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E1), owner 2026-12-05 (D1) and 2026-12-06 (the basin bar at most 25.0 %), GEN-211, WDEF-019, CON-28
Detail:
- tier A (`k5_drivers`): the lowered volume of the fixture solve at weight 0.07 is under 0.7 of that at 2.0 (measured 133,819 m against 278,412 m); `k5_erodibility(K, 0)` is 1 for every K and `(K, 1)` is K; the solve at the exponent 0 with a varying K equals the solve of K 1; 1 and 8 threads equal; the spec's identity differs with the flag and the mismatches are refused
- recorded read, not a test (it needs the S-Erosion-7 bench under `SeriousPlanetData`): the M1 window S0 read (`bl_dump`, seed 15) has closed basins at most 25.0 % (D1 as the owner relaxed it on 2026-12-06 from 23.97 %, main's own value) and p95 depth at most 600 m (main 23.97 % and 499 m), and `lake_rims` reads 0 rim cells under the level on the four regions; the 10 km relief of each region against main is reported, not gated (hills' drop is the arid contrast of GEN-211)
- the three bars are measured at the preset exponent (0.25: M1 24.48 % and 533 m, the S0 read of all three drivers; q 0.1 read 23.77 % and 495 m)

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each clause of GEN-211 has an assertion that cites TEST-201

### Requirement: TEST-202 The fill plane equals a global flood, spares a lake's cells and is added back with its bounds
Tier-A tests SHALL cover GEN-213 and STRM-089 on mosaics of tiles, on a fixture region bake with a lake, and on the field with a layer that carries a fill plane.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E2 fill), owner 2026-12-06 (ADR 0135 guards), GEN-213, STRM-089, GEN-203, GEN-205
Detail:
- the fill of a 3 x 3 mosaic equals a global priority flood on the mosaic (outlets: the cells at or below the sea and the cells beside a tile that is not in the run), bit for bit, with no sea and with a sea inside the terrain, across planar tile seams; with a tile missing from the run its neighbours drain through its edge and are shallower; a closed pit reads its wall's height less its bottom; the same bytes on one, two and eight threads and in any order of the tiles; a surface that is not finite and a missing surface are refused naming the tile;
- guard 1: with the cells of a lake marked, they read 0 and the other cells of the basin read what they read without the lake; a region bake with a lake has fill 0 on every cell of the tile's water and bowl, a pit of the stored surface under the lake exists (the exclusion has work to do), and every other cell reads the oracle's depth over the stored surfaces;
- the commit of the bake is the same on one and on four threads (the channel records included); the layer reads each cell as the stored core plus `fill_m(code)`, its range holds the added-back surface (guard 2), a commit without channels reads `B + L`, and a range under the highest filled cell refuses the tile that holds it naming the tile; a pit deeper than the plane holds is refused naming the tile;
- guard 3: a field over a layer that carries a fill plane (the fixture's fill is 0 on the lake, its ring and the cell beside it) reads the same heights, bit for bit, as over a layer of the summed cells, the halo weight at a point equals the weight over the unfilled layer, is 1 away from the lake, and the lake bed whose stencil holds only unfilled cells is the unfilled bed; the field's height bounds over a cap hold every height, and over pits they lie above the unfilled field's;
- the record round-trips with its fill plane, a fill plane that is not `tile x tile` is refused when the record is made, and a record of codec 1 is refused naming it.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each clause of GEN-213 and STRM-089 that a fixture can reach has an assertion that cites it and TEST-202; not tested: a basin across a cube edge or a corner (GEN-121's kernels are tested there), the stitched level of two regions (O8), the fill read from a store on a real world, the bake's refusal of a filled change outside the layer's range (it needs a pit of kilometres), that a commit made before `REGION_FRONT_VERSION` 3 reads `stale` (TEST-168 pins the bytes), and the border counts of GEN-213 (a scratch probe)

### Requirement: TEST-205 The base's land floor and C1 read are tested at a step and at a valley
Tier-A tests SHALL cover GEN-215: the read beside a drop to a flat floor, the bits of the read away from a step and above 400 m, the lack of a step and a kink across lattice lines, the overshoot of the sixteen samples, the land floor's identity where the base leaves the band its room, its monotone, slope-keeping and C1 shape, and the flat floor on a real seed.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-9 E1), owner 2026-12-07 (revise E1: the valley floors keep their relief), GEN-215, GEN-107
Detail:
- a lattice falling to a floor of 1.0 m (the probe of SPIKE-154) reads at least 1.0 m on a fine grid, where today's blend (computed in the test) reads under 0; a smooth lattice above the cap's 400 m, a plane at 30 to 145 m and a drop whose lowest node is 600 m read today's bits on thousands of random positions; the same drop raised from 0 to 500 m reads without a jump between two offsets 1 m apart;
- across lattice lines beside the drop the value steps by less than two f32 ulps and the slope (second-order one-sided differences) by less than 2 % of itself; the capped read overshoots less than the blend at the foot, and never more than `C1_OVERSHOOT`; the known answers of GEN-107 are re-pinned with `READER_C1_VERSION` 2;
- `land_elevation` is the old rule for a positive band, a base at the floor and a base whose room holds the reference depth, never under the old rule, the room or the band's own value, strictly decreasing in the depth to the last bit of the f64 (bases of 450, 50 and 5 m, bands to -1,670 m under the reference depth 1,670 m), keeps a slope at depth (over 5 m for 100 m of band at -1,000 m), is C1 across a band of 0 and continuous in the base where the room reaches the reference depth and where the damping changes its form, and on a window of seed 14 around the alpine pocket no land point stands at 0.9 to 1.1 m under a base above 5 m (the old rule leaves 4,674 of 90,000);
- the field's bounds hold over caps of 10 m to 3 km and parts of a cell on and beside the drop for a drop at the datum, with its lowest node at 150 and 350 m and at 600 m; `TEST-168`'s pins and the other bounds tests of GEN-107 pass with the capped blend.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-215 that a fixture can reach has an assertion that cites it and TEST-205; not tested: the bench numbers of GEN-215 (a probe example, not in the repository) and the look

### Requirement: TEST-208 A commit's cell set changes only the bed cells that joined a zone through the cut
The bed seam of a commit's cell set (ADR 0136 point 7) SHALL be measured on a fixture and on the bench: a commit baked whole and again with tiles left out, the common tiles compared.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, guardrail 2), lead 2026-12-06 (S-Erosion-9 E5: the seam measured through a bed, a results file, a fixture test), ADR 0136, GEN-182, GEN-209, GEN-214, GEN-218
Detail:
- tier A (`lake_bed_baked`, a fixture face baked in tiles): the fixture face baked as four 256-cell tiles and as three, each tile left out in turn: no cell of the common tiles gains water, 0, 0, 5 and 0 bed cells are lost (the farthest 3 cells from the absent tile), and no stored core differs; the farthest distance is printed, not asserted
- not covered: a floored cell that a bed restores across the cut (the stored change of a common tile then depends on the set, GEN-182, GEN-214); no cut of the fixture contains one, so the claim stands by construction there; on the E3 bench the stored core differs in 23 and 7 cells in two coast cuts (`e5-bed-seam-gen219.md`) and the cause is not attributed (the floors re-applied for a shifted effective level are a candidate)
- the bench records (`lanes/digest/sprints/S-Erosion-9/e5-bed-seam.md`, the E4 bed build: the stored core differs in no cell, the labels in at most 21 cells within 8 cells of the cut; `e5-bed-seam-gen219.md`, the E3 build): the coast and alpine commits cut eight ways; on the E3 build the five coast cuts shift the wet label in up to 1,912 cells and the bowl label in up to 742, as far as 137 cells from a cut, the stored core in up to 23 cells, and the effective levels of one or two lakes a cut by at most 0.027 m, with no change of a drop to a playa
- when GEN-218 is implemented the counts flip to 0 and the test also bakes the fixture as two commits and compares them with the one commit
- the two-commit test includes a bed whose zone lies in one commit (GEN-218): the fixture's zone spans all four tiles, so that case needs a second lake or a shifted zone

#### Scenario: A tile left out of the cell set
- **WHEN** the fixture is baked with and without one tile
- **THEN** the common tiles gain no water, lose the counted bed cells beside the absent tile, and keep every stored core bit for bit

### Requirement: TEST-209 The effective level of a lake follows the fine sill
The effective level (GEN-219) SHALL be tested on grids of local cells.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-Erosion-9 E3), GEN-219
Detail:
- tier A (`bake_lake_level`): a closed basin keeps its H1 level; a lake on a plain that slopes to the sea is dropped; a pit whose sill to the sea is under its level is lowered to the sill; two lakes joined under both levels stand at the lower level; a lake above a sill over the lower lake is capped at the sill; a sill above both levels changes nothing; an inland depression under the sea level is a wall and not the sea
- the levels do not depend on the order of the seeds or of the lake list (CON-14)
- the ground of the lower lake's zone above its level is a sill the upper lake cannot pass (the drain counts at its own surface); a lake with a closed part and a draining part keeps its level and the draining seeds are not water (`Levels::excluded`)
- tier A (`bake_lake_bed`): a zone cell the level stage left dry is not wet by the zone rule (`lake_mask_beds`'s `dry`)

#### Scenario: The grids
- **WHEN** the lake-level function runs on each scene
- **THEN** the levels, the dropped lakes and the count of lowered lakes are the stated ones

### Requirement: TEST-210 A baked lake on a plain open to the sea is dropped and a closed lake keeps its water
The writer SHALL apply the effective level (GEN-219) to a baked commit.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-Erosion-9 E3), GEN-219
Detail:
- tier A (`lake_bed_baked`, a fixture face baked in four tiles): a plain that runs down to the sea under the fixture lake's H1 level of 450 m: no cell is water, the stored lake is dry, and no land cell of the plain stands at or under the sea (the sea floor); the test fails with the level stage off
- the closed fixture (the ridge): the stored level is the H1 level, the lake is wet and the bed covers the plain
- a dropped lake that spills through an H1 cell beside its zone: that cell is ordinary ground, no land cell of it ends at or under the sea (the sea floor)
- the bench record: the coast at taper 40 (GEN-219's Detail); `lake_rims` prints the census

#### Scenario: A coastal plain
- **WHEN** the fixture face is baked over a plain that runs down to the sea
- **THEN** the lake is dropped and its plain is dry land

### Requirement: TEST-211 The spill cell of a lake is read the same from the plane and the compact grid
The H1 cell of a lake's spill SHALL be read from `spill_id` as the low half for the column and the high half modulo the H1 cells of a face for the row.

Verify: A
Status: active
Source: Numerics review 2026-12-06 (S-Erosion-8 E4 B: the compact cube grid files `face * n + row` in the high half), lead 2026-12-07 (S-Erosion-9 E3), GEN-206, GEN-210, GEN-214
Detail:
- tier A (`sea_floor`, `lake_rims`): `spill_cell` gives (3, 4) for the plane id and for the compact id of every face; the sea floor and the rim floor exempt the spill H1 cell of a compact id; the rim lakes of the census read it the same
- the decode is shared by the writer's floors and the censuses (`lake_rims`, `lake_holes`)

#### Scenario: A compact id
- **WHEN** a lake of face 5 has the spill id `(5 * n + 4) << 32 | 3`
- **THEN** its spill H1 cell is (3, 4) and both floors leave it alone

### Requirement: TEST-212 The valley floors keep their relief under the land floor
Tier-A tests SHALL cover the band-damping part of GEN-215: the class source's band never passes its reference depth (`-MOUNTAIN_BAND_CENTRE wm amp`) and a land point stands at or above `e0 - room`, above the sea; and on lattice nodes of seed 14's alpine range the median 3 x 3 and 5 x 5 node relief of the nodes the first form of the floor bent is at least 0.8 of the old rule's, while the first form of the floor (computed in the test) does not reach it.

Verify: A
Status: active
Source: Owner 2026-12-07 (revise E1: add a valley-relief preservation bar next to the 0.1 m gate so a 36 % relief loss cannot pass silently), lead 2026-12-07 (order #206), GEN-215
Detail:
- the bench gate, measured with `bl_dump` and not in tier A (it needs the K5 solve and K7 over the alpine region, about 3 minutes): the median 9 x 9 and 33 x 33 relief of the final surface over the alpine cells that the first form of the floor bent is at least 0.9 and 0.75 of pre-E1's (the owner's bar, 2026-12-07; this form: 1.05 and 0.7986), land cells with B <= 0 are 0 (pre-E1 7,824), 9 x 9 base cells flatter than 0.1 m are not more than the first form's (40; now 36), and the alpine K5 floor cells (s0 <= 0.25 m) are not over 15,956 (D2's bar: 25 % of main's 63,826; now 12,507);
- the fixture's numbers on the nodes (3 x 3, 5 x 5): old rule 66.7 and 151.8 m, this form 57.2 (0.86) and 123.3 (0.81), the first form 19.5 (0.29) and 82.9 (0.55); the fixture reads the class source's own weights (no arid blend), so its numbers are not the bench's;
- not tested here: the look (the owner's alpine floors).

#### Scenario: The relief bar
- **WHEN** the nodes of the alpine window that the first form bent are read under the old rule, this form and the first form
- **THEN** this form's median 3 x 3 and 5 x 5 relief is at least 0.8 of the old rule's and the first form's is under it

#### Scenario: The band's reference depth
- **WHEN** the band is evaluated at the land points of the alpine window of seeds 14 and 3
- **THEN** it is not deeper than `-MOUNTAIN_BAND_CENTRE wm amp` and no point stands under `e0 - room`

### Requirement: TEST-206 The regional solve's uplift taper is tested at the plain and at the plateau
A tier-A test SHALL cover GEN-216: the regional solve's carve parameters hold the taper of 40 m (`EARTH_K5_UPLIFT_TAPER_M`) and the carve's default stays 60 m; a flat plain at 45 m keeps its whole uplift under the regional taper and loses over a tenth of it under 60 m (the test fails on 60 m); a plain at 10 m keeps over 1.5 times the lift; a plateau at 500 m is the same bits under both, and a plain at the sea level gets none; and `REGION_FRONT_VERSION` is 4 (asserted in that test as well).

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-9 E2), GEN-216, GEN-100
Detail:
- covered elsewhere: a carve without uplift is unchanged by the taper (GEN-100's taper test, `bake_kernels.rs`);
- not tested: the bench numbers of the taper matrix (alpine floor cells, D1 reads, the coastal plain): they are measured on the bench (heavy) and recorded in GEN-216's detail and the matrix file; that the taper multiplies the drivers' per-cell uplift (GEN-211) and that the global bake's bits are unchanged (the global carve's default is not touched); the fixture of TEST-168 does not move its bytes with the taper.

#### Scenario: The taper test
- **WHEN** the regional solve's carve parameters are read and the plains and the plateau are carved under them
- **THEN** the taper is 40 m, the plain at 45 m keeps its whole uplift, the plain at 10 m keeps more than 1.5 times its 60 m lift, and the plateau is the same under both tapers

### Requirement: TEST-203 A lake's water covers its bed and no floor lifts it
Tier-A and tier-B tests SHALL cover GEN-214: the bed flood on grids, K7's pre-floor report, the writer on a fixture commit, and a census on the bench baked rivers off.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214, GEN-206, GEN-209, GEN-210, TEST-199, TEST-200
Detail:
- tier A (`bake_lake_bed`, grids of `B + L`): a bed beyond the zone, a plain of 252 cells (the reach past 64 steps), a ridge across the plain, another lake's zone stopping it, the spill H1 cell of an overflowing lake (the function's optional guard, which the writer no longer passes: GEN-219 bounds the flood), a cell with `B` at the sea, a cell of no baked tile, the lowest id on two beds, corner joins (8 neighbours), and the mask and bowl of a window with a bed (a bed cell is wet and bowl with its lake's label)
- tier A (`bake_k7`): `K7Result::raised` holds the pre-floor change of every core cell a floor raised, by the sea floor and by a rim floor, and no other; with no floor it is empty; the unreported cells and the deposit are as without the report; `K7Result::channel` (GEN-219) is ascending, holds none of the raised cells and has the same count with and without the floors
- tier A (`lake_bed_baked`, a fixture face baked in tiles): the fixture of `lake_holes_baked` with a plain past the zone, baked in one tile with the floors on and off (the same water bit for bit and no bed cell at a floor: the bed is read on the pre-floor surface, so there is no fixed point and a bed cell's stored value is `B` plus K7's own change rounded to 0.25 m), on one thread and on four (the same bake), and in four tiles (the bed covers the far low ground across the tile edges; the surface at the ridge differs by K7's layout, ADR 0119)
- tier A (`lake_bed_baked`): a layout with the pocket switch off (halo 32) has no bed: only the zone's cells are wet
- tier A (`lake_holes`): a closed pocket is judged against the lake that closes it, not a higher lake nearby
- not covered by a test, read on the bench: that a bed cell is in the cells the fill plane leaves unfilled (GEN-213 reads the writer's lake cells; no fill test moved), a tile no lake's window touches that holds bed cells (the `touches` branch of the mask stage), and a bake of a cut tile set (the seam measurement of ADR 0136, TEST-208: with tiles left out the wet label differs in up to 1,912 cells within 137 cells of the cut and the core in up to 23 cells, `e5-bed-seam-gen219.md`)
- the census (`lake_rims`, `lake_holes`): holes within the fill's reach 0 and beyond it 0 in every region of the bench except where a guard cuts (the commit's edge), pockets closed in by one lake's bowl 0; water cells added, straight runs of 8 or more on H1 boundaries and the dry cells under a level are printed before and after
- the census also prints the bed cells 8-adjacent to sea water at a different level (a step in the water surface) and the bed cells next to a cell of no baked tile (the region-edge limit of GEN-214); expect 0 steps; the region edge count is a record
- the fill plane (GEN-213, TEST-202): guard 1 (a lake's cells are never filled) holds with the bed's cells, since the fill reads the writer's lake cells; a fill test whose expectation moves is named in the PR and told to the fill's author
- the bench before B (the E4 bench's no-floor commits, before E1's drivers, so not main's rules on today's surfaces; the census of the PR is on today's surfaces): the added cells of B alpine 2,548, hills 78, piedmont 2,374, coast 23,933 (31,330 with the pad and the pits), straight runs on H1 lines of the clip 35 on the coast, 5 on alpine, 4 on piedmont, 1 on hills (recorded, not gated; the after-numbers go in the PR)

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is baked again with GEN-214 and read with `lake_rims`
- **THEN** the census prints the added cells, the straight runs on H1 boundaries and the holes before and after for the four regions

### Requirement: TEST-204 The dilated lake mask cuts shores and islands by the surface and leaves the halo alone
Tier-A and tier-C tests SHALL cover REND-072: the dilation of the mask source, the halo's flags and weights unchanged, and the shore and the island of a lake node in a still.

Verify: A, C
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B with the render-mask dilation), REND-072, REND-065, REND-069, GEN-205, TEST-189
Detail:
- tier A (`water_lake`): a node's mask over a lake with an island 3 cells across holds every sample over the island (the dilation of 2 cells), and over an island 9 cells across the middle samples stay out; a node whose samples are half a cell apart reaches every sample whose nearest cell is within 2 of the lake, and one whose samples are four cells apart reads every cell of its 8-cell footprint; two lakes side by side: a sample belongs to the lake of its nearest source cell (the lower face and index on a tie) and never to both; at a coarse node (step 16) two lakes at mirror probes of a sample tie exactly (the exact integer squared offset in probe steps) and the lower id owns the sample whichever side it lies (the mirror test); the changed tests of REND-065 and REND-069 (the masks of fine and coarse nodes) assert the dilated sets exactly
- the halo: the source the halo and the CPU water field read is not changed by the dilation (`water_lake`: `window_flags` of the island source has the island dry); the halo's own tests (TEST-189) read that source. No test builds a world with a bed and compares the halo with and without the dilation: the dilation is in `node_lake_mask` only, which the halo does not call
- tier C: the goldens whose lake mask the dilation widens are those the tier C run names in `proposal.md`'s "Expected golden changes", reviewed by `golden-review`; the stills of 34611, 1675, 23074, piedmont lake 24 and coast lake 26 are a recorded read (`look-review`), not a golden test
- the size is the peninsula test's: one cell with no height limit leaves piedmont's angular peninsula unchanged (its outline is in the ground surface), two cells turn the dry rectangles into round islands; the sheets are in `lanes/digest/sprints/S-Erosion-8-e4e/lc-sheets/b-preview/`

#### Scenario: The still (recorded)
- **WHEN** piedmont lake 24 and 34611 are rendered with and without the dilation
- **THEN** the dry rectangles inside the water are round islands and the shores follow the surface's contour; the stills go to the sheets of the lane

### Requirement: TEST-213 The material bench is tested at tier A and tier C
Tier-A tests of `materialbench.rs` SHALL cover the bench's field (REND-073): purity, the bound of `max_abs_height_m`, flatness far from every feature, no channel seam at the antimeridian, the shapes of pad, cone, ridge, ramp and rough ramp, sound and monotone height bounds, the plan depth and level steps of every committed pose, and the poses file's parse and refusals. The twin of the shader's per-level reads SHALL be exact at tile texels, the smooth ramp SHALL show no level seam and the rough ramp SHALL show none either with the fine side fully morphed (REND-078; before it, the open seam of SPIKE-157). A tier-C test SHALL run the scene on the software adapter and read its outputs, the level masks included.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1), owner 2026-12-07 (P1, P4), REND-073, TEST-050, SPIKE-157
Detail:
- tier A, pure functions: `MaterialBench::height_m`, `channels_at`, `bounds_m` (the `HeightField` bounds), `read_poses`, `level_steps` and the CPU plan of a pose (`plan_of_pose`, the same function the scene draws); no GPU;
- the field is pure and deterministic, within `max_abs_height_m`, has every channel present, is exactly the plain farther than 100 km from every feature, and has no channel seam at the antimeridian;
- the pad is flat inside its radius, the cone has a constant slope within 1 % between 1.2 and 2.8 km, the ridge is symmetric across the face edge and spans two faces;
- the snowline check reads the climate formula of the field (`climate_from_elevation` over its own heights, GEN-021; the block's sea-level temperature less the fragment's lapse gives the same, GEN-220), not a constant: the foot is above the snow band's upper edge (-1 C of `AlbedoParams::EARTH`), the top below its lower edge (-8 C), at least 10 of 401 points of the ramp are inside the band, and the temperature over the ramp's tile (the block less the lapse of the field's height at each texel) spans more than 5 C;
- the rough ramp's waves are at most `ROUGH_MAX_M`, reach at least 0.4 of it and have a root mean square slope between 0.05 and 0.4, and `lod-step` has none (exactly half way up at its anchor);
- the bounds: 150 random caps on and beside each of the five features, 40 points of each inside its bounds, and an inner cap inside the bounds of the outer within `MONOTONE_SLACK_M`;
- the plan's depth of each committed pose is tested at tier A (owner's P4: a defect found in a picture first gets a lower-tier test);
- the committed poses file parses, names only features of the bench and each feature at least once; `level_mask` is read as true, false or absent and refused otherwise;
- the twin (`tile_reads`) is the normal and the climate the shader reads from the compact tile of one level at a world point (REND-068, GEN-021), in f64 over the stored words: at tile texels the normal is within 1e-5 of the stored texel's decode and the climate within 1e-3 C (of the stored word's f16 decode less the lapse of the field's height at the point, GEN-220) and 1e-2 mm of the stored word's f16 decode; its agreement with the picture is the business of the views of REND-075;
- the measure (`lit_8bit`) is the default albedo table (`AlbedoParams::EARTH`) times the cosine of the normal to a sun 30 degrees above the horizon in the east, as 8-bit sRGB, with no exposure, atmosphere or ambient: 2/255 of it measures the seam and is not the picture's value;
- the seam is read at 90 points along a ramp, 22 km either side of its anchor, alternately on its axis and 8 km east of it, as the change of the measure from level L to L+1;
- smooth ramp: under 2/255 at every pair from 9 to 19; 2/255 is the visibility threshold of SPIKE-157 and of the sprint's gate, and a smooth surface has one normal at every scale;
- rough ramp, before REND-078: over 2/255 at a tenth of the points or more at the pairs 12-13, 13-14 and 14-15 (76, 38 and 19 m), read from the stored normals of the two levels at the same point (`tile_reads`, no morph); this is the open seam of SPIKE-157, which counted boundary pixel pairs over 2/255 above the local gradient (20 to 39 % in its pictures), a different statistic of the same effect, and the numbers of the unmorphed read are kept as the seam a tile shows where it is not at the end of its morph;
- rough ramp, with REND-078: the fine tile read at `m = 1` (`tile_reads_morphed`) and the coarse tile read at the same point differ in the measure by under 1/255 at every point and over 2/255 at none, at every pair from 9-10 to 18-19;
- tier C (`gpu_bench.rs`, the software adapter, 160 x 90, no shadow march; the seam of REND-078 is TEST-219's): a PNG of the size per pose, a level mask of the same size per pose when the file asks (`level_mask`) that holds at least 3 colours on `ramp` and is not the lit picture, a `bench.txt` row per pose with its columns, a non-empty `nodes-<pose>.txt`, and the refusal of a pose with no `feature`; it needs no store;
- the mask is drawn after the lit frame is read, so the lit picture is the same with and without it;
- a defect of the bench found by a picture first gets a tier-A test of the field before its fix (owner's P4).

#### Scenario: The field
- **WHEN** the field is read at the same directions twice, and along the ramp
- **THEN** the values are equal bit for bit, and the ramp passes the snowline

#### Scenario: The level seam
- **WHEN** the lit measure of points along `lod-step` and `lod-step-rough` is read at neighbouring levels, each tile at its own normals, and the fine tile at the end of its morph against the coarse tile
- **THEN** with the own normals the smooth ramp changes by under 2/255 and the rough ramp by over 2/255 at a tenth of its points at levels 12 to 15, and with the fine tile at `m = 1` both ramps change by under 1/255 at every pair from 9-10 to 18-19

#### Scenario: The scene
- **WHEN** the scene runs on the software adapter with a poses file of one pose per feature
- **THEN** the files named in REND-073 exist and `bench.txt` has one row per pose

### Requirement: TEST-214 The ground shading's compute-entry oracles run at tier B
Tier-B tests (`oracle_ground_shading.rs`) SHALL run the compute entries of REND-074 on the software adapter and, with `--real`, on the discrete GPU, and compare the weights and the driver and channel reads with their f64 twins under the bounds of REND-074; a failure names the input, the material or the code, the two values and their difference.

Verify: B
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1), owner 2026-12-07 (P2, P3), REND-074, REND-025
Detail:
- the bounds are those of REND-074's statement, stated in the test's header before its cases (CON-31: a failing bound is a finding, never loosened to pass);
- the f64 twins: `MaterialParams::weights` (frame), `drivers::tile_drivers_at` (generators) and, for the channels, a bilinear mix of `decode_depth` written in the test;
- a new WGSL function of the ground path adds a compute entry and a case here in the same change (owner's P3).

#### Scenario: The oracles
- **WHEN** `cargo xtask test` runs tier B
- **THEN** the weights and the reads of the compact tile agree with the twins within the bounds, on the software adapter

### Requirement: TEST-215 The reader of the kind 21 channels gives the stored codes
The reader of STRM-075 SHALL be tested on a baked fixture region: the decoded values at every cell centre are the stored codes.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E5), STRM-075, STRM-088, GEN-208, GEN-119, VIEW-066
Detail:
- tier A (`commit_channels`, the fixture of TEST-197): at every cell centre of two tiles the deposit, the moisture, the fill and the area equal the decoded stored codes and the erosion depth equals `erosion_depth_m` of the stored change and the pit; the regional planes at their regional centres;
- a tile asked for by several workers together is decoded once; under a cache of one tile an evicted tile read again gives the same values; the cache's bytes stay under its bound;
- a direction on either side of a tile edge reads the bilinear mix of the cells either side (no jump), and so does one beside a tile the commit names no channels for (the neighbour rule: the strip reads the present column, continuously along the edge, and at the corner of absent tiles, in x and in y); a tile the commit names none for gives none, and a direction that is not finite is an error; two commits that meet at a tile edge read as the one commit does (each cell from the commit that holds its tile); the moisture code after the driver block's encoding is the stored code at every regional centre; the area unit follows the commit's radius and cells; a commit that names none is refused naming it; a record missing from the store and one under another key are errors naming the tile and the commit;
- tier A (`driver_channels`): a sample with a moisture writes its code, one with an area alone keeps the ramp; the version word is pinned at `DRIVER_MAP_VERSION` 2;
- tier A (app): `--channels on` over a commit that names channels opens (the note says the driver block is read from the kind 21 channels); the regions' reader (`MultiChannels`) reads each region as its commit alone and mixes at their shared edge (the open of `--regions` itself is the bench smoke); over one that names none is refused naming its folder, without a commit is refused.

#### Scenario: The codes
- **WHEN** a fixture region is baked and read through the reader at the centres of its cells
- **THEN** every value is the decoded stored code and every refusal names what was found

### Requirement: TEST-217 The ground detail's octave is tested by its twin's properties and by a compute-entry oracle
Tier-A tests of `look/detail.rs` SHALL cover the twin of REND-076: the range of the corner values and the bounds of the plane, the world anchoring over random splits, the gradient equal to the derivative of the value on every plane, the continuity of the value across cell edges, and the footprint fade. Tier-B tests (`oracle_ground_shading.rs`) SHALL run `gd_octave` from a compute entry over random cases in both domains of REND-076 and over a footprint sweep, on the software adapter and, with `--real`, on the discrete GPU.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-1 E1 PR 2), owner 2026-12-07 (P2, P3), REND-076
Detail:
- the corner values lie in [-1, 1) and the plane's value in [-1, 1] with a gradient of at most 6 and 0 along the dropped axis;
- the anchoring holds to 1e-9 for a shift of the origin cell by any number of cells with the offset moved by the same distance;
- the gradient equals the finite difference of the value, scaled by 1 / sqrt 2 on even salts, to 1e-5, along both axes of each of the three planes;
- the value across an edge of the lattice cells changes by under 1e-6 on each plane;
- the fade is 1 under 0.06 of the cell, falls monotonically and is 0 from 0.25 (the cell over sqrt 2 on even salts), and an octave past it is skipped;
- the bounds are in the test header before the cases (CON-31: a failing bound is a finding, never loosened to pass);
- the random cases cover the shifts 0, 3, 6, 8, 9, 10 and 11 and the salts 0 to 5, one plane or two blended, footprints from 0 to 0.3 of the cell, in the near and the far domain;
- the sweep covers footprints from 0 to 0.3 of the cell at two shifts and both lattices;
- at least half of the cases are compared, the others being skipped octaves;
- a failure names the case, the component, the two values and their difference.

#### Scenario: The twin
- **WHEN** `cargo xtask test fast` runs
- **THEN** the twin's properties hold

#### Scenario: The oracle
- **WHEN** `cargo xtask test` runs tier B
- **THEN** the shader's octave agrees with the twin within the bounds of each domain

### Requirement: TEST-218 The ground baseline's statistics, log and options are tested without a measurement
The statistics of REND-077, the shape of its log and the options of its scenes SHALL be tested at tier A, and the adapter's facts line at tier C.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E2), REND-077, REND-044, TEST-050; owner 2026-12-08 (the floor of the flag), lead 2026-12-08 (the adapter's BC fact in the CI log)
Detail:
- tier A (`baselinestats`): the median of round medians, the nearest-rank p95 over all frames, the spread over the absolute median and the flag (10 % or more of the median and 0.05 ms or more) on fixed series (an odd and an even count, one round, an empty series, a series with a spike that moves neither the median nor the p95 of the 41 frames of a round; a 14 % spread of a 0.05 ms pass (0.007 ms) under the floor not flagged, a 16 % spread of 0.06 ms flagged, 0.1 ms of 5 % not flagged);
- tier A: the material map's share is the median of the per-round differences with the difference of the p95s; a share that is zero or negative under noise is flagged; its frames are those of the product draw;
- tier A: the log holds the scene (of either run), the adapter, the BC fact, the size, `frames_per_round`, the rounds and the flag's two limits (`flag_spread`, `flag_floor_ms`), and every named time of every pose with `median_ms`, `p95_ms`, `spread`, `spread_ms`, `flag` and `frames`; a time the frames did not run is `null`;
- tier A (app): `--regions` is taken by `capture-stills`, `shadow-cost`, `shadow-layer1` and `ground-baseline`, excludes `--store`, `--commit`, `--erosion`, `--erosion-store`, `--global-res`, `--allow-memory-bake`, `--class-source` and `--legacy-source`, and is refused for the other scenes naming the four; `--poses` names `ground-baseline`; a run of either scene on a software adapter is refused as not a discrete GPU;
- tier A (xtask): `perf stream ground-baseline` and `perf stream material-bench` pass `--regions`, `--poses`, `--out-dir`, `--rivers`, `--channels`, `--size` and `--seed` to the scene, and neither is part of `perf stream all`;
- tier C (`gpu_hello_triangle`): the test prints `adapter facts: ...` with `TEXTURE_COMPRESSION_BC yes` or `no` for the software adapter, and `.config/nextest.toml` keeps its output when it passes, so the CI log names the fact (D2 of S-GroundTex-1);
- the measurement itself is the lead's window (REND-077): it is not a test.

#### Scenario: The log
- **WHEN** the rows of two poses are written to the log, one without water
- **THEN** every named time of both poses has the six fields, the pose without water has `water` as `null`, and the scene, the adapter, the BC fact and the size are there

### Requirement: TEST-216 The endpoint views are tested at tiers A, B and C
Tier-A tests SHALL cover the names, the shader indices and the f64 colour function of the endpoint views (REND-075). A tier-B test (`oracle_ground_shading.rs`) SHALL run the shader's `endpoint_colour` from a compute entry against that function within declared bounds. Tier-C tests SHALL draw the three views on the lit path without the atmosphere (`gpu_shading.rs`) and through the atmosphere path of the material bench (`gpu_bench.rs`), the goldens of the other views unchanged.

Verify: A, B, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 PR 2), owner 2026-12-07 (P2, P3), REND-075
Detail:
- tier A (`crates/frame/tests/endpoint_views.rs`): the old views keep their indices and the three new ones come after them, in the order material, normal, footprint;
- tier A: each material wins with the largest weight, the first of equal weights wins, no weight gives black, and no two materials share a colour;
- tier A: the normal view of a normal of any length is `n / 2 + 1 / 2` of the unit normal;
- tier A: the footprint view is the dark blue at 1 mm, the yellow at 1 km, clamps outside, and a sixth of the way at 1 cm;
- tier B, bounds derived in the test header before the cases: the material colour within 1e-7 (the palette is f32 constants; the choice compares the same f32 numbers);
- tier B: the normal within 1e-6 (an inverse-square-root normalisation of a relative error of 2^-21);
- tier B: the footprint within 5e-7 (a `log2` of 3 ulp at a magnitude of at most 10 over a span of 19.93, and a mix);
- tier B cases: random weights, ties of two random weights, the first, a middle and the last of six equal weights, the top two equal, all-zero weights, normals of length 0.5 to 2, footprints from 1 um to 10 km and the ends of the scale;
- tier C, lit path without the atmosphere: every covered pixel of the material view is a palette colour or black and some are not black;
- tier C, lit path: every pixel of the normal view has a unit normal, and the normal view with the ground detail on differs from the one with it off on a fifth of the ground (the detail's tilt reaches the view);
- tier C, lit path: every pixel of the footprint view lies on the blue to yellow line and the footprint varies by a factor of 2 or more over the picture;
- tier C, the bench's atmosphere path: from 1.8 m the median red of the rows 47 to 52 of a 160 x 90 frame, just under the horizon, exceeds that of the rows 82 to 87 at the bottom by 20 of 255 in the footprint view (the pose label's text stays out of a median);
- tier C, the bench's atmosphere path: in the material view from 5 km above the pad, 95 % of the pixels of a patch of ground (rows 10 to 30, columns 60 to 100, within 2.3 km of the pad's centre, where the plain and the pad are both sand) that are not the label's text lie within 3/255 of the commonest colour, and the patch holds over 200 such pixels;
- the goldens and the tests of the other views pass unchanged: no golden candidate.

#### Scenario: The twin
- **WHEN** `cargo xtask test fast` runs
- **THEN** the colour function and the indices hold

#### Scenario: The oracle
- **WHEN** `cargo xtask test` runs tier B
- **THEN** the shader's colours agree with the twin within the bounds

#### Scenario: The pictures
- **WHEN** `cargo xtask test gpu` runs
- **THEN** the views draw on both lit paths and no other view's picture changes

### Requirement: TEST-219 The level-stable normal is tested at tiers A, B and C
Tier-A tests SHALL cover the parent block of the compact slot (GEN-025) and the f64 twin of the blend (REND-078): the block equals the parent's words bit for bit on an interior tile, a cube-face edge and a cube corner, in every quadrant, and the fine tile at the end of its morph reads the parent's normal. A tier-B test SHALL run the shader's blend from a compute entry against the twin within the declared bound. A tier-C test SHALL read the boundary pixel pairs of the bench's rough pose. The bounds are declared in REND-078.

Verify: A, B, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E2, order #218), owner 2026-12-07 (P1 to P4), REND-078, GEN-025, TEST-213
Detail:
- tier A (`crates/generators/tests/compact.rs`): the parent block of a tile equals the parent tile's own texel normal words of its quadrant, word for word, for the four quadrants of an interior parent and of parents on the four edges of a face at cells 16 and 32, and of the parents at the 24 face corners (the eight cube corners three times) at cells 16; a tile of level 3 holds its own words at texels `(2 a, 2 b)`;
- tier A: the slot strides at cells 16, 32 and 64 are 3,736, 10,968 and 39,256 B, the slot round-trips through its bytes with the block, a block word with a reserved bit set and a slot of the old length are refused (the length error names the bytes), and the content hashes of four tiles are the same on 1, 2 and 4 threads;
- tier A (`crates/frame/tests/level_normal.rs`): `slot_normal` at `m = 0` is the own bilinear normal, at `m = 1` the parent block's, which equals the parent tile's own bilinear normal at the same point within 1e-9 at random positions and at the cell edges of both grids; every result is a unit vector;
- tier A (`materialbench.rs`): `tile_reads_morphed` and the pairs of REND-078's bound A on the ramps, and TEST-213's amended bars;
- tier B (`oracle_ground_shading.rs`, the software adapter and the discrete GPU): `probe_blend_normal` against `slot_normal` within 4e-6 per component, at cells 16 and 32, on four fixed tiles (an interior tile, a tile on a face edge, one at a cube corner, one of the render floor) at 200 random positions and 36 edge positions each at `m` of 0, 1 and six values between, and on crafted slots with own and parent normals about 110 degrees apart;
- tier C (`gpu_bench.rs`): the pose `rough-mid` with its level mask and tile mask at 960 x 540: the share of boundary pixel pairs over 2/255 is at most the direction-matched share of the pairs inside a tile of the coarser level plus 1 point (REND-078, bound C), at the level pairs 11-12, 12-13, 13-14 and 14-15, each required to have 30 boundary pairs and 30 inside-tile pairs or more; the bound is asserted at 13-14 and 14-15 (the same test fails without the morph blend at 13-14: 17.7 % against 13.0 %); 11-12 and 12-13 are reported and quarantined (CON-31, Tracked in `docs/status.md`);
- the lit goldens that move are named in the change's `Expected golden changes` and escalate as ADR 0096 says;
- the cost window (reported, not gated): `terrain`, `terrain_no_material` and `material_map` of REND-077 on the 13 bench poses against the baseline of S-GroundTex-1 E2.

#### Scenario: The block
- **WHEN** a tile is built at a cube corner and its parent too
- **THEN** the tile's parent block equals the parent's words of its quadrant bit for bit

#### Scenario: The blend
- **WHEN** the shader's blend runs from a compute entry at `m` of 0, 0.37 and 1
- **THEN** it agrees with the twin within 4e-6 per component

#### Scenario: The bench seam
- **WHEN** the bench's rough pose is drawn with its level mask
- **THEN** the boundary pairs over 2/255 are within the bars of this requirement at the level pairs read

### Requirement: TEST-222 The look reload is tested at tiers A and C
Tier-A tests of the watcher and of the plans (`crates/app/src/lookload.rs`) SHALL cover LOOK-014's watching, reading, refusing and equality to a fresh start without a GPU. Tier-C tests SHALL draw a frame after a look change against a fresh start (`gpu_lit.rs`) and run the window with a scripted good and a scripted bad edit (`gpu_window.rs`). The 1,000 ms bound SHALL be asserted on the discrete GPU only.

Verify: A, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E5), owner 2026-12-07 (P1, P4), LOOK-014
Detail:
- tier A, a temporary directory and a clock given to the poll: 100 polls of an unchanged file read it 0 times and stat it 4 times in 1,000 ms of 10 ms frames;
- tier A: a rewritten file (another length, or the same length with a later modification time) is read once and answers the new `LookSet`, which equals the `LookSet` that `lookload::load` makes of the same file;
- tier A: a file that was absent and appears is loaded; a file that is removed keeps the look and answers nothing;
- tier A: a bad file keeps the look and answers one message naming the path, the key and the value, not again for the same stamp; the next good edit is read;
- tier A (Windows): a file held exclusively answers one read error, is read again at every poll, and loads once released;
- tier A: `atmosphere_fit` answers none for an Earth radius and a reason for a body of 60 km;
- tier A: for a look file with every table off its default, `viewer_lit_plan` of the reloaded look equals that of the fresh load for `reset = true` (the plan's `PartialEq`, every field), and the reloaded `LookSet` equals the fresh one;
- tier C (`crates/render/tests/gpu_lit.rs`, software adapter): a renderer that drew a ground pose for four frames on look A and then draws it on look B with `reset = true` equals a fresh renderer drawing look B in the 8-bit picture, the scene colours and the exposure (difference 0), with and without the atmosphere; without the reset the pictures differ;
- tier C (`crates/app/tests/gpu_window.rs`): a smoke run with `PLANET_SMOKE_LOOK_EDIT` set to a good edit prints `look reloads: 1 (worst edit to frame <ms> ms)` and no refusal, and passes its verdict; on the discrete GPU the worst edit to frame is under 1,000 ms;
- tier C: a smoke run with a bad edit prints `look refusals: 1` and no reload line, and passes its verdict;
- not tested: that a reload leaves tiles, bake and store alone (LOOK-014 scope; the reload step takes no world; spec-guardian checks it), and a reload that changes the atmosphere flag in a window (the decision is `atmosphere_fit`, tested at tier A);
- the goldens of every view are unchanged: no golden candidate.

#### Scenario: The watcher
- **WHEN** `cargo xtask test fast` runs
- **THEN** the watcher and the plan equality hold

#### Scenario: The window
- **WHEN** `cargo xtask test gpu` and `cargo xtask test gpu --real` run
- **THEN** the frame after a look change equals a fresh start on the software adapter, and the scripted edit is reloaded in the window (a bad one refused), under 1,000 ms on the discrete GPU

### Requirement: TEST-221 The fine-channel atlas is tested against the plane's reader, the shader's twin and the handover bound
The atlas of STRM-090, the box means of GEN-126 and the shader's reads SHALL be tested at tier A on the CPU, at tier B against the shader's own code and through the lit pass at tier C; the handover bound is measured on the real alpine commit by an example (Detail).

Verify: A, B, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E4, orders #217 and #222), STRM-090, GEN-126, REND-074, TEST-214, TEST-215, SPIKE-156 section 11
Detail:
- tier A (`cache`, `generators`): the image of a node's slot read at the centre of every cell equals the plane's value (`read_over` at the cell centre) within the half step of the code (deposit exactly for a stored cell), over a stored commit with cell detail, and the border cells are the neighbours' (clamped at the face edge); the quadrant texels are the parent's block texels (the means over the 8 x 8 points of the footprints through the block's codes); a node that does not fit a slot, or asks for a quadrant with no parent, is refused; the slots of a frame keep their tiles across frames, give the least recently drawn slot to a new tile, count the nodes that got none and build at most the frame's share; the code scales (`FILL_MAX_M` 256, `EROSION_MAX_M` 1,024) are asserted, a value above its scale clamps to code 255, and the slot word packs and unpacks every field;
- tier A: at levels 10 and coarser the block's texel is the mean of the plane's values at 8 x 8 points over its footprint (a step splits the footprint by its share), the lattice point at finer levels and for a footprint that leaves the face (shared border texels bit for bit), and `CHANNEL_BLOCK_VERSION` 2 with `BOX_MAX_LEVEL` and `BOX_POINTS` is in the channel word (known answer re-recorded);
- tier A: the quadrant of a node equals, within the atlas's half step, the block `compact_tile_field` builds for its parent over a field that reads the commit; a quadrant whose parent is above `BOX_MAX_LEVEL` is refused;
- tier C (`gpu_channel_atlas`, software adapter): a plan with an atlas draws the soil, fill and erosion views from it, a slot written by one frame is read by the next without its texels, the next frame without an atlas part is the frame without one, and a malformed atlas part is a plan error naming the fault;
- the handover on the real alpine commit (`C:/DEV/SeriousPlanetData`, not in CI) is measured by an example binary (`atlas_handover`) through the real forms: the 8 x 8 point block of level 10, the slot of the node built by `slot_of` (8-bit codes) and read by the shader's rule; the deposit's step at 10/11 through the node's block quadrant at the end of its band, the hard step (the fine read) beside it, and the 13/14 step, each as the plane's metres over the plane's p5-p95 spread and as the ground shading consumes them (clamped to the soil's 8 m and the depths' 64 m), p95 against 0.15; its numbers go into the PR and the sprint report;
- tier B (compute entry `probe_atlas` of `ground_probe`, software adapter): the shader's atlas read at every code and at cell centres and between them, the quadrant read, and the blend at morph factors 0, 0.25, 0.5 and 1, against the f64 twin within 1e-5 of the full scales (REND-074: the f32 cell position of a node of up to 48 cells is exact to 4e-6 cells, and a neighbouring cell may differ by a full scale), the bounds declared in the test's header before the cases; a texel without a value makes the read absent only where it carries weight;
- the form of the 10/11 handover is the parent's block quadrant (SPIKE-156 section 11 and the learning of the sprint report);

#### Scenario: The atlas against the reader
- **WHEN** the slot of a node is built from a stored commit and read at every cell centre
- **THEN** each channel equals the reader's value within the half step of its code

#### Scenario: The shader against the twin
- **WHEN** the shader's atlas read and blend run from the compute entry at cell centres and between them
- **THEN** every value is within 1e-5 of the full scale of the twin's

### Requirement: TEST-223 The docs workflow's repository check is tested at tier A
Tier-A tests in `xtask/src/repocheck.rs` SHALL read `.github/workflows/docs.yml` and `xtask/src/main.rs` and fail when the `docs` workflow lacks the repository check step of BUILD-089 or the step cannot run a test.

Verify: A
Status: active
Source: Lead 2026-12-09 (S-GroundTex-2 S2), BUILD-089, BUILD-005
Detail:
- `docs.yml` has, in the `spec-lint` job and after the `cargo xtask spec-lint` step, a step that runs `cargo test -p xtask repocheck::`; the message names the file and the missing command;
- the filter's module exists (`mod repocheck;` in `xtask/src/main.rs`) and `xtask/src/repocheck.rs` holds at least 15 `#[test]` functions (a filter that matches nothing passes silently in cargo);
- reproduced first at the cheapest tier: the step assertion fails on `main` before the step is added; the module assertion guards a property that holds today (17 tests) and is shown to fail by a floor above the count;
- the step is found as a `run:` line (a commented-out copy does not count) whose value is quoted: a plain YAML scalar that ends in `::` is a mapping key, and GitHub refuses the file (a run with no jobs), which the first push of this change showed;
- not tested: the `docs` workflow's run itself and the step's duration (both read once from the PR's `docs` check; the reproduction of a finished change that passes spec-lint and fails the repository check is the evidence).

#### Scenario: The step is missing
- **WHEN** `cargo xtask test fast` runs on a tree whose `docs.yml` has no repository check step after `spec-lint`
- **THEN** the test fails naming `docs.yml` and the command

#### Scenario: The module is gone
- **WHEN** the module `repocheck` is renamed or holds fewer than 15 tests
- **THEN** the test fails, because the step would pass without running a test

### Requirement: TEST-220 The climate at sea level is tested on the CPU and against the shader
The sea-level climate block and the lapse of GEN-220 SHALL be tested at tier A on the CPU and at tier B against the shader's own code.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E3, order #217), GEN-220, GEN-021, TEST-214, REND-074
Detail:
- tier A (`generators/tests/climate`): the texels of a field with no bake do not change with the field's heights; over a lattice with a known elevation and temperature the block is the reader's value of `T + LAPSE * max(e, 0) / 1000` at the 81 positions; with a relief scale every lattice node's converted temperature less the lapse of its scaled elevation is the bake's own temperature (GEN-033: a relief scale moves no climate), and a gathered read of a scaled source equals the direct one; the G-RT fixture lattice converts to the coarse node's temperature at sea level inside its cell, whatever the exact elevation (`fixturebase`); `global::temperature_c(seed, d, h)` equals `temperature_c(seed, d, 0) - lapse_c(h)` to 1e-9 over random seeds, directions and heights from -4,000 to 9,000 m; the known answers of the content hashes and of the version word are re-recorded under `CLIMATE_VERSION` 2;
- tier A (the knee fixture, `materialbench`): on a coast from which the ground rises 1 : 1 to 300 m (its height crosses 100 to 300 m over 200 m of ground), for the level pairs 8-9 to 16-17, the iso-line of five temperatures (at 120 to 280 m of ground) found from `sample_at` over each level's tile moves by less than 5 m per pair; the same search over the pre-change construction (the temperature texels made with the height) moves by more than 50 m at least once, so the bound is not vacuous;
- tier A: the coupled lens's texels plus the lapse of the lens's height equal the lens colour;
- tier B (compute entry `probe_climate` of `ground_probe`): the shader's `tile_climate` over a slot whose climate block holds random f16 words, at texel centres and between them and at heights from -100 to 9,000 m, is within 0.01 K of the twin (the block's bilinear read in f64 less `lapse_c`), and its precipitation within 0.01 mm (at a texel's centre exactly the texel's decode); the bounds are declared in the test's header before the cases;
- a golden candidate of the temperature view or the lit views is a declared change of GEN-220 and goes through `golden-review`.

#### Scenario: The oracle of the lapse
- **WHEN** the shader's climate is read at a texel centre, between texels and at heights from below the datum to 9,000 m
- **THEN** its temperature is within 0.01 K of the twin's and its precipitation within 0.01 mm

### Requirement: TEST-224 The surface material table and point query are tested at tier A
Tier-A tests SHALL cover the surface material table (WDEF-021), its hash (WDEF-022), the region content-hash rule (WDEF-012), the point query (GEN-221) and the break-up (GEN-222), each against an oracle written in the test, not by calling the code under test for the expected value: the trapezoid and the shares from their formulas, the hash's corner values from the hash written in the test, the residency and partition checks by bit equality across runs.

Verify: A
Status: active
Source: S-GroundTex-3 E2, owner 2026-12-07 (P1 to P4), WDEF-021, WDEF-022, GEN-221, GEN-222, CON-29, CON-30
Detail:
- `crates/world-def/tests/surface_material.rs`: both presets (versions 3 and 4) entry by entry against WDEF-021's tables; the round trip; every refusal; the migration of the version-2 and version-3 fixtures to version 4 with version 3's preset written in, their equality, and the version-4 fixture; the step from 3 on a body left out, a body listed and a body with its own table; the hash scenarios of WDEF-022 (what moves it, what does not) and the region content-hash rule of WDEF-012;
- `crates/generators/tests/surface_material.rs`: the trapezoid at its corners, open ends, steps and break-up shift; the shares on hand-made suitabilities (`S` below 1, at 1, above 1, zero), the overlays' attenuation, the sum within 1e-12 over 10,000 random inputs; a region's bias and scale and the order of overlapping regions; the query on a synthetic field, channel source and liquid source at directions over the whole sphere: bits equal on 1 and 8 threads, in two orders, with a memoising cache evicted at random, and after an edit and its revert; the height tile over a mode-0 region before and after a non-anchor point moves; the break-up's continuity, range and world anchoring (GEN-222's scenarios); the cost timing printed;
- `crates/cache/tests/commit_channels.rs`: the query over the channel planes of one commit and of the same planes split into two commits at a tile boundary gives the same bits;
- `crates/frame/tests/plan.rs` and `crates/frame/tests/terrain.rs`: the material hash in both bundles, and an older bundle loading with none.

#### Scenario: The oracles
- **WHEN** the tier-A suite runs
- **THEN** every test above passes on every platform, and none takes its expected value from the function it checks

### Requirement: TEST-227 The rock and grass metrics run as one CPU tool with a control each
The metrics of REND-081 to REND-088 SHALL run as one CPU tool over a method's twin (SPIKE-159's method interface) at tier A, each beside its synthetic control; a metric whose control does not separate is a failure of the metric, not a pass of the method.

Verify: A
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3); SPIKE-159 (the tool `ground_reqs` and the controls); SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- the tool (SPIKE-159's `ground_reqs`) is not on main; main holds parts of M2's twin (`crates/render/tests/support/m2_twin.rs`, REND-081's plane stretch); the status turns active when the tool merges;
- the controls: REND-081 an anisotropic map; REND-082 sets tiled at 4 m and 32 m; REND-084 a hard frame switch; REND-085 a bedded synthetic set;
- two metrics were revised after their controls failed to separate (SPIKE-159, 2026-12-09): REND-081 from the black-box tensor to the white-box plane stretch; REND-084 from a 1 cm to a 2 mm pitch.

#### Scenario: A control that does not separate
- **WHEN** a metric's control reads within the bar
- **THEN** the run fails, naming the metric

### Requirement: TEST-228 The library fetch command is tested at tier A on fixtures
The fetch command (BUILD-090) SHALL be tested at tier A in xtask, on archives the tests build and on a local mirror, with no network: its codecs on known answers, its zip reader on stored and deflated members and on hostile archives, and its fetch on a mirror for the first run, the second run, a hash that differs, a file that differs from its manifest and a dry run.

Verify: A
Status: active
Source: Lead 2026-12-09 (order #228: write and test the command against a local fixture before the first real download; spikes DEC-6: TEST-228), BUILD-090, ADR 0139
Detail:
- the sha256 on the FIPS 180-4 vectors (the empty string, `abc`, the 448-bit message, a million `a`), the CRC-32 on `123456789` (0xCBF43926);
- the inflate on three raw deflate streams of zlib (a stored, a fixed-Huffman and a dynamic-Huffman block; the dynamic one's output checked by its length, CRC-32 and sha256), a stream cut at six lengths and a reserved block type are errors, 2,000 corrupted streams return without a panic, and the output limit holds;
- the zip reader: stored and deflated members read back; a wrong CRC-32, an unsupported method, two members of one name (case-insensitive), a member path `../x`, an absolute path, a drive, a backslash and a member named `manifest.txt` are refused naming the member;
- the fetch from a mirror: the first run writes every member and the manifest (the archive's sha256, the licence, the URL, the date, each file's sha256 and size) and removes the download; the second run finds the set present without the mirror; a tampered archive stops the fetch naming both hashes and writes neither its set nor the next; a file changed after the fetch is named; a hostile archive leaves no set and no partial folder; a dry run writes nothing; `--set` of an unpinned set is refused;
- the pins file: comments and blank lines skipped, uppercase or short hashes, path-like names and a set pinned twice refused; the committed pins are SPIKE-32's five ambientCG CC0 sets with archive names `<set>_1K-PNG.zip`;
- not tested here: the real download (it needs the owner's approval in the session that runs it, ADR 0139) and the `curl` path, which only replaces the mirror's copy.

#### Scenario: The fixtures
- **WHEN** `cargo test -p xtask fetchassets` runs
- **THEN** every case above passes with no network access

### Requirement: TEST-225 The atlas hygiene is tested by a static load count, a frozen-form oracle and the plan's bounds
The one-read form of REND-079 SHALL be tested at tier A by a static count of the product terrain module's atlas loads and at tier B against the first form frozen in the probe module; the atlas plan of STRM-090 SHALL be tested at tier A on a stored commit (Detail).

Verify: A, B
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E1, order #226), REND-079, STRM-090, REND-074, TEST-221
Detail:
- tier A (`crates/render/tests/atlas_loads.rs`): the counter counts each call site once, skips what it is told and leaves method calls alone (a synthetic module); every fragment entry that reads the atlas, of `compact_terrain_shader` and of the atmosphere's terrain module (`fs_lit_atmo_view`), reaches 8 loads, and 4 without the quadrant's calls; red before the change (16 and 8);
- tier B (`oracle_atlas`, software adapter): over five slots (a level-12 node, a blending node, a node with a valueless own texel, a blending node with a valueless own texel, a blending node with a valueless quadrant texel), 2,000 random cases at morph 0, 0.25, 0.5, 0.75 and 1 plus cases at the valueless texels at 0, 0.5, one step below `MORPH_ONE`, `MORPH_ONE`, 1 - 2^-24 and 1: every case not at morph 1 of a blending node bit-equal (six lanes) to `atlas_cells_e4`; at morph 1 of a blending node the quadrant's read within 1e-5 of the twin's full scale, within `(1 - m)` of the full scale plus one f32 step at it of the first form's value where it read both, and absent where the quadrant has no value with weight; the presence the same from `MORPH_ONE` to 1; red before the change at the valueless texels;
- tier A (`commit_channels`, a stored commit): a settled frame of 1,000 nodes (36 atlas nodes, 964 of a level without the atlas) builds and writes no slot, with a median of 21 plans within 0.5 ms (a timed assertion; the gate's tier-B bound); a node answered pending holds no slot, takes none from a drawn tile, and gets a slot with its texels once its image is ready; with one slot of room and five new nodes answered pending one image is asked and four nodes are dropped; the frame thread's time of a frame that builds slots in the call is reported (36 slots on the fixture), not bounded;
- tier A (`atlasplan`): the log of a frame's atlas nodes by level, and the median, p99 and largest of the plan times;
- on the reference machine (not in CI): the stills of the alpine region with `--channels on` log each pose's atlas nodes by level, the first plan's build of its slots and the settled plan's time; the figures go into the PR (an in-window p99 waits for a window harness that closes by itself, tracked by the lead);
- the existing tests of STRM-090 and REND-074 (TEST-221) hold unchanged, their twin at morph 1 being the quadrant's read;
- not tested: the timing of an image's arrival in the window (it depends on the pool), and the cost of a building frame on the reference machine (reported).

#### Scenario: The count and the values
- **WHEN** `cargo xtask test fast` and the oracles run
- **THEN** the load count is 8 and 4, and the one-read form is bit-equal to the first form except at morph 1 of a blending node

#### Scenario: The plan
- **WHEN** a settled frame and a pending node are planned over a stored commit
- **THEN** the settled frame builds nothing within its bound, and the pending node holds no slot until its image is ready

### Requirement: TEST-226 The GPU surface material function is tested against the CPU function, off and on
The shader's material function of REND-080 SHALL be tested at tier B against the CPU function from compute entries, its inputs and plan parts at tier A, its look table (LOOK-015) at tier A, and its views and its off state at tier C (Detail).

Verify: A, B, C
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3, order #226), REND-080, LOOK-015, GEN-221, GEN-222, TEST-225
Detail:
- tier B (`crates/render/tests/oracle_material.rs`, written before the WGSL by explorer): the hash over random cells of the whole i32 range and its limits, bit-exact; 3,000 octaves and cell edges, negative cells and cells of 1.92e9, the cells bit-exact and the values within 2e-6; 3,000 directions as anchor and offset (offsets -3.7, 5.2 and 17.875, directions on the planes' blend edges, cube edges and corners), within 2e-6 of `breakup_from_cells`; the Earth preset under each of its nine rules and none over 2,000 random driver vectors with every corner hit, a zero-sum table (the fallback 1) and shares around S = 1 with overlays, every weight within 1e-4 and the sum 1 within 1e-4; a table whose ramps are at the narrowest width of REND-080's bound (2^-6 of their corners) at magnitudes of 0.7 and 5,000, within 1e-4; at tier A every preset table meets that width; a table beyond the GPU's room refused; the shader's node reads on real node records and words (the offset, the break-up, the liquid depth, the rule; origins whose anchor cells are NaN or subnormal bit patterns) and its shade (the mean appearance within 1e-3, the three largest weights within 1e-4, the dominant material);
- tier A: the plan's table packing and its refusal beyond the room; the node's rule chosen from the region that holds its origin direction (application order, two layers); the anchor cells and fractions from f64 against `breakup`'s own cells; the fragment's offset formula against an f64 `32 R (u - u0)` at offsets up to 2 km on bodies of 1,737 km and 6,371 km (the bound derived: at 2 km the offset is 64,000 cells, where an f32 step is 3.9e-3 cells; the formula rounds about five times at that size, and its f32 inputs `up0`, `rho` and `1/|origin|` once each, about 1.8e-2 in all: within 2e-2 cells; the first value of 1e-2 was under that derivation, measured 1.2e-2; presentation, not the oracle's identical inputs); the look table's reads, refusals and migration;
- tier C (software adapter): every golden view drawn with a look that writes `on = false` is unchanged; the suite's default-look goldens moved once with the owner's D2 (the function on by default), through TEST-235's bless; the `surface-material` and `surface-weights` views of the material bench draw with no hole and give the dominant material the CPU function gives at the bench's feature points;
- on the reference machine: the terrain pass with the function on against off at the ground baseline's poses (REND-044), reported in the PR;
- not tested: a region's edge on the GPU (presentation by REND-080), the look of the function turned on (the owner's look).

#### Scenario: Against the CPU
- **WHEN** the oracle runs on the software adapter
- **THEN** the hash and the octave cells are bit-exact, the break-up within 2e-6, the weights within 1e-4

#### Scenario: Off
- **WHEN** tier C runs with a look that writes `on = false`
- **THEN** no golden moves

### Requirement: TEST-229 Persistent worktree slots, lease lifecycle, and worktree/lane discovery
Tier-A tests in `xtask/src/slots.rs`, `xtask/src/worktrees.rs`, and `xtask/src/lanes.rs` SHALL cover BUILD-091, BUILD-039, and BUILD-043: lease format and ISO-8601 round-trip, `register-lead` mode and single-binding enforcement, idempotent `slot init`, `slot lease`/`claim`/`release`/`destroy` lifecycle preserving warm `target/` (including `--force-clean`), `slot status` output with matching build PIDs, `.agents/worktrees/slot-*` prune protection and misplaced classification, and `.agents/worktrees/` lane matching.

Verify: A
Status: active
Source: owner (2026-12-09 dual-mode harness), BUILD-091, BUILD-039, BUILD-043

#### Scenario: Slot pool fixtures
- **WHEN** `cargo test -p xtask` runs the `slots`, `worktrees`, and `lanes` test suites
- **THEN** every clause of BUILD-091 has a Tier-A assertion citing BUILD-091 and TEST-229

### Requirement: TEST-230 The draw order is tested by its depth complexity, its frames and its sort time
REND-089 SHALL be tested at tier C on the software adapter with the depth complexity counter (per pixel the shaded, rasterized and tied fragments, the last those at the final depth). At every scripted view the nearest-first plan SHALL shade at most 1.10 fragments a covered pixel and no more than the tile order, rasterize the same fragments, tie at the same pixels (two or more) and draw the same bytes at every other pixel; tied pixels SHALL be at most 0.1 % of the covered ones. The counter SHALL meet its own oracles. At tier B the order by key and TileId SHALL be checked; ordering 4,096 nodes SHALL take at most 0.25 ms (median, a BUILD-003 wall-clock check).

Verify: B, C
Status: active
Source: REND-089, SPIKE-162
Detail:
- the counter's oracles: at every pixel shaded is at most rasterized and at least 1 where the pixel is covered, and so is tied (the fragments at the pixel's final depth); every node drawn twice in a row doubles the rasterized and the tied count exactly and leaves the shaded count exactly as it was (the second copy fails the reversed-Z `Greater` test at its own depth); the frame after the counter is the frame before;
- tied pixels: REND-089 leaves their colour to the order; bound moved after a result (lead, 2026-12-10): lavapipe's run 48657386554 drew one tied pixel at view 6 differently in the two orders (equal depth 5.430354e-4 in both); 0 to 1 tied pixels per view of about 7,700 covered on WARP and lavapipe; the same check runs on REND-015's multi-block pools; a failure lists the pixels and writes the frames and their difference to `target/review/draw-order/`;
- the 1.10 bound: SPIKE-162 measured 1.01 to 1.03 at the 13 baseline poses (2560 x 1440) and 1.004 to 1.060 at the ten scripted views (128 x 96), against 1.15 to 2.53 in tile order;
- the counts leave out the 2 x 2 quads' helper lanes; they count fragments, not shading cost;
- the sort time is a wall-clock check (BUILD-003): `cargo xtask perf wallclock` runs it alone, in release, under the readiness gate; CI and `test` do not run it (in a nextest slot of its own it still measured 0.35 ms on CI's runner, the runner's CPU: lead, 2026-12-11).

#### Scenario: A nearest-first plan at a scripted view
- **WHEN** a scripted view's plan and the same plan in tile order are drawn on the software adapter with the counter
- **THEN** the rasterized and tied counts are equal, the frames are equal at every untied pixel, tied pixels are at most 0.1 % of the covered ones, and the plan's shaded mean is at most 1.10 and at most the tile order's

#### Scenario: The sort's time
- **WHEN** `cargo xtask perf wallclock` orders 4,096 nodes with shuffled keys 31 times, alone, in release
- **THEN** the median time is at most 0.25 ms

### Requirement: TEST-233 The per-pixel liquid depth is tested at node edges, against the CPU and for its cost
REND-092 SHALL be tested: at tier A, `liquid_depth`, `lake_liquid` and the node word on the cases of the Detail, and fixtures of a lake edge and an ocean edge across two nodes with no step at the edge; at tier B, the shader's liquid read against `liquid_depth` and its lake term against `lake_liquid` bit-exact (TEST-226's node oracle); at tier C, the lake bed with the material on; at the F9 pose (frame 27989) sheets of main against the change; and the terrain pass's cost with the function on at most 0.05 ms above main's on the mean, on the RTX.

Verify: A, B, C, D
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; S3), REND-092, TEST-226
Detail:
- tier A cases: the sea, a fill, both, a dry basin below the sea and the known limit; a marked lake node with its mask wet (the lake's depth over the ground) and dry (unchanged); the word's free bits 16 to 29; the tint paths naming no water record and the lake term gated by the water pass's predicate;
- tier B: TEST-226's node oracle with the fill depth, a lake level and a cover;
- the F9 sheets: every node whose word changes is a lake node;
- the cost: over the bench's poses (E2), at frame 65416's pose (S3);
- a step: the liquid depths of one ground point read through the two nodes of an edge differ by more than 1e-3 m;
- the known limit is counted and reported, not gated (ADR 0051 point 6);
- the lake term (S3): its arithmetic (`material_lake_depth`) at tier B bit-exact against `lake_liquid` (TEST-226's node oracle with a level and a cover about the threshold); its record and mask read, which the probe cannot bind, at tier C on 16-cell lake mask stripes with the material on (the bed under the drawn water the bed a sea at the lake's level draws; the pixels the water pass leaves dry unchanged but the rim: each changed one touches drawn water (8-neighbour), and each drawn-water pixel with another bed touches a pixel without water, each side at most 1 % of the drawn-water pixels, the counts reported; the sea term past the drawn water counted); the bound is the material-on case's only: TEST-194's material-off stripes stay exact; frame 65416's material view (WARP, before and after S3) for the owner's look;
- the F9 pose: the owner's frame bundle cannot rebuild the world, so the pose is crusader's `f9.toml` over `worlds/s9-bench-c1` (seed 14); the sheets (dominant material and lit, WARP, a diff panel; the lit view also moves with the exposure) go to the owner's next look, and the plan's nodes classify the change (lead, 2026-12-11);
- the cost: a perf window on Rasierklinge (the lead's), the bench's ground shading before and after.

#### Scenario: The fixtures
- **WHEN** the lake-edge and ocean-edge fixtures are read through both nodes of their edge
- **THEN** no point of the edge has a step

#### Scenario: The F9 pose
- **WHEN** the F9 pose is drawn by main and by the change with the function on, dominant material and lit
- **THEN** only lake nodes change their words, the dominant-material view's changed pixels are counted, and the sheet goes to the owner's look

### Requirement: TEST-232 The ported ground textures are tested against the CPU, off and on
REND-091 SHALL be tested before its WGSL is written (Detail):
- the set sums, the blend, M2's sampling (including `E5Sample.h` height), and the composite (height blend at S1's cut and `diffuse / max(gnorm, 1e-3)`) at tier B, against CPU twins from compute entries;
- the uniform's packing (including `set_aux2` `mean_height` and `far_g`), the refusals and the off path's source at tier A;
- the off state and the bench's draw at tier C;
- the cost on the reference machine.

Verify: A, B, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241), S-GroundTex-7 E1 (E1 spill fix, E2 height blend, E3 `far_g` normaliser, `set_aux2`), REND-091, REND-080, REND-090, TEST-226, E5-O5 (`spike/e5-methods` f1c21f5bc `crates/render/tests/oracle_e5.rs`; `docs/archive/S-GroundTex-4/E3-record.md`), SM-O4
Detail:
- tier B, the function: TEST-226's oracle and SM-O4 run unchanged on the generated form (the weights within 1e-4, the hash and cells bit-exact, the break-up within 2e-6);
- tier B, the set sums: a compute entry over the Earth preset under every rule and none, every response's corners hit, with layers of two slots and of one. Each per-layer sum is within `n x 1e-4` of the CPU's GEN-221 weights summed by layer, `n` the layer's slot count (REND-080's weight bound, summed);
- tier B, the blend on the GPU's own sums: each layer's weight against the formula in f64 on the same sums, within a bound derived per sample (`own_sums_bound`): each step's f32 rounding (u = 2^-24, the operands' magnitudes) carried through the shares (`u (s1 + s2 + 2 s3) / (D + e)` plus the denominator's `3 u (s1 + s2 + 2 s3 + e) w / (D + e)` plus u), the ratio (`(u (s2 + s3) + r u (s1 + s3)) / max(s1 - s3, 1e-30) + u`), the fade (`f'max` times the ratio's error plus the corners' rounding, `f'max = 1.5 / (FADE_HI - FADE_LO)`) and `T` (8 u), doubled for the products' rounding, plus 1e-7; never a measured worst case;
- tier B, the blend against the CPU: each layer's weight, compared by layer and not by rank, within `C x dS / (D + 0.02) + 8 dS`, `C = 3 + 3 FADE_HI / (FADE_HI - FADE_LO)` (19.2 at REND-091's [0.44, 0.54]):
  - `dS` is the largest per-layer sum error above;
  - `3 / (D + 0.02)` bounds the sum of a weight's partial derivatives in the three sums;
  - the fade on the ratio adds `w2 |df| <= f'max x 2 r / (D + e)` with `r <= FADE_HI` where `f' > 0` (the ratio's partials sum to `2 / (s1 - s3)`, and `w2 = r (s1 - s3) / (D + e)`), so `C = 3 + 2 x 1.5 FADE_HI / (FADE_HI - FADE_LO)`;
  - the scale `T` (the layers' total, at most 1) adds at most `8 dS` (eight layers);
  - comparing by layer keeps a rank swap within `dS` from failing;
- tier B, the continuity: along driver paths through a crossing of the second and third sums, a crossing of the first and second, and a three-way tie, sampled at steps of 1e-3:
  - each layer's weight changes between neighbouring steps by at most `C x ds / (D_min + 0.02) + 8 ds + 1e-6`; the paths include a first and second crossing near the third (`s1 - s3 = 0.018`, steps of 1e-7), where a fade on the second's share alone jumps, and within 1e-6 of it, where a ratio floor of 1e-6 jumps: in the CPU twin's test at `s1 - s3 = 4.4e-7` (a jump of up to 2.2e-5), on the GPU at `s1 - s3 = 3e-7` with the top three just under 0.125 (an f32 step 7.45e-9) and the other five layers at 0.123 (`T` near 0.99), where the jump (about 1.5e-5) exceeds a step's bound (about 8.2e-6); the static test ties the shader's floor literal to the twin's `RATIO_FLOOR`;
  - `ds` is the largest per-layer sum change between the steps (measured), `D_min` the smaller `D` of the two;
  - a step of the weights beyond that bound fails;
- tier B, the sampling: M2's ported sample of one set against E5-O5's CPU twin on the same texels (the decoded CI pack of REND-090, or its uncompressed form on an adapter without BC), within E5-O5's bounds:
  - albedo (linear) and height (`E5Sample.h`) within 2/255 per channel;
  - the un-normalised normal within 2e-2 per component;
  - fragments closer than 1.5 m to a cube edge left out;
  - judged only at heights within 5 m where a vertical plane is read (E5-O5's recorded f32 limit);
- tier B, the composite: a fragment's albedo, roughness, direct-light diffuse ratio (`diffuse / max(gnorm, 1e-3)`), and shading normal against a CPU composite of the twin's samples and height-blended weights (including near `r = 0.44` isoline with `1e-30` floor), within per-case bounds derived from the parts (including monotonic height-blend weight perturbation `dw` from `|dh| <= 2/255`) and printed; both sides take the same `acc` and per-layer sums (their error terms 0 and 1e-6), plus 1e-5 for f32; a normal whose bound exceeds 1 (a blend shorter than about 0.07) tests nothing and is counted and printed:

  | Output | Bound |
  |---|---|
  | albedo | `abs(acc) x sum_i w_i (2/255) / m_i + abs(acc) x dw |l1/m1 - l2/m2|` |
  | roughness | the albedo's form with E5-O5's 2/255 over the set's mean roughness |
  | direct-light diffuse ratio | `(sum_i w_i 2e-2 sqrt(3) + dw |g1 - g2| + |diffuse / gnorm| dw |far_g1 - far_g2|) / max(gnorm - dw |far_g1 - far_g2|, 1e-3)` |
  | shading normal, per component | `2 x (sum_i w_i 2e-2 sqrt(3) + dw |n1 - n2|) / abs(blend)` (normalising at most doubles an error over the blend's length) |

- tier A: the packing of the material uniform:
  - the second vec4 per slot (LOOK-016) and the per-set constants (`set_aux`: mean luminance, mean roughness, period, bedded; `set_aux2`: `mean_height`, `far_g`) from the look and the pack's manifest v2;
  - the plan part's set names (one `smats` line per slot) read back from its text and resolve against the pack into the per-slot layers and `flags.y`;
  - refused, naming the cause: a slot naming a set or layer the pack lacks, more than 8 layers, a mean luminance below 0.01, a mean roughness below 0.02, a `mean_height` outside `[0, 1]`, a `far_g` outside `[0.01, 1.0]`, a period that is not a positive multiple of 15/32 m;
- tier A: the product pipelines' source holds none of REND-091's symbols (the static check of TEST-226's off path), and direct-only `ml.diffuse` is wired in `fs_lit_atmo_view` and `fs_lit_view`;
- tier A, the pack's source (`crates/app/tests/ground_pack_option.rs`, xtask's `judged_pack_args` tests): the viewer window's discovery (the nearest data root, the largest `ground-<N>`, the others logged, the window only), `planet test-render` binding none without the option, and `cargo xtask perf` passing the discovered pack to the runs that judge REND-044 or BUDG-002 and refusing them when none is found;
- tier C (software adapter): every golden drawn with a look that writes `on = false` unchanged; the material bench with the function on and the CI pack bound draws with no hole;
- on the reference machine: REND-091's cost at the 10 non-alpine poses on REND-089's order, in the PR;
- not tested: the look (the owner's), the alpine poses' cost (tracked separately on E1/E3).

#### Scenario: The pack unbound changes nothing
- **WHEN** the tier-C goldens run with no ground pack bound
- **THEN** every golden is REND-080's without REND-091 (the function on by default since D2, blessed through TEST-235) and the product pipelines' sources hold none of REND-091's code

### Requirement: TEST-231 The pack command and the ground texture format are tested against decode references
The pack command (BUILD-092) and the format (REND-090) SHALL be tested at tier A on fixture sets and on the committed CI pack (manifest version 2), and locally on the library's sets, against the decode references below (bound moved after a result, lead 2026-12-10): the decode of every level against its source level no more than 10 % worse than its set's reference, the manifest's refusals (including version 1 refusal naming `cargo xtask pack-assets` and out-of-range `mean_height` / `far_g`), and the CI pack's size; and at tier C the CI pack bound on the BC path and on the fallback path.

Verify: A, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), S-GroundTex-7 E1 (pack manifest v2), BUILD-092, REND-090, ADR 0140
Detail:
- the figures per set, its worst level: BC7 albedo and height RMS and p99 (/255, all four channels); the BC5 normal direction's angle RMS and p99 (degrees); BC5 rough_ao RMS and p99 (/255); each RMS and degree figure at most 1.1 x its reference, each p99 in /255 (whole codes) at most max(1.1 x, + 1 code); a set or size without a reference fails;
- the bounds set before data (BC7 4/255 and 16/255, the normal 3 and 8 degrees, rough_ao 4/255 and 16/255) stay the targets; the library misses them at 1024: BC7 RMS Grass004 6.24, Ground037 5.09, Gravel026 4.84, BC7 p99 Grass004 17; the normal Rock030 3.67 / 9.31 deg, Gravel026 3.48 / 8.08 deg; rough_ao RMS Gravel026 4.05; at 128 BC7 RMS Gravel026 4.84 and Grass004 4.18;
- the library sets are checked at 128 and 1024 by an ignored test that reads `SeriousPlanetData/library` (ADR 0139);
- the references (worst level per set; intel_tex_2 0.5.0's profiles of BUILD-092; the stereographic normal; mip 0 at most unit length; Rasierklinge, 2026-12-10):

| Set | Size | BC7 RMS | BC7 p99 | Normal RMS (deg) | Normal p99 (deg) | rough_ao RMS | rough_ao p99 |
|---|---|---|---|---|---|---|---|
| Rock030 | 128 | 2.65 | 7 | 3.01 | 7.40 | 2.19 | 7 |
| Gravel026 | 128 | 4.84 | 13 | 2.54 | 5.05 | 2.23 | 5 |
| Snow006 | 128 | 1.20 | 3 | 0.58 | 1.79 | 0.71 | 2 |
| Grass004 | 128 | 4.18 | 11 | 1.05 | 2.01 | 1.50 | 4 |
| Ground037 | 128 | 3.18 | 9 | 0.73 | 1.27 | 1.13 | 3 |
| Rock030 | 1024 | 2.66 | 7 | 3.67 | 9.31 | 2.38 | 8 |
| Gravel026 | 1024 | 4.84 | 13 | 3.48 | 8.08 | 2.60 | 8 |
| Snow006 | 1024 | 1.20 | 3 | 1.51 | 3.96 | 0.96 | 3 |
| Grass004 | 1024 | 6.24 | 17 | 2.87 | 5.94 | 3.56 | 9 |
| Ground037 | 1024 | 5.09 | 15 | 2.94 | 6.21 | 2.19 | 7 |
| Grad (fixture) | 64 | 20.37 | 54 | 1.14 | 1.99 | 0.79 | 2 |
| Check (fixture) | 64 | 1.77 | 5 | 1.14 | 1.99 | 0.82 | 2 |
| Noise (fixture) | 64 | 29.25 | 99 | 1.14 | 1.99 | 0.81 | 2 |

- the fixtures' BC7 figures are the encoder's worst cases (an independent gradient per channel; white noise), not quality targets;
- the tests decode with `bcdec_rs` and compare with the pack command's own pre-encode levels; they check decode error, never the encoder's bytes (ADR 0140: the ISPC kernels may differ by CPU target);
- the CI pack: under 1 MB in all, manifest version 2 (`mean_height` in `[0, 1]`, `far_g` in `[0.01, 1.0]`), its sha256 values equal `pack.toml`'s, the five sets and eight levels present; `GroundPack::load` refuses `version = 1` naming `cargo xtask pack-assets` and refuses out-of-range `mean_height` or `far_g`;
- tier C: on WARP the arrays bind at 8, 9 and 12 with BC and with the fallback, and a compute entry reads equal BC7 texels from both and BC5 texels within 1/255; without a pack the 1 x 1 arrays bind and the function stays off.

#### Scenario: References on fixtures
- **WHEN** fixture sets with a gradient, a checker, a noise albedo and a bumpy normal map are packed at size 64
- **THEN** every set's worst figures are at most 1.1 x their recorded references, the test prints each worst value, and two runs give the same bytes

### Requirement: TEST-235 The lit ground with the surface material and the CI pack is pinned by goldens
The lit terrain path with a surface material part and the committed CI pack bound (REND-090, REND-091) SHALL be checked against goldens per adapter at four views: the pad at eye height, a hill flank from 30 m, the shore and the site from 3 km.

Verify: C
Status: active
Source: Lead 2026-12-11 (D2 prep of S-GroundTex-5; the golden dry list found no golden drawing the material path), S-GroundTex-5 D2, REND-090, REND-091, LOOK-015, LOOK-016, TEST-231 (the CI pack), ADR 0017; first goldens blessed by the owner 2026-12-12
Detail:
- the site: `gpu_ground_look`'s (20 N, 30 E, two stamped hills and a crater), the lit path with the atmosphere, exposure fixed at EV 14.5, the sun 40 degrees up, 640 x 360;
- the tiles carry a temperate climate in every climate texel (15 C, 800 mm a year), so the Earth table's substrates decide by slope; every node is the grass surface type;
- the part is built as the app's material plan builds it: `build_part` with the default look's appearances, its texture sets, f0 and metallic (LOOK-015, LOOK-016), the function on;
- the shore: the reference field's first coast east of the site along its latitude (where the height crosses 0 m), the eye 60 m over the waterline looking out to sea, 15 degrees down, every node's sea level 0 m: the material's shore band and the seabed under the liquid; no water surface is drawn;
- the goldens are exact per adapter (ADR 0017); their first candidates are the owner's `/bless`.

#### Scenario: The four views
- **WHEN** the test draws the four views with the CI pack bound and the part on
- **THEN** each view covers more than 10,000 terrain pixels with more than 1,000 colours and matches its golden exactly

### Requirement: TEST-236 The shader statistics command is tested against wgpu's options and a real driver
The shader statistics command (BUILD-093) SHALL be tested at tier A for its SPIR-V options against wgpu-hal 30's, its pipeline layout (every declared resource), vertex inputs and colour targets from a fixture WGSL, its source hash against the shader dump's, its entry point pairing and refusals, an override constant reaching the SPIR-V, NVIDIA's local-memory decode and the change column; the shader dump for writing each new source once with its index line and nothing when off; and locally by an ignored test on a driver with `VK_KHR_pipeline_executable_properties` that a small fragment shader reports registers and no local memory and an indexed 64-element `vec4` array reports at least its own size (64 x 16 bytes); and that `generate` refuses `--shader-dump`.

Verify: A
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 S4; IDs), BUILD-093, ADR 0142
Detail:
- the tier A tests run without a GPU (naga only) in the example's own test binary (`shader_stats`, `test = true`); the ignored test runs on Rasierklinge (`cargo test -p planet-render --example shader_stats -- --ignored the_driver_reports`); xtask's launcher test checks that WGSL paths are made absolute;
- the options test pins the values wgpu-hal 30 sets (`spv_options` against `wgpu-hal/src/vulkan/adapter.rs`'s `naga_options`); a naga or wgpu upgrade updates both in one change (ADR 0142).

#### Scenario: The fixture's layout
- **WHEN** the layout is reflected for a module that declares a uniform, a storage buffer, a texture array, a sampler and a texture no entry point uses
- **THEN** all five bindings are listed by group and binding with their descriptor types

### Requirement: TEST-237 The flight replay is tested on its clock, its lines and its totals, and on the owner's path
BUILD-094 SHALL be tested at tier A, at tier C and on the reference machine, each as the Detail lists.

Verify: A, C
Status: active
Source: Lead 2026-12-12 (S-GroundTex-6 E4's gates), BUILD-094, REND-077
Detail:
- tier A: the pose at an elapsed time (before the first sample, between two, after the last), the line's columns, the totals over synthetic frames, each refusal of BUILD-094's inputs and options, the height-field check of the regions world, the launch options taken from a bundle unless given, and the launch record a window writes (VIEW-071);
- tier C: the window test of VIEW-026 replays its own bundle and path with `--perf-smoke` on the software adapter (at most 40 frames or to the path's end, a line per frame, GPU times on the Nth frames only);
- the reference machine: the owner's path (frame 47911) end to end, with the first waited frame's `terrain` and `span` within 10 % of the ground baseline (REND-077) at the path's first pose;
- the 10 % comparison: the ground baseline's medians at the first pose (a poses file written from the path's first sample) against the replay's first waited frame, on the same build and pack;
- the owner's path runs in a window the lead grants (not in CI: the bundle and the path are the owner's capture, kept outside the repository); its two gates are recorded in the row, not asserted by a test;
- the tier-C smoke is part of VIEW-026's window test and is skipped with it where no display exists (`PLANET_NO_DISPLAY`).

#### Scenario: The clock
- **WHEN** samples at t 0 ms and t 100 ms are read at elapsed 50 ms and at elapsed 250 ms
- **THEN** the first pose is halfway between the two samples and the second is the last sample, with the replay at its end

#### Scenario: The smoke
- **WHEN** the window test replays its bundle and path with `--perf-smoke --gpu-every 5`
- **THEN** `flight.txt` holds at most 40 frame lines, the line of frame k says `gpu` exactly when k is a multiple of 5, and the run prints the smoke label and the totals

### Requirement: TEST-238 Per-tile one-material flag is tested by CPU fuzzing and 13-pose parity
REND-094 SHALL be tested at tier A for interval bounds (`trap_range`, `weight_bounds`), spherical-cone slope containment (including sharp ridges and fine/parent morphs), lake/preview exclusions, `node_words` sea-level decoding (including `plan.water = None` with `NODE_SEA_BIT` and dropped sea levels with `NODE_SEA_BIT == 0`), and a CPU fuzz sweep confirming zero violations (`>= 0.005` second-material weight at any point of any flagged tile); and at tier C on 13 poses comparing flag-on against flag-off renders (`0 px > 2/255`).

Verify: A, C
Status: active
Source: S-GroundTex-7 E1 (`docs/archive/S-GroundTex-7/S-GroundTex-7.md`, `docs/archive/S-GroundTex-6/E1-record.md`), REND-094, REND-092
Detail:
- tier A (`crates/frame/tests/one_material.rs`): trapezoid interval exactness, interval weight bounds enclosing point weights across all Earth v5 rules, sharp-ridge spherical-cone bound (`+-35 deg` normals whose midpoint has `slope_cos = 1.0`), lake and preview exclusions, `apply_one_material_flags` decoding `sea` from `part.node_words` + `part.table` (with `plan.water = None` and with dropped sea levels), and CPU fuzz across multi-level tiles, rules, and sea levels (`0` violations `>= 0.005` across 473,175 sampled points);
- tier C (`crates/render/tests/gpu_one_material_and_nopop.rs`): 13 synthetic poses on `Reference(1)` (store-free CI suite covering alpine, hills, piedmont, coast, and arid climates with the CI ground pack bound) rendered with `apply_one_material_flags` vs `clear_one_material_flags`, asserting `0` pixels differ by more than `2/255` (measured `max_diff = 0/255`, `858/3,492` nodes flagged); RTX `ground-baseline` 13 poses are measured separately under REND-077.

#### Scenario: CPU fuzz and 13-pose parity
- **WHEN** the CPU fuzz suite samples flagged tiles and the tier-C test renders 13 poses with the flag on and off
- **THEN** CPU fuzz reports `0` violations `>= 0.005` and every pose reports `0` pixels differing by more than `2/255`

### Requirement: TEST-239 Height blend, far normaliser, and Earth v5 metrics are tested
REND-091's height blend and `far_g` direct-light normaliser and WDEF-021's Earth preset v5 SHALL be verified against `REND-083 (c)` (`<= 1 m` rock/grass transition width), `REND-087` (`<= 2 %` rock-grass mix drift from 2 mm to 100 m on a 1 km, 30-degree patch), LOD 6.5-8 no-pop altitude sweep, M2 composite oracle (`oracle_m2.rs`), Earth v5 shallow-water/sand/forest tests, and `REND-077` RTX ground-baseline timing (`<= 2.5 ms` at the 10 non-alpine poses, REND-091; all 13 poses reported).

Verify: A, B, C
Status: active
Source: S-GroundTex-7 E1 & E2 (`docs/archive/S-GroundTex-7/S-GroundTex-7.md`, `docs/archive/S-GroundTex-6/{E2,E3}-record.md`), REND-091, REND-083, REND-087, REND-077, WDEF-021, BUILD-093, ADR 0142
Detail:
- tier A (`crates/render/tests/ground_metrics.rs`):
  - `REND-083 (c)`: rock/grass local transition width on a 10 m ramp with E2 height blend (`k = 0.5, d = 0.05`) <= 1.0 m (measured median 0.150 m, p90 0.350 m over 24 transects);
  - `REND-087`: rock-grass mix direct-light luminance drift over 2 mm..100 m on a 1 km, 30-degree patch with 24 m + 6 m break-up, E2 height blend, and E3 `far_g` normaliser <= 2.0 % on the S-GroundTex-5 design 5b decoded-pack twin (measured +1.34 % on CI-128 with shader-aligned `diffuse`; +0.89 % on 1024 v2); plus post-filter stereographic `m2_twin` E2 HB delta check (<= 0.5 %, measured +0.18 % CI-128, -0.02 % 1024 v2);
- tier A (`crates/frame/tests/one_material.rs`, `crates/world-def/tests/surface_material.rs`): Earth v5 shallow-water overlap (zero soil leak across `0.0..1.0 m`), sand `k = 150`, and `forest` surface-type rule targeting `forest` (id 10);
- tier B (`crates/render/tests/oracle_m2.rs`): `E5Sample.h` propagation, height-blend composite with `1e-30` normalisation floor (including near `r = 0.44` isoline), and `diffuse / max(gnorm, 1e-3)` within derived bounds;
- tier C (`crates/render/tests/gpu_one_material_and_nopop.rs`): LOD 6.5-8 altitude sweep (`150..950 m`) shows smooth central luminance with no pop (max adjacent step 0.52/255);
- reference machine (`BUILD-093` example counts, ADR 0142: `NVIDIA GeForce RTX 3080 Ti Laptop GPU`, driver `621.01`, naga `30.0.1`, `fs_lit_atmo`, `SURFACE_MATERIAL=1`): `168 regs, 0 B local, 0 B stack, 181,632 B`; `REND-077` 3-round RTX timing (1440p, `ground-1024` v2, Earth v5): 11/13 poses <= 2.5 ms (all 10 non-alpine 1.766-2.208 ms + `alpine-300m-midday` 2.450 ms), `alpine-300m-sunset` 2.589 ms, `alpine-30m-midday` 2.991 ms.

#### Scenario: Transition, drift, and no-pop
- **WHEN** the rock/grass transition ramp, 1 km 30-degree rock-grass drift patch, and LOD 6.5-8 altitude sweep run
- **THEN** transition median is `<= 1.0 m`, decoded-pack mix drift is `<= 2.0 %`, and the LOD 6.5-8 sweep shows no pop

### Requirement: TEST-240 The local relief stage, its drivers, its recipes and its packs are asserted
Tier-A tests SHALL cover GEN-230, GEN-231, GEN-232 and GEN-233, and the additions to GEN-109, GEN-187 and GEN-205 for worlds with recipes: a world without recipes bit for bit, the land split, the keys, cube edges and corners, the point drivers, residency, the recipe table and its faults, the shares, the slope limit, the stamp pack's clip and manifest, the crease share, the centres and the wet test.
No golden image is made.

Verify: A
Status: active
Source: S-Erosion-10 E1 (gate: cube-edge continuity and variance), ADR 0144 points 1 to 5 and 9, GEN-230, GEN-231, GEN-232, GEN-233, GEN-109, GEN-187, GEN-205
Detail:
- a world without a recipe table, and a body without a sea level, equal today's field bit for bit at random directions, at cell centres and across cube edges, with today's keys;
- the split: `f` equals `smoothstep(sea, sea + 2.5 m, B + L)` bit for bit, also at coast cells whose corner estimate lies within a quarter of GEN-205's margin of the sea; every height where `B + L` is at or under the sea equals `h_pre` bit for bit;
- the keys: one recipe value, the recipe order, a stamp pack's hash and `LOCAL_RELIEF_VERSION` each move the inputs hash; texts with one canonical form give one key; the implementation id carries `+localrelief`;
- cube edges and corners: pairs 0.13 mm apart across every edge and at every corner differ by under 1 mm; every weight lies in `[0, 1]`; the relief's RMS in the 2-cell cross-fade band is 0.9 to 1.1 of the RMS 4 to 8 cells in, at constant node products of 1 and of 0.5, 10^5 points each, for noise and stamp recipes;
- the point drivers equal the slope and Laplacian of `B_s + L_s` from the analytic gradients within 1e-9, on water, its ring and away from it, over a non-flat bake base; pairs 1e-7 cells apart across layer and bake lattice lines differ in curvature by at most 1e-6 1/m;
- residency: one point read cold, after neighbouring tiles, after other faces' tiles and in batches on 1 and 8 threads gives the same bits of every driver, weight and height;
- no process-global state: two worlds with different recipe tables read in one process, interleaved on 8 threads, each give the heights of a process that reads it alone, bit for bit;
- the material is no input: changing the body's surface material table moves no relief height and no field key;
- the recipe table round-trips bit for bit, compiles to the same plan bytes twice, and every fault of GEN-232's Detail is refused naming the body, the recipe and the key;
- the shares are finite, lie in `[0, 1]`, sum to `min(1, sum w)` within 1e-12, a recipe of weight 0 adds exactly 0, all-zero weights and weights of 1e-120 give finite shares (0 for all-zero), at blend powers 1 and 3;
- a recipe whose slope bound exceeds its limit is refused naming the recipe, its bound and the limit; one under it compiles (written with the compiler's proven constants, GEN-232);
- the crease share (GEN-109): the crease detail is today's where `B + L` is under the sea, scaled by `1 - f` inside the split and 0 above it;
- the centres (GEN-187): in a world with recipes, more than two cells from a cube edge, a centre under the sea or on water is the base plus the faded change bit for bit, and one on land that plus `F f R`;
- the wet test (GEN-205): the halo weights of a world with recipes, with the relief term on and at 0, the crease share's pin on, are the same bits at every coast and lake-zone cell;
- the stamp pack: no clipped value exceeds 3.5 in magnitude, values within 2.5 are unchanged bit for bit, the manifest's range equals the packed values' min and max exactly and holds 0, a family whose range excludes 0 is refused, and one changed texel changes the content hash.

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of GEN-230 to GEN-233 that fixes a result has an assertion that cites its requirement and TEST-240

### Requirement: TEST-241 The shore fade's water gates are counted
Tier-A tests SHALL count, over synthetic fixtures (lakes with steep rims over 20 degrees and with flat shores, a cascade of two lakes, cliff coasts of 5 to 300 m and flat coasts 0.05 to 2 m over the sea, a river line), the three water gates of GEN-234 as separate checks, and SHALL assert the shore fade's continuity and the river line's zero. The same counts over the four bench regions are reported evidence (Detail).

Verify: A
Status: active
Source: S-Erosion-10 E1 (gate: bowl lift 0, water-level cut 0, net binds counted), owner 2026-12-18 (sanity check 1: post-net cuts and pre-net binds as two checks), `results/e1-step0b.md` section 3, GEN-234, GEN-205
Detail:
- bowl lift: points of bowl cells whose `h_pre` is under their lake's level, drawn above it: 0;
- water-level cut after the net: points whose `h_pre` stands at or over the sea, or over a lake's level where `w_r = 1`, and whose drawn ground lies under it: 0; partial cuts where `0 < w_r < 1` are counted and reported; each is also a pre-net bind, so the bind gate below bounds their number and depth (GEN-234);
- safety-net binds before the net: points whose `h_pre` stands at or over a level and whose height before the net lies under it, counted per 10^6 land points (`h_pre` over the sea): at most 5, none deeper than 0.1 m under the level (GEN-234);
- steep rims and flat coasts are counted apart; a rim point within 2 cells of a bowl cell has 0 binds;
- continuity: pairs 1e-7 cells apart across the reach's 2- and 3-cell distances, across `h_pre = level` in the 2-3 cell ring with a forced bind, across the band's top, across a cross-fade band's edge on a coast at a cube edge and across a trench's fade differ by under 1 mm;
- cascades: across the switch of the nearest lake between the two lakes of a cascade the largest step of the drawn ground is reported (it is not a gate);
- the river line: the relief is 0 on the trench, partial in the fade cell and full two cells out (deferred per ADR 0122 Consequences and ADR 0129: `the_river_line_is_zero_on_the_trench` remains `#[ignore]` until line placement reaches `ErosionField`);
- the bench evidence (reported in the PR body, not a tier): the same three counts over 400,000 random points a region on the four bench regions (`C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml`), steep rims and flat coasts apart.

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each count has an assertion that cites GEN-234 and TEST-241, and each prints its count and its deepest value

### Requirement: TEST-242 The relief's proven bounds hold and nest
Tier-A tests SHALL check GEN-203's relief terms: each per-term bound against an adversarial and a random sample, every term's range over every cap holding 0, the cap bounds over random and nested caps at cube edges and corners, and 0 points over a bound in a sampled bench of at least 10^6 relief evaluations. The widths of a world with recipes are reported.

Verify: A
Status: active
Source: S-Erosion-10 E1 (gate: GEN-203 bounds), ADR 0144 point 4, challenge review of ADR 0144 F4, `results/e1-step0b.md` section 2 (0 over the bound in about 13 M evaluations), GEN-203, GEN-233, LOD-012
Detail:
- the gradient noise against `N = 1.9173` at the maximising fraction and its mirror images and at 10^7 random points: at most `N`;
- billow and ridged at the noise maximum (2.9399), the fBm term with gains in (0, 1], the gullies and the stamps against their bounds of GEN-203's table, the stamps' factor inside a face, in an edge band and at a corner (`sqrt 3`, `sqrt 6`, 3) included;
- the relief over 10^6 points of a synthetic bake and layer with noise and stamp recipes, interior, edge and corner: 0 points over the point's `[-neg, pos]` and over its cap's bounds;
- the range of each term over every cap the bounds use holds 0;
- nested caps of 1e-7 to 1e-2 rad: an inner cap's bounds lie in the outer's within `MONOTONE_SLACK_M`, and an inner cap's recipe set is a subset of the outer's;
- reported, not a tier: the median and 90th percentile width of caps of 6 m, 100 m and 1 km on land of a world with recipes against the world without, per method.

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each bound has an assertion that cites GEN-203 and TEST-242, and the width table is printed

### Requirement: TEST-243 An edit within the node reach equals a fresh build
A tier-B test SHALL build tiles of a world with recipes, apply a commit that changes the layer's change next to a tile, refresh incrementally, and compare with a fresh build from the edited world.

Verify: B
Status: active
Source: S-Erosion-10 E1 (gate: edit next to a tile within node reach = fresh build, CON-29, tier B), ADR 0144 point 3, challenge review of ADR 0144 F7, GEN-231, STRM-034, CON-29, CON-30
Detail:
- the field's read reach `r` is GEN-231's / STRM-034's (the larger of the reach without recipes, `NODE_REACH_CELLS`, and `ceil(max_stamp_cell_m / cell_m) + 3` for stamp recipes); the changed cell lies 1, 4, 6 and 7 layer cells outside the tile, at `r`, and `r + 1` cells outside it;
- one changed cell inland, one on a coast where the change flips a sea wet flag (GEN-205);
- within the reach the tile is invalidated and its rebuilt heights equal the fresh build's bit for bit; beyond it the tile keeps its key and its heights equal the fresh build's bit for bit;
- the same on 1 and 8 threads, and with the tiles built in two orders.

#### Scenario: Within and beyond the reach
- **WHEN** the test runs
- **THEN** every compared height is the same bits, and the invalidated set is the tiles within `r` layer cells of the change

### Requirement: TEST-244 The WGSL oracle twin agrees with the CPU
A tier-C test SHALL run GEN-235's twin on the software adapters and compare it with the CPU over one plan with noise and stamp recipes.

Verify: C
Status: active
Source: S-Erosion-10 E1 (gate: twin <= 1 mm incl. cube edges and corners), ADR 0144 point 9, GEN-235, CON-14
Detail:
- 10^5 random points, points within 2 layer cells of every cube edge, the 8 corners, and points far from the origin of a face (CON-11);
- `R` within 1 mm and each share within 1e-5 at every point, at blend powers 1 and 3; the largest difference is printed by region (interior, edge, corner);
- the twin reads the plan's bytes as the CPU compiled them (a hash of the buffer is asserted equal).

#### Scenario: The twin
- **WHEN** the test runs on WARP and on llvmpipe
- **THEN** every difference is within its bound on each adapter

### Requirement: TEST-245 The relief's drivers draw no grid form
Tier-A tests SHALL assert, on a synthetic isotropic layer, that the slope driver read from the C2 driver surface adds at most 0.05 of four-fold alignment over the stored change's own, and that each recipe's share keeps its across-line phase modulation at or under 2.6 at 0.5 m crops. A local bench test (`#[ignore]` on CI where the bench store is absent) SHALL assert the same per region on the four bench regions (Detail).

Verify: A
Status: active
Source: S-Erosion-10 E1, owner 2026-12-18 (B2: a relative alignment gate, margin 0.05; the rock weight's phase modulation kept beside it, piedmont relies on it), `results/e1-step0.md` (b) (modulation 2.9-6.9 plain, 1.4-2.6 smoothed), `results/e1-step0b.md` section 1, GEN-231
Detail:
- alignment: `sum |g|^2 cos 4 theta / sum |g|^2`, theta from the face x axis, `g` the gradient of the slope driver (5-point stencil, 1.5 m along the face axes) at 40,000 random land points; the reference is the same statistic of the stored change's slope; the gate: driver alignment at most the reference plus 0.05 per region;
- modulation: across-line gradient energy of each non-fallback recipe's share binned by its phase in the layer cell (16 bins), the highest bin over the mean, on 256 m crops at 0.5 m; the gate: at most 2.6 per crop;
- tier A: a synthetic isotropic layer (spectral slope 3, 1024^2 cells) over a non-flat bake base read by the C1 Catmull-Rom (so a driver that read the C1 base would show its lattice); the plain-read driver's values are printed beside the smoothed one's (the falsifier's strength);
- local bench (not a tier; `#[ignore]` on CI): the four bench regions of `C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml` and the crops at the owner's frames 12418, 13341, 51129 and 47911; without the store the test reports NOT RUN, never a pass;
- the gate tightens by itself once the region bake's lattice is fixed (the reference falls with it).

#### Scenario: Synthetic and bench
- **WHEN** the tests run
- **THEN** each region's driver alignment is at most its reference plus 0.05 and each crop's modulation at most 2.6, and the report prints both numbers per region and per crop

### Requirement: TEST-250 Prepush tier-C scoping and exclusive heavy locking are verified by unit tests
Tier-A tests in `xtask` SHALL verify `BUILD-095` and `BUILD-096`: affected GPU module selection for render, app, frame, generator, streaming, cache, shader and direct `gpu_*` test diffs; inclusion of the fixed smoke set; full-tier-C fallback on `--full`, `--declared` and global or unmapped paths; CLI flag parsing and refusals; registry agreement with `crates/render/tests/gpu_all.rs` and `crates/app/tests/gpu_all.rs`; exclusive heavy-lock queueing with a printed wait for `prepush`; and slotless docs-only `prepush`.

Verify: A
Status: active
Source: S-Erosion-10 side track S1 (lead handoff 2026-12-19), BUILD-095, BUILD-096

#### Scenario: Mapping, registry guard and exclusive lock
- **WHEN** the `xtask` unit tests for `BUILD-095` and `BUILD-096` run
- **THEN** scoped selections match affected modules plus the fixed smoke set, every mapped module exists in its `gpu_all.rs` aggregator, `--full` and `--declared` and global paths select full tier C, `prepush` acquires the heavy lock exclusively with FIFO waiting, and docs-only `prepush` without `--full` remains slotless

### Requirement: TEST-252 Production-path work counts on a recorded camera path hold against main's frozen baseline
A tier-B test SHALL drive one recorded camera path through the viewer's own pipelined loop (`pipelined::run_script` in lockstep, through `pathcount::run_path_counts`, which reimplements no loop) over an in-memory world on the software adapter, and SHALL assert each gated count at HEAD against main's frozen baseline on the same path, world and arguments by the per-counter rules of the Detail. The path proof (Detail) SHALL hold in the same run.

Verify: B
Status: active
Source: owner 2026-12-21, S-Erosion-10 E2 gate; `lanes/digest/review/2026-12-21-test252-feasibility.md`
Detail:
- counters, additive: `StreamStats.requests_made` (requests that entered the streamer's queue), `FrameLog.capped` (leaves of the drawn plan with `PlanNode.capped`, LOD-012), `RunSummary` returned by `run_script` (the world's `field_builds` delta from before the rig, `WorkerCounts`, `StreamStats`, one settled frame per request with its plan hash, blank and capped counts); in lockstep the rig's clock is an injected `FakeClock` advanced 17 ms per loop iteration (CON-04; the prefetch reads the camera's speed on the clock, so on the system clock `submitted`, `requests_made` and `field_builds` vary by about 1 % between runs) and the run ends by waiting for the worker and the generation to go idle, so the counters are a function of the script (repeated 3 times, equal in every counter; not asserted in the test);
- path: `crates/app/tests/data/test252-path.txt`, the moving part of the F9 capture `frame-12418-path.txt` (S-GroundTex-8 flight, 2026-12-17): its 231st sample and every 6th after, 39 poses; the test holds the file's hash (FNV-1a 64, carriage returns removed) and pose count and the baseline names both; one transform: every pose (position, forward, up) rotated about the polar axis (+z) by 208 degrees, from lat -37.37 lon -162.40 (sea floor, -4500 m, on the synthetic world) to lon 45.60 (land, ground 165 to 166 m on every pose); latitude, radius and the path's shape stay the recording's (camera 443 to 684 m over the sphere); the test flies 9 of the 39 poses, spread evenly (indices `k * 38 / 8`: 0, 4, 9, 14, 19, 23, 28, 33, 38), the owner's cut to stay inside the tier-B time limit (owner, 2026-12-21; 13 poses took 210 s);
- world: `WorldTerrain::open_class` at 256 cells per face edge, seed 7, with an empty erosion layer (98,304 cells per face edge, tiles of 768, halo 64; the field of `examples/relief_timing.rs`), since the local relief is a stage of the erosion field (GEN-230); two variants: no relief table (the crease band) and the default Earth world's shipped recipe table (`worldfield::default_world`, GEN-238); request template: 16 cells, tau 3, 256 x 192, the production floor and finest level, 4 tile workers;
- gate (owner, 2026-12-21), the same rules in two comparisons: frozen (each variant against its own baseline) and E2 (the earth run against the plain baseline); rules: `field_builds == 0`; `residencies` and `capped` (the sum of `FrameLog.capped` over the synchronous frames) equal, and the held-back leaves equal per pose; `requests_made` at most baseline x 1.005; `submitted` at most baseline + 1; `completed` at most baseline x 1.02 (an E2 allowance; later sprints must not widen it); never on `cancelled`, `dropped`, `superseded` or any time; a failure prints both tables, every counter with baseline, measured value, delta and delta in %; on this path and world `capped` is 0 in every pose in both variants: the faithful held-back share needs the regions variant (tier C, local);
- frozen baseline: `crates/app/tests/data/test252-main.txt`, recorded once on 2026-12-21 at main 9a7de332f plus the TEST-252 counters (`TEST252_WRITE_BASELINE=1`) and named in the file (`baseline_main`, asserted); re-recording it needs an owner decision line; a change never rewrites it to pass;
- path proof, asserted in the same run: the fixture's hash and pose count; `submitted` and plans completed at least the poses (the real plan worker ran); `requests_made > 0`, `completed > 0`, `completed <= requests_made` (tiles went through `MeshSource`); every pose settles on `DrawKind::Exact` with `blank == 0`; the plan hash of each settled pose equals that of `plan_terrain_field` over the same field; each pose rotated back by the transform is the recorded pose (position within 1 um, directions within 1e-12); sensitivity: the relief variant differs from the plain one in a settled plan hash, a gated count or a per-pose held-back count, else the test fails with "relief not exercised" and the ground height of every pose;
- field builds: with the shared field per revision (#2104) the path builds no field (the world's field is built before the run's counter starts); `the_path_builds_one_field_per_revision` (`field_builds <= 1 + edits + legitimate callers`) stays `#[ignore]`: run in one process beside the gate test (two `run_script` rigs at once on the software adapter) it crashed with STATUS_ACCESS_VIOLATION (2026-12-21), tracked in `docs/status.md`;
- callers: the window, `run_script` and the harnesses share one frame step (`framestep::step`, VIEW-038); the test asserts a table of `.field()` call counts per file of `crates/app/src`, so a new caller fails it until the table and this detail name it; the timed field read of the lit-plan assembly's callers is the one `framestep.rs` entry (`timed_field`, VIEW-038);
- found by the land path (2026-12-21): before #2104, `MeshKeyer::key` left out the band-limit word that `cache_key_field` adds (GEN-236), so no view of a relief world settled (fixed on main by #2104); the relief stage's lithology is built once per process and seed instead of per field;
- counts, never times: a time depends on the machine; the test runs on the software adapter, tier B;
- time limit: the gate test has a declared 300 s nextest limit (`.config/nextest.toml`; owner, 2026-12-21: Windows WARP CI > 180 s, local 105 s, lavapipe 156 s); other tests keep 180 s.

#### Scenario: The path costs no more than main
- **WHEN** the recorded path runs through the pipelined loop on each world variant
- **THEN** every pose settles on the synchronous frame over the reference planner's plan, and each gated count holds its rule against the frozen baseline

#### Scenario: A rebuild per call is caught
- **WHEN** the production path builds a field for each plan, residency pass or tile load
- **THEN** `field_builds` is above 0 and the gate fails

### Requirement: TEST-246 Band-limited relief, parent parity, fine exactness and deviation bound
Tier-A tests SHALL verify `GEN-236` and `GEN-237`: smooth octave fade (`0` at `lambda <= 2 s`, `1` at `lambda >= 4 s`, monotone between); single-pass child parent-band bit-equality with the parent tile's own band across coasts, lakes, rims, bowls, cube edges and corners; fine-level bit-equality with `height(dir)`; `|height(dir) - tile_height| <= tile_deviation_bound_m` across levels; `GEN-203` cap bounds enclosing filtered heights; widened `WaterBook` `min_height` and `TileDriverRanges`; key sensitivity to `BAND_LIMIT_VERSION` and `MESH_VERSION`; wrapper forwarding; and the refreshed `globalperf` step baseline.

Verify: A
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), GEN-025, GEN-203, GEN-236, GEN-237, CON-14

#### Scenario: Band-limit invariants across levels and wrappers
- **WHEN** tier-A tests run over synthetic and baked fields with noise and stamp recipes across levels 12 to 18 and through every `HeightField` wrapper
- **THEN** every fade weight, single-pass parent height, fine-level bit-exact check, deviation bound, `GEN-203` bound, conservative caller range and key-sensitivity assertion passes

### Requirement: TEST-247 Morph continuity, far-out precision, CPU-caller guard and LOD-012 check
Tier-A and tier-C tests SHALL verify `LOD-015` and `LOD-016`: full-morph (`m = 1`) vertex positions, heights and normals matching the parent tile on both CPU (`CompactTile::shade_vertex`) and GPU (`COMPACT_VERTEX`); bit-equal shared same-level border vertices including cube-face edges; 1.8 m far-from-origin precision (`CON-11`, `CON-13`, `<= 1 mm` step, zero float32 jitter at Earth radius); the CPU-caller allowlist source guard; and zero `LOD-012` held-back tile regressions with recipes enabled.

Verify: A, C
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), owner D1/D8 guards (2026-12-17), ADR 0144 point 8, LOD-012, LOD-015, LOD-016, CON-11, CON-13

#### Scenario: Morph, precision, guard and LOD-012
- **WHEN** the morph continuity, far-out 1.8 m precision, CPU-caller guard and `LOD-012` selection tests run with noise and stamp recipes
- **THEN** `L`/`L + 1` vertices and edges meet with zero step, 1.8 m precision stays within 1 mm at Earth radius, unauthorized tile-height reads fail, and `LOD-012` has zero held-back regressions

### Requirement: TEST-248 Quiet tile-generation timing harness and +25 % gate
A `cargo xtask` subcommand (never a shell script, CON-25) SHALL time compact tile generation over levels 12 to 17 and levels 14 to 17 separately, at 1 thread and 20 threads, taking the least of 3 rounds, comparing `main` against local relief (`recipes-r2` noise and stamps, reporting meadow noise vs stamps for D2). Unit tests SHALL verify CLI parsing, deterministic table formatting and refusals; the gate (`<= +25 %` on 12–17 and 14–17, 1T and 20T) SHALL be measured only in an owner-confirmed quiet window.

Verify: A
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`, D2), owner D1 guards (2026-12-17), CON-25, GEN-236

#### Scenario: Timing harness verification and quiet gate
- **WHEN** unit tests exercise the `xtask` timing command and the command runs in an owner-confirmed quiet window
- **THEN** unit tests verify argument handling and summary formatting, and the quiet run reports 12–17 and 14–17 (1T and 20T) deltas for noise and stamps plus meadow D2 figures

### Requirement: TEST-249 Cutover goldens, 4-region look sheet and REND-077 frame time
Cutover verification (`GEN-238`) SHALL confirm that the default Earth world (seed 14) runs with local relief active on land, old stores are refused by key without modification, moved goldens pass `cargo xtask golden-review` with lit/sky/water goldens blessed by the owner (`/bless`), the 4-region `look-compare` sheet (1.8 m, 30 m, 300 m, low-sun oblique, frames `f12418`, `f13341`, `f47911`, `f51129`, low-coast pose) and flight pass `look-review` and owner look, and `REND-077` frame time meets the sprint gate in a confirmed perf window; streaming lag is TEST-252's (owner, 2026-12-21).

Verify: A, C
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), ADR 0017, ADR 0096, REND-077, GEN-238, TEST-252

#### Scenario: Cutover verification before merge
- **WHEN** the default world switches to the shipped recipe table
- **THEN** tier-A and tier-C checks confirm active recipes and key refusal, `golden-review` and `/bless` resolve moved goldens, the 4-region sheet passes `look-review` and owner sign-off, and quiet perf measurements confirm frame time

### Requirement: TEST-251 Relief-edge break-up parity, bounds, determinism and WGSL twin
Tier-A and tier-C tests SHALL verify `GEN-239`: explicit `k = 0` / `-0.0` bit-equality with absent across canonical TOML, `ReliefPlan` bytes, `LocalRelief::key()`, `ErosionField::inputs` hash, `height`, and `tile_heights_filtered`; validation refusals for negative, non-finite, unused-driver, dead `response_*_breakup`, and `radius_m > MAX_BREAKUP_RADIUS_M` inputs; key sensitivity and independent `BREAKUP_VERSION` folding for `k > 0`; CPU oracle parity on `slope_deg`, `curvature`, node driver `hardness`, `response_slope_deg`, and `response_height_over_sea_m`; `GEN-203` `range_for_cap` soundness on lower/upper edges and monotone slope upper bound; 1 vs 20 thread bit-exactness (`CON-14`); cross-face cube-edge parity and continuity; and `GEN-235` WGSL twin parity (`<= 1 mm` on `R`, `<= 1e-5` on shares) with non-zero break-up gains across interior, all 12 cube edges, all 8 corners, and far points.

Verify: A, C
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-tonight-2026-12-20.md`), GEN-222, GEN-235, GEN-239, GEN-203, CON-14

#### Scenario: Break-up invariants and GPU twin parity
- **WHEN** tier-A and tier-C tests run on recipes with `k = 0` and `k > 0`
- **THEN** `k = 0` is bit-equal to absent, invalid gains are refused, `k > 0` matches the oracle, cap bounds remain sound, 1 vs 20 threads and cube edges match bit-for-bit, and the WGSL twin agrees within `1 mm` and `1e-5`

### Requirement: TEST-253 Instancing bench, GPU cull differential, base gap and backlit grass oracles
Tier-A, tier-B and tier-C tests SHALL verify `REND-008`, `REND-011` and `REND-095` (`docs/design/instancing-testability.md` IC3, IC4, IC5, IC8, Q3, Q4): procedural mesh library validity, IC3 progressive thinning and shared-border continuity, IC4 GPU/CPU cull parity, indirect-equals-per-draw and repeat-run pixel determinism, depth prepass overdraw reduction for geometry and alpha-card grass, `DebugKind` colours, IC8 backlit grass transmission and layer-1 shadow upsample flicker, IC5 base-gap metrics on ADR 0144 band-limited tiles, shader-scan and WGSL validation checks, zero-when-off `InstancePathCounters`, CLI smokes, and zero golden moves (Detail).

Verify: A, B, C
Status: active
Source: S-Instancing-1 X1 (`docs/epics/instancing.md` O2, `docs/design/instancing-testability.md` IC3, IC4, IC5, IC8), REND-008, REND-011, REND-095, REND-053
Detail:
- Tier A (`crates/frame/tests/instancing.rs`, `crates/generators/tests/instancing_base_gap.rs`, `crates/render/tests/shader_scan.rs`, `xtask/src/testcmd.rs`): procedural mesh library determinism, outward rock winding/normals and bounds (2 rocks, 2 grass clumps in geometry and alpha-card modes); IC3 monotone progressive thinning and shared cell-border density continuity at 100 %, 50 % and 10 % keep; CPU f32 cull order; `InstancePathCounters::is_zero` when off; IC5 `abs(h_auth - h_drawn)` p50/p95/max per distance bin on flat (< 5 deg) and steep (>= 30 deg) ground over `ReliefTable::earth()` tiles vs owner embed skirts (`0.10 m` grass within 45 m, `0.25 m` rocks within 120 m); CON-11 and zero-atomic REND-053 shader scans; and `xtask perf stream instancing-bench` wiring (excluded from `all`).
- Tier B (`crates/render/tests/oracle_instancing.rs`, `crates/render/tests/oracle_shader_validation.rs`): GPU vs CPU f32 cull and progressive thinning differential parity in ascending order outside stated boundary bands (`REND-008`, `IC4`), and WGSL module validation of all instancing shaders (`REND-002`).
- Tier C (`crates/render/tests/gpu_instancing.rs`, `crates/app/tests/gpu_instancing_bench.rs`): indirect draw == per-draw (`max |diff| == 0`); repeat-run pixel determinism (`max |diff| == 0`); outward overhead rock lighting; ground-seeded depth prepass overdraw reduction for geometry and alpha-card grass plus underground occlusion check; `DebugKind` distinct kind colours (`CON-18`); IC8 2-degree backlit grass transmission luminance delta (rocks unchanged) and layer-1 half/quarter-res shadow upsample silhouette flicker report; `test-render --scene instancing-bench` and `--perf-smoke` CLI smokes; zero golden candidates.

#### Scenario: Instancing contracts across tiers A, B and C
- **WHEN** the instancing unit, base-gap, shader-scan, GPU differential/render and CLI smoke tests run
- **THEN** IC3 border continuity, IC4 GPU/CPU cull parity, indirect == per-draw, repeat-run determinism, prepass overdraw reduction, DebugKind colours, IC8 transmission/upsample checks, IC5 base-gap metrics and CLI smokes all pass with zero golden candidates

### Requirement: TEST-254 Cover placement oracles and the X2 census
Tier-A tests SHALL verify `GEN-240`, `GEN-241` and `GEN-242` on synthetic worlds (`crates/generators/tests/cover_place.rs` and `cover_distribution.rs`, IC1, IC2, IC9 of `docs/design/instancing-testability.md`), SHALL measure the window-mean ensemble and the cost of a cell with three tiers, and SHALL log the build time of a cell per class without gating it.

Verify: A
Status: active
Source: S-Instancing-2 X1 (X2 census of `spike/instancing-patch`), ADR 0147, GEN-240, GEN-241, GEN-242, CON-14, CON-30
Detail:
- the census as tests: grass in a rock footprint is 0 (and none in a shrub's, none of a shrub in a rock's), the built higher cells and point evaluation agree, density across a cube-face edge, no grid on uniform ground, the border rule at a cube corner;
- the distribution tests (`cover_distribution.rs`): the table's hash and blue-noise prefixes; the mask's mean and orientation; neutral terms as ADR 0145's predicate; 1 and 4 threads and two partitions bit-equal with the full terms; clustering above neutral (variance to mean) with the window mean inside the bound; the ring and a target's footprint; every refusal; every field and the seed re-keying a cell; `M_tier` and the candidate count; the border property and the dip;
- the window bound itself and the ensemble are heavy-only: the tests of `cargo xtask test fast` check the window mean of single runs (within 5 to 12 %) and the other scenarios; the measurements are `#[ignore]` (release, `cargo xtask heavy`): `ensemble_window_mean_within_the_bound_two_and_three_tiers`, `ensemble_grass_over_hard_core_rocks_recorded`, `cost_of_three_tiers_on_the_real_point_evaluation`, `blue_table_regenerates`;
- the ensemble (production, 12 seeds with salts, uniform suitability, ratio to the neutral kind alone, mean and standard error): two tiers boulder 1.0071 +- 0.0104, scree 1.0066 +- 0.0063, grass 1.0129 +- 0.0120; three tiers boulder 1.0071, scree 1.0066, shrub 1.0168 +- 0.0069, grass 1.0113 +- 0.0127; all within the bound of 0.05; grass over evenly spaced rocks (the rocks' mask gain 0): 1.0736 +- 0.0173, outside the bound (the spike measured 1.052): the residual of a Poisson normaliser against a non-Poisson higher tier, ADR 0147 point 1's open case for the owner, a recorded measurement and not a gate (`ensemble_grass_over_hard_core_rocks_recorded`, no assertion);
- the cost (release, one thread, a cold `Ev`; recorded, not a gate): a cell with three tiers on a uniform world: rock 6 ms (1,996 candidates), shrub 10 ms (2,042), ground cover 71 to 76 ms (12,386; the X2 feed's longest cell was 75 ms); on the flank world: 6, 11 and 76 to 88 ms; on a real field through `Gen221Inputs` (`Reference(5)`, few suitable candidates) 7, 30 and 41 to 60 ms; a cold `cover_density` with three tiers: median 1.5 to 1.9 ms on the synthetic worlds and 16 ms on the real GEN-221 reads (the lattices' driver reads dominate), worst 28 ms;
- the production reads are tested on `Reference(5)`: the slope is GEN-221's channel 0 bit for bit, and cells place bit-exactly on 1 and N threads;
- CON-29 (fresh against incremental after an edit) is the cell cache's, X2's: `place` holds no cache and reads only inputs, and the key words are tested to follow every input.

#### Scenario: The cover oracles
- **WHEN** `cargo xtask test fast` runs the `cover_place` and `cover_distribution` tests
- **THEN** every GEN-240 to GEN-242 scenario but the heavy-only ensemble passes and the log holds the timing line per class

### Requirement: TEST-255 Cover draw oracles: the part, the pass, the feed and the base gap
Tests SHALL verify `REND-096`: the cover part's text round trip and key (tier A), the feed's cells near the camera and the drawn height (tier A), the cover pass in the lit frame on the software adapter (tier C), and, with the switch off, zero golden moves (`cargo xtask test gpu` gives no candidate).

Verify: A, C
Status: active
Source: S-Instancing-2 X2, REND-096, TEST-253, CON-03
Detail:
- tier A: `crates/frame/src/cover.rs` (round trip, key), `crates/app/src/coverfeed.rs` (the X2 table, the nearest-first cells within the range, the drawn height at a vertex), the single-assembly scan of `framestep.rs` (`plan.cover` is set only there);
- tier C: `crates/render/tests/gpu_cover.rs` (resident cell drawn and counted, a repeat frame identical, stale and missing and evicted cells counted and not drawn, a rock in the air drawn as the control, a rock 100 km under the ground hidden by the depth test);
- the stills of piedmont at 1.8, 30 and 300 m with the switch off and on (`cargo xtask look-compare`, `PLANET_COVER=1` for the variant): the counts line and the base gap lines of the run are the recorded numbers of the row.

#### Scenario: Switch off moves no golden
- **WHEN** `cargo xtask test gpu` runs on a build with the cover pass
- **THEN** no golden candidate is made by the change, and the plan text of every recorded plan is what it was

### Requirement: TEST-257 A turn and back in a grown window moves no tile
A tier-A test SHALL drive the managed frame loop (STRM-017) with fakes at the parameters of a window opened 720 high and grown to 1440, with the viewer's cap of resident tiles (VIEW-070) as the capacity, through a load, a turn of 10 degrees, a load and the turn back, and SHALL gate counts only (CON-20).

| Count | Limit |
|---|---|
| tiles of R | 24,000 (the cap) |
| tiles of the first view not resident after the turn | 0 |
| tiles loaded or evicted by the turn | 0 |
| tiles loaded or evicted by the turn back | 0 |

Verify: A
Status: active
Source: owner 2026-12-26 (detailed tiles dropped and loaded again after a small turn), CON-20, VIEW-006, VIEW-070, STRM-006
Detail:
- tiles of 16 cells, finest level 16, reference field; guard: R is over half the cap.

#### Scenario: Turn and back
- **WHEN** the script runs
- **THEN** every count is at most its limit, and a failure prints all of them

### Requirement: TEST-256 Work counts of a turn and back and of a flight
A tier-A benchmark SHALL drive the managed frame loop (STRM-017) with fakes through a turn of 10 degrees and back at a loaded place, a flight of 240 km and a turn after the flight, and SHALL gate counts only (CON-20), printing each count with its limit (Detail).

Verify: A
Status: active
Source: owner 2026-12-26 (a performance benchmark in CI), CON-20, LOD-017, STRM-015, STRM-007
Detail:
- tiles of 16 cells, viewport / tau 120 (twice the viewer's tolerance, so the script fits a tier-A test's time limit on a slow runner), finest level 16, reference field; R is about 6,700 tiles, the capacity R plus 1,000;
- guards: the turn draws over 10,000 exact nodes; the flight draws over 50 covers and 2,000 exact nodes and evicts over 1,000 tiles.

| Count | Limit |
|---|---|
| exact nodes above the floor drawn without a morph interval, turn | 0 |
| tiles dispatched or evicted, turn and back | 0 |
| frames until the first view is exact again | 2 |
| exact nodes above the floor drawn without a morph interval, flight | 0 |
| tiles of the first view not resident after the flight and a turn of 10 degrees | 0 |

#### Scenario: Turn, flight, turn
- **WHEN** the script runs
- **THEN** every count is at most its limit, and a failure prints every count with its limit

### Requirement: TEST-258 The shadow march's steps are held against a CPU twin and a limit
A tier-C test SHALL march 4,096 receivers on steep synthetic ground over a clipmap as wide as the viewer's and SHALL gate counts only (CON-20), printing them per sun.

| Sun | Most steps a ray, mean | Least saved against the walk to the world's highest terrain |
|---|---|---|
| 60 degrees | 6.5 | 40 % |
| 25 degrees | 16 | 20 % |
| 6 degrees | 49 | 3 % |
| 2 degrees | 41 | 0 % |

Verify: C
Status: active
Source: owner 2026-12-27 (shadow performance tested without the reference machine), CON-20, REND-049, REND-052
Detail:
- the twin (`crates/render/tests/support/march_twin.rs`) is the shader's walk in f32 on the CPU, without the cube and the changed-cell flag; a change of the walk changes both;
- at most 1 % of the rays differ from the twin in steps, and at most 1 % in visibility by more than 0.02 (an adapter may contract or reorder f32 operations);
- no ray's visibility differs from the walk to the world's highest terrain;
- 13 levels of 256 texels, 1 m to 4,096 m; ridges of 24 km to 110 m.

#### Scenario: Steps
- **WHEN** the receivers are marched at the four suns
- **THEN** every count is within its limit, and a failure prints all of them

### Requirement: TEST-259 A full rebuild of the clipmap does the work of the ground it writes
A tier-A test SHALL count the workgroups (8 x 8 texels) one pass of the gather runs for the first plan of the viewer's clipmap over the viewer's tiles (`cells` 32, viewport / tau 240, 100 m above the ground), and SHALL gate counts only (CON-20); a tier-C test SHALL hold the gather's own count of its workgroups equal to the plan's (Detail).

| Count | Limit |
|---|---|
| workgroups a pass | 4 times the workgroups of the windows (720,896 of 180,224) |

Verify: A, C
Status: active
Source: owner 2026-12-27 (stalls when the shadow map updates), CON-20, REND-046, REND-047
Detail:
- the plan's count and the gather share the rectangle of a block and a dirty rectangle (`BlockMap::work_in`); the gather reports what it dispatched (`ClipmapGpu::gathered_workgroups`), less than half of the count over whole blocks;
- guard: over the blocks' whole rectangles the count is over 10 times the windows' (4,074,624 measured);
- measured 628,289 at this place, where the tiles lie askew in the clipmap's grid; a tile along the grid fills its box.

#### Scenario: Rebuild
- **WHEN** the plan of a new anchor is made
- **THEN** the count is within its limit, and a failure prints the blocks and both counts

### Requirement: TEST-260 A flight rebuilds the clipmap once every few kilometres
A tier-A test SHALL plan the viewer's clipmap over a flight of 10 km in steps of 100 m, 100 m above the ground, and SHALL gate counts only (CON-20).

| Count | Limit |
|---|---|
| rebuilds of every level after the first | 2 |
| workgroups a pass of any other update | a tenth of a rebuild's |

Verify: A
Status: active
Source: owner 2026-12-27 (stalls when the shadow map updates), CON-20, REND-046
Detail:
- workgroups as TEST-259 counts them; R is complete at every step;
- measured: 2 rebuilds of 628,289, the other updates at most 57,011 (a step of 100 m each).

#### Scenario: Flight
- **WHEN** the flight is planned
- **THEN** both counts are within their limits, and a failure prints them
