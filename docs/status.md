# Status

Forward state only (owner, 2026-10-16): open owner items, the current queue's open items, the current unanswered stop report, tracked items and quarantines. History goes to the log (`cargo xtask log`). When a change is archived the coder deletes its queue item's text (the log line is the record); when the architect answers a stop report it deletes it. A Tracked entry has at most 3 lines; a finished one is deleted (ADR 0075). Cap: 15 KB. Earlier states: git history (the M4 and M6 snapshots were deleted in #1683, owner, 2026-11-27). M8 closed 2026-10-30: `docs/archive/M8/M8-report.md`. New requirement IDs, ADR and SPIKE numbers are reserved through the lead (ADR 0120).

## Waiting for the owner
- **Your flight on the fly1126 stores** (optional; lanes digest `flight-playbook-fly1126-2026-11-27.md`; stores and stills in `C:/DEV/SeriousPlanetData/flights/fly1126/`).
- **A new global store for the default world, seed 14**: every store on disk is refused by its keys; E1 ran on the in-memory production base (VIEW-069). Its format waits for ADR 0117, which is still proposed.

Older owner items moved to `docs/parking.md` (2026-11-12 and 2026-11-27).

## Queue (2026-11-29)
S-Erosion-1 closed 2026-11-29 (owner; `docs/archive/S-Erosion-1/`, the report there). S-Erosion-2 is open on the epic's O2 (owner, 2026-11-29): `docs/milestones/S-Erosion-2.md`.

| Exit | Step | Lane |
|---|---|---|
| E1 | look-compare tool (BUILD-085, TEST-175) | crusader |
| E2 | the firewall's side-track route (BUILD-086, TEST-176), then the process-ADR sweep | crusader |
| E3 | X8 and the valley-angle bias calibrated (TEST-177) | spikes |
| E4 | de-faceting spike (SPIKE-145), after E3 | explorer |
| E5 | promote the pick (GEN-200..202), after the look and D2 | explorer |

Held side-track branches (firewall intact, owner 2026-11-29): they go in as S-Erosion-2 side-track items, at most 3 open, once its E2 (the side-track route) lands:
- crusader: `change/preflight-out-first` (TEST-174), `change/f9-off-frame-thread` (TEST-173); the static memos (DEC crusader-1).
- explorer: `change/nextest-region-bake-tests` (the two region-bake tests into BUILD-070's group).
- spikes: `change/stream-smoke-precondition` (TEST-172); BUILD-027's 10 detail blocks.

## Tracked
- **Near-limit `planet tests::a_region_of_a_regions_file_bakes_over_the_worlds_definition_and_items_and_opens_as_a_commit`** (2026-11-29, crusader #1717): 180 s fast-tier kill hit on main 8d870687b and on #1717 under E2's five-window dumps; 72-84 s alone. Each further hit adds to the count, with no limit change. It and `two_regions_baked_one_after_the_other...` (`lib.rs:2521`) are missing from BUILD-070's limited-thread nextest group; adding them is in side track 2 (explorer, 2026-11-29).
- **Editor close is slow at times** (owner, 2026-11-28, S-Region-Authoring smoke): closing the window sometimes takes a long while. Track only; no fix now. On a recurrence, note the run's command line and the seconds to exit.
- **Sea not meeting the coast; a coastal fade at river mouths** (owner, 2026-11-15; seen on a flight about 2026-11-13, not reported then): the sea did not start where the terrain ended. Candidate cause: the runtime fades the erosion change toward 0 within 3 m above sea level (`COAST_FADE_M`, `erosion_layer.rs`), so the drawn coast and river mouths differ from the store (adversarial review F3). Owner re-tests on a flight; the fade is decided with the next river or coast work (D-2 is parked, ADR 0129).
- **Runtime read of L flattens trenches** (quarantine, lead 2026-11-15): up to 2.9 m from the bake between centres near channels (G-SURF-I, review F3); fix at the source, the runtime read (GEN-188); owner decides the look. Quarantined: `bake_k7::the_runtime_surface_is_the_bake_surface_at_the_centres_and_within_a_step_at_the_lattice_nodes`, assertions unchanged.
- **River at a cube face edge** (REND-059, 2026-11-12): the store holds a segment crossing a face edge as two runs with a gap of about the H1 ratio in cells (a dry notch); the burn has the same dam, so drawn river and burned trench agree; the charts shear (x1.22 mid-edge, x1.41 at the corner). Fix (B): overlapping runs read by drawing and burn, width in metres through each face's metric: a store format change for the owner, with the face-seam work before the planet bake (REND-063 reserved).
- **Rock K residual** (#1216, seed 14 face 2): mountain 3 km relief p50 483 against 534 m (the band edge is 2/3 of it), elevation p50 +170-225 m from the K spread (f/(1+f) is concave), not the K mean; tune in the preview round. The carve adds about 1.55 GB at 12,288 cells: measure the peak against 8 GB (CON-21) on the next pass-1 run.
- **CI flake `gpu_stream_perf` lit-scene smoke** (2026-11-10): 240 s limit hit on Windows WARP C 6 times (11-06 to 11-17; the 5th at 254 s on #1472, the 6th at 258 s on #1582), each further one adds to the count, no limit change; times 130-240 s since the step at a600c56b (ground-detail-patch): slowness fits. TEST-106 adds times and phase marks: read them next time.
- **Flake: a 0xc0000005 abort in `planet tests::the_erosion_options_are_viewer_options...`** (2026-11-26, crusader #1667's runs): seen once; it passed in every other run. On a recurrence, keep the full output.
- **Near-limit `water_cut::the_exact_minimum_cuts_a_node_at_its_bound`** (planet-frame, 2026-11-27, spikes #1684): 180 s timeout hit in two full-thread local prepushes; 3 s alone, 9.8 s at 10 test threads. Each further hit adds to the count, with no limit change.
- **Flake `gpu_lit_stream_flicker`** (2026-11-24): the 300 s settle limit was hit three times in local prepushes under three lanes' load (crusader #195; spikes #1674, 2026-11-27; crusader change/lake-mask-node, 2026-11-29, 301 s). It passed on the reruns. Each further hit adds to the count, with no limit change.
- **Load timeout `gpu_world_field` streamed against sync** (2026-11-27, spikes #1674): 300 s in a local prepush under three lanes' load; 24 s alone. Not a known class yet; on a recurrence keep the full output.
- **Older flakes** (WARP, loaded runner): `oracle_stream_smoke` (`load_running_max` 1, at least 2 expected, once; tighten its precondition, never weaken); `gpu_window` flight test (once, 7.5 s). On a recurrence keep the full output.
- **Fill depth across a mountain cube edge** (keep-pits-seams, #1201): the seam gate passed on a tile seam; no mountain cube edge was in the stored faces. Blocks the planet bake (I6); run with the integrated-preview re-run.
- **`test fast` 220-330 s** (BUILD-014): 320-329 s measured 2026-11-10 after the restart, machine busy.
- **The WARP known-answer pins check nothing** (explorer, 2026-11-29): `gpu_water.rs:258` and `gpu_compact_blocks.rs:73` key their hash on WARP 10.0.26100.9711; CI's 33648 and this laptop's 9818 print "no hash recorded" and skip the comparison. Re-key per driver or compare against the recorded golden; the owner's `/bless` covers new hashes.
- **Local WARP driver changed** (2026-11-29, crusader): 10.0.26100.9818 here against the recorded 10.0.26100.33648; 16 of the 18 local RTX candidates are byte-identical on main and on change/lake-mask-node, so it is drift, not a change's. Goes through golden-review at the close (driver changes escalate to the owner's `/bless`).
- **Local `test gpu` worse since the display changes** (2026-11-09): solo on main 956-1,400 s: 2 WARP pins (`gpu_compact_blocks`, `gpu_water` lit frames), WARP aborts 0xc0000005 (intermittent), `gpu_skeleton` timeouts (diagnosed #1442: slow only under CPU oversubscription in the two pipelined loops), `gpu_preflight` smoke (its refusal of a bad `--out` must come under 8 s, `gpu_preflight.rs:24`; the test took 47 s under load on 2026-11-13). A `gpu_skeleton` timeout on CI goes to the architect. CI judges tier C.
- **Ocean square at orbit** (owner, 2026-11-03): at 12,767 km over 20 N 30 E after 240 s of flight, a light square in a ring of dark blotches on the sea; not reproduced headless. Hypotheses: clipmap shadow on water (`--no-shadow-march`, J view), the water-node cut or never-evicted WaterBook, the shadow's temporal history; needs the owner's F9 bundle.
- **Fine-level bound looseness** (SPIKE-86): below 1 km over steep land 5.5 % of real-store poses cap leaves at levels 16-21; tile bounds are 5-37x the sampled range. Fix with M9 R4's bounds pyramid (SPIKE-83) or a per-octave tile bound, with a tier-A bound-vs-sampled test.
- **Window checks need an unlocked desktop** (2026-10-30): on the RTX, present stalls 1.3-2.7 s or the device is lost while the session is locked or in modern standby; unlocked the dense sweep takes 26 s. The device losses since 10-18 most likely had this cause. NR handles it. Display off after 2 h (owner, 2026-10-31); the owner unlocks remotely for a batch, which the planner requests 07:00-22:00.
- **naga panic on a constant ground-detail octave** (SPIKE-67, 2026-10-31): naga 30.0.1 SPIR-V backend `block.rs:1022` "Expression [241] is not cached!" when the lit shader binds an octave to a constant (`let o = vec4<f32>(0.0);` in place of the 3 cm `gd_octave` call), Vulkan on the RTX; not reduced or reported upstream.
- **Detail blocks** (BUILD-027): 10 in `xtask/src/detail_blocks.txt`: split or shorten each, delete its line; no new blocks.
- **Frame tail** (SPIKE-44): `draw_plan_transient` 8-14 ms on a plan delivery (24-48 frames/min) + ~9 ms frame work drops a frame at 60 fps; ADR 0083 frame share.
- **Static memos** (CON-06): `global::landform_lattice` (generators) and the `class_inputs` cache (planet_cache, #1219) memoise pure per-definition functions; the bake's owner should pass them in. The full plumbing (about 1 lane-day, 18 call sites) comes after S-Erosion-1 (DEC crusader-1, 2026-11-29): it touches E2/E4's files.
- **Water cut keeps more nodes after the hill band** (#673): kept share 53-73 % (was 40-50 %); check the water pass's GPU time in the next perf window.
- **Authored items at scale** (SPIKE-29): cold plan over empty ground that sees a 5k/20k cluster 3.75/9.4 s; candidate: a per-cell bound aggregate (`spikes/edit-scale/results/results.md`).
- **Belt land and the polar relief** (`m9-generator-round-3`): belt land median 9.7 % against 13-23 % (seed 4 at 5.4 %, seed 14 at 7.9 %): gated with the convergent-only arc round; SPIKE-93 class bands approved (owner, 2026-11-02); seed 14's highest land 6.1 km against 7-9 km, its south polar land 31 % above 2 km. GEN-097 gates the p99 of the `k` steps; the class source may be wired into the bake.
- **WARP device removal with the compact format and the atmosphere**: test-only, accepted; the software smoke stays on the vertex format. Re-test when WARP, wgpu or Windows changes (Windows changed 2026-10-30).
- **Coastal water limits** (ADR 0071 replaced ADR 0056's 4 km reach by connectivity, ATMO-019): (a) steep coastal ground cut under the level above `B(W)` does not conduct (ADR 0071 point 2; a fix is a slope-aware wet floor: a new store pass and coast goldens); (b) below the block level a band strip narrower than a parent's sample spacing can leave the parent dry (ATMO-019). Measure on the real store if the owner saw a dry coast.
- **Ground-detail seams at LOD level boundaries** (2026-11-02): soil and moisture driver views are smooth at the seam pose, so the per-tile driver hypothesis is not supported; cause open.
