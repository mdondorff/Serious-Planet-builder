# Status

Forward state only (owner, 2026-10-16): open owner items, the current queue's open items, the current unanswered stop report, tracked items and quarantines. History goes to the log (`cargo xtask log`). When a change is archived the coder deletes its queue item's text (the log line is the record); when the architect answers a stop report it deletes it. A Tracked entry has at most 3 lines; a finished one is deleted (ADR 0075). Cap: 15 KB. Earlier states: git history (the M4 and M6 snapshots were deleted in #1683, owner, 2026-11-27). M8 closed 2026-10-30: `docs/archive/M8/M8-report.md`. New requirement IDs, ADR and SPIKE numbers are reserved through the lead (ADR 0120).

## Waiting for the owner
- **A new global store for the default world, seed 14**: every store on disk is refused by its keys; E1 ran on the in-memory production base (VIEW-069). Its format waits for ADR 0117, which is still proposed. Dormant; trigger: O8's pre-bake list.

Older owner items moved to `docs/parking.md` (2026-11-12 and 2026-11-27).

## Queue (2026-12-22)
S-Instancing-2 active (`docs/milestones/S-Instancing-2.md`, 2026-12-22 to 2026-12-24, `opus-architect`). Owner look 2026-12-23. One research row at a time: P2, then R1.

| Exit | Step | Lane |
|---|---|---|
| P2 | cover distribution prototype on `spike/instancing-patch`, ADR draft | lead (opus) |
| X1 | production `place(cell)`, kind table; merge after D1 | explorer (sonnet) |
| X2 | X1's cells drawn on piedmont, off by default | explorer (sonnet) |
| R1 | relief-aware material term on today's slope | lead (opus) |
| P1 | carried perf: X1 cost table, X0 cold field ms | explorer |

## O8 pre-bake list (landform-erosion O8, deferred until ground-textures O1-O4; owner, 2026-12-07)
O8 is the later planet-bake gate, after ground-textures O5 on the bench (owner, 2026-12-10). No erosion, lake or halo polish before then. Its entry list:
- the wobbly, wormy local relief (owner, 2026-12-11; frames 35510, 47911, 58210): attributed and prototyped in S-GroundTex-8 E3 (SPIKE-166, parked); the port is ADR 0144 (accepted), S-Erosion-10; O8's target: lake extent and sill recomputed on the final surface (owner, 2026-12-16)
- the region bake's grid form in L (S-Erosion-10 E1 step 0b; owner, 2026-12-18): K7 reads the regional change with the cubic B-spline, not the clamped Catmull-Rom (814 m lattice at regional cell edges); locate the four-fold part on slopes over 15 deg with stage dumps (K5, K6, K7); re-bake only on the owner's approval; E1's relative alignment gate tightens with it
- the planet stitch GEN-218 (beds, pockets, effective levels, drains across commit edges; ADR 0136 point 7; TEST-208); ADR 0117 with world-authoring O4/O5 in one schema step (WDEF-021); ADR 0110-0115's production sign-off;
- the LOD-aware halo (S-Erosion-8 E5; S-Erosion-9 S3: 2.4x the plain read against 1.5x), measured in O8's flight first;
- lake and bowl residuals: lake 4653's dry H1 square, sq-1599's same-level lake boundary (Tracked look items 4, 5), the alpine flat-basin and GEN-213 fill-plane check;
- K5 and K7 rib follow-ups (S-Erosion-9 E4 record: K5's 814 m family, a receiver-free K7 incision) and any kind-21 channel-range change ground-textures O1-O4 finds.

## Tracked
- **TEST-252 count drift** (verifier, 2026-12-21): plain `completed` 1319 against the frozen 1320 on 33c08384d (-1, 0.08 %); inside the bars, but residencies and capped must stay equal; on a recurrence keep the full table.
- **CI over BUILD-014's 16 min** (`ci-stats`, 2026-12-21): `windows (WARP) A+B 3/3` median 18.2 min (2/3 fixed by #2085: 18.1 -> 10.2).
- **Local tier C: `gpu_lit_stream_flicker` 300 s settle under parallel load** (lead, 2026-12-11): alone 82-161 s; a known class (`xtask/known-tier-c.txt`); reopen if CI fails it.
- **X1 low notes** (explorer, 2026-12-22): `cover_density` with an empty table skips the radius and table checks and reads height before liquid; GEN-241/242 lack three clauses (radius refusal, cap on the largest cell, finite height in `cover_density`).
- **E2 bound at 11-12, 12-13** (quarantined, CON-31): +3.6, +1.1 points over the bar against the direction-matched inside of a tile; the same-level tile-edge excess (+9.6, +7.2 at 11, 12) is raster at grazing incidence: only the horizon band where a coarsest tile is 2-5 rows tall, data continuous (S1, 2026-12-09); low priority.
- **TEST-252 field bound** ignored: crashes beside the gate (0xc0000005).
- **Region bake's BUDG requirement** (ADR 0136 point 6): bytes a cell, tile ceiling and the refusal of a set over the allowance; before the next region-size decision and any planet bake.
- **E1's residual streaming lag** (owner, 2026-12-05): ready-to-stable +14 s at the owner's pose against +5 s before #1822; addressed before O8's 20-minute flight (S-Erosion-8 E5, target <= +7.5 s).
- **Near-limit `planet-cache` `class_source_store::the_class_source_is_part_of_every_key`** (2026-12-03, crusader E5): 180 s kill under load, 82.6 s alone; each hit adds to the count.
- **Cut lakes and floating shores on main** (crusader E2, 2026-12-02; the O5 and O6 family; TEST-183): the lake rim read failed main on the 4-region bench (alpine 3 of 4 lakes, hills 1 of 1 at a straight H1-block edge, piedmont 2 of 2, coast 25 of 28); S-Erosion-9 E3 cleared the coast's rim cells; recheck the rest at O8.
- **S0 depends on the solve window until the window holds the place's catchment** (S-Erosion-4 E2, spikes 2026-12-01): at p3 S0 differs by 501.6 m (tile box, 592 cells) and 20.5 m (M1 window) from a converged one; windows of 1,401 cells or more agree to 0.002 m; GEN-172's window cut is not the cause (off: 501.6 m, 17.6 m). Absolute S0 reads (M1 basin depth) carry it; rows on one window compare. Package: `spikes/s0-window-dependence/results/results.md`; p1 and a fix not measured.
- **Near-limit `planet tests::a_region_of_a_regions_file_bakes_over_the_worlds_definition_and_items_and_opens_as_a_commit`** (2026-11-29, crusader #1717): 180 s fast-tier kill under other lanes' load (72-84 s alone); hits 2026-11-29, 12-03, 12-06, each cleared for one push only, CI judges. Runs alone since 2026-11-30 (BUILD-070's second rule, `.config/nextest.toml`); the 12-03 and 12-06 hits came after.
- **Layer 1 over REND-052 at low sun** (E2, 2026-12-08): 2.6-5.4 ms at every sunset pose, 3.3-4.8 ms alpine midday (budget 1.5); the largest item over its limit. Outside S-GroundTex-1.
- **RTX-only failures** (2026-12-08; CI adapters pass): `gpu_rivers` late-slot river (also at a9af0ceb6); source-pinned RTX hashes of `gpu_compact_blocks.rs:68` and `gpu_water.rs:291` differ (verifier, #1931; cause and start not attributed).
- **Atlas plan in the window** (E1, 2026-12-09): RTX stills: the first plan 1.6-1.7 ms a slot (Prefetch jobs), settled 0.17-0.23 ms; an in-window p99 once a closing window harness exists.
- **Material uniform holds 256 water levels; more draw no liquid** (E3, 2026-12-09, REND-080): the plan counts them (`smatd`).
- **Near-shore water pose before O5's BUDG-002 sign-off** (owner 2026-12-08): E2's water was the sea at the horizon (0.01-0.36 ms).
- **Editor close is slow at times** (owner, 2026-11-28, S-Region-Authoring smoke): closing the window sometimes takes a long while. Track only; no fix now. On a recurrence, note the run's command line and the seconds to exit.
- **Sea not meeting the coast; a coastal fade at river mouths** (owner, 2026-11-15): the runtime fades the erosion change toward 0 within 3 m above sea level (`COAST_FADE_M`, `erosion_layer.rs`), so the drawn coast differs from the store; decided with the next river or coast work (ADR 0129).
- **Runtime read of L flattens trenches** (quarantine, lead 2026-11-15): up to 2.9 m from the bake between centres near channels (G-SURF-I, review F3); fix at the source, the runtime read (GEN-188); owner decides the look. Quarantined: `bake_k7::the_runtime_surface_is_the_bake_surface_at_the_centres_and_within_a_step_at_the_lattice_nodes`, assertions unchanged.
- **River at a cube face edge** (REND-059, 2026-11-12): the store holds a segment crossing a face edge as two runs with a gap of about the H1 ratio in cells (a dry notch); the burn has the same dam, so drawn river and burned trench agree; the charts shear (x1.22 mid-edge, x1.41 at the corner). Fix (B): overlapping runs read by drawing and burn, width in metres through each face's metric: a store format change for the owner, with the face-seam work before the planet bake (REND-063 reserved).
- **Rock K residual** (#1216, seed 14 face 2): mountain 3 km relief p50 483 against 534 m, elevation p50 +170-225 m from the K spread, not the K mean; tune in a preview round. The carve's 1.55 GB at 12,288 cells: measure the peak against 8 GB (CON-21) on the next pass-1 run.
- **CI flake `gpu_stream_perf` lit-scene smoke** (2026-11-10): the 240 s limit hit on Windows WARP C 6 times (last 258 s, #1582); each further one adds to the count, no limit change. Times 130-240 s since a600c56b (ground-detail-patch); TEST-106's phase marks are read next time.
- **Flake: 0xc0000005 abort in `planet tests::the_erosion_options_are_viewer_options...`** (2026-11-26, crusader #1667): seen once; on a recurrence keep the full output.
- **Look item: piedmont stepped white shore** (S-Erosion-8 E1 look-review row 3; owner 2026-12-06: tracked): the foam band steps with the surface (K7's ribs; S-Erosion-9 E4 parked, its record). The deep-water grid (ATMO-013's waves) is parked after O8 (`docs/parking.md`).
- **Look items from S-Erosion-9's look-reviews, older than their rows** (lanes digest `look-S-Erosion-9-*`): (1) seabed colour on an inland bowl (alpine lake 40); (2) straight-edged colour blocks (alpine oblique30; coast lake 26); (3) stair steps along a shadow edge, unknown; (4) a dry H1 square in lake 4653's bowl; (5) stored-wet cells drawn as ground where two same-level lakes meet (sq-1599).
- **Look item: long straight thin line across the hills plateau** (S-Erosion-8 E1 look-review row 4; owner 2026-12-06: tracked): the hills bench commit's east edge (spikes, `look-S-Erosion-8-E1/item4-region-edge.md`); absent in a planet bake; the stitch is GEN-218 (O8).
- **Near-limit `planet-generators classes::the_mask_has_no_jump_where_the_nearest_or_the_second_plate_changes`** (2026-12-06, explorer E3): 180 s kill in the full parallel test-fast run, 20 s alone; prepush stops at the first failure; lanes rerun with `--no-fail-fast`. A BUILD item (one retry, or a longer limit) is due. Each further hit adds to the count.
- **Near-limit `water_cut::the_exact_minimum_cuts_a_node_at_its_bound`** (planet-frame, 2026-11-27, spikes #1684): 180 s timeout hit in two full-thread local prepushes; 3 s alone, 9.8 s at 10 test threads. Each further hit adds to the count, with no limit change.
- **Load timeout `gpu_world_field` streamed against sync** (2026-11-27, spikes #1674): 300 s in a local prepush under three lanes' load; 24 s alone. Not a known class yet; on a recurrence keep the full output.
- **Older flakes** (WARP, loaded runner): `gpu_window` flight test (once, 7.5 s). On a recurrence keep the full output.
- **Fill depth across a mountain cube edge** (keep-pits-seams, #1201): the seam gate passed on a tile seam; no mountain cube edge was in the stored faces. Blocks the planet bake (I6); run with the integrated-preview re-run.
- **`test fast` 220-1,345 s** (BUILD-014): 320-329 s on 2026-11-10; 1,243-1,345 s per prepush on 2026-12-18 (E1 PR 2, parallel agents' load); cause not attributed.
- **The WARP known-answer pins check nothing** (explorer, 2026-11-29): `gpu_water.rs:258` and `gpu_compact_blocks.rs:73` key their hash on WARP 10.0.26100.9711; CI's 33648 and this laptop's 9818 print "no hash recorded" and skip the comparison. Re-key per driver or compare against the recorded golden.
- **Local WARP driver changed** (2026-11-29, crusader): 10.0.26100.9818 here against the recorded 10.0.26100.33648; 16 of the 18 local RTX candidates are byte-identical on main and on change/lake-mask-node, so it is drift, not a change's. Goes through golden-review at the close (driver changes escalate to the owner's `/bless`).
- **Local `test gpu` worse since the display changes** (2026-11-09): solo on main 956-1,400 s: 2 WARP pins (`gpu_compact_blocks`, `gpu_water` lit frames), WARP aborts 0xc0000005 (intermittent), `gpu_skeleton` timeouts under CPU oversubscription (#1442; 10-14 s alone), `gpu_preflight`'s 8 s refusal limit load-sensitive (CON-31: the limit stays). A `gpu_skeleton` timeout on CI goes to the architect. CI judges tier C.
- **Ocean square at orbit** (owner, 2026-11-03): at 12,767 km over 20 N 30 E after 240 s of flight, a light square in a ring of dark blotches on the sea; not reproduced headless. Hypotheses: clipmap shadow on water (`--no-shadow-march`, J view), the water-node cut or never-evicted WaterBook, the shadow's temporal history; needs the owner's F9 bundle.
- **Fine-level bound looseness** (SPIKE-86): below 1 km over steep land 5.5 % of real-store poses cap leaves at levels 16-21; tile bounds are 5-37x the sampled range. Fix with M9 R4's bounds pyramid (SPIKE-83) or a per-octave tile bound, with a tier-A bound-vs-sampled test.
- **naga panic on a constant ground-detail octave** (SPIKE-67, 2026-10-31): naga 30.0.1 SPIR-V backend `block.rs:1022` "Expression [241] is not cached!" when the lit shader binds an octave to a constant (`let o = vec4<f32>(0.0);` in place of the 3 cm `gd_octave` call), Vulkan on the RTX; not reduced or reported upstream.
- **Frame tail** (SPIKE-44): `draw_plan_transient` 8-14 ms on a plan delivery (24-48 frames/min) + ~9 ms frame work drops a frame at 60 fps; ADR 0083 frame share.
- **Static memos** (CON-06): `global::landform_lattice` (generators) and the `class_inputs` cache (planet_cache, #1219) memoise pure per-definition functions; the bake's owner should pass them in. The full plumbing (about 1 lane-day, 18 call sites) comes after S-Erosion-1 (DEC crusader-1, 2026-11-29): it touches E2/E4's files.
- **Water cut keeps more nodes after the hill band** (#673): kept share 53-73 % (was 40-50 %); check the water pass's GPU time in the next perf window.
- **Authored items at scale** (SPIKE-29): cold plan over empty ground that sees a 5k/20k cluster 3.75/9.4 s; candidate: a per-cell bound aggregate (`spikes/edit-scale/results/results.md`).
- **Belt land and the polar relief** (`m9-generator-round-3`): belt land median 9.7 % against 13-23 % (seed 4 at 5.4 %, seed 14 at 7.9 %): gated with the convergent-only arc round; SPIKE-93 class bands approved (owner, 2026-11-02); seed 14's highest land 6.1 km against 7-9 km, its south polar land 31 % above 2 km. GEN-097 gates the p99 of the `k` steps; the class source may be wired into the bake.
- **WARP device removal with the compact format and the atmosphere**: test-only, accepted; the software smoke stays on the vertex format. Re-test when WARP, wgpu or Windows changes (Windows changed 2026-10-30).
- **Coastal water limits** (ADR 0071, ATMO-019): (a) steep coastal ground cut under the level above `B(W)` does not conduct (fix: a slope-aware wet floor, a store pass); (b) a band strip narrower than a parent's sample spacing can leave the parent dry. Measure if a dry coast is seen.
- **Ground-detail seams at LOD level boundaries** (2026-11-02): soil and moisture driver views are smooth at the seam pose, so the per-tile driver hypothesis is not supported; cause open.
