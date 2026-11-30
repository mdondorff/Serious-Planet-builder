# Log, S-Erosion-1 (2026-11-28 to 2026-11-29; the fragments of docs/log.d/ merged by `cargo xtask archive-milestone`, newest first)

- 2026-11-29 rivers-off-default: rivers off is the region bake's default (GEN-193, TEST-169; ADR 0132, E4 of S-Erosion-1)
- 2026-11-29 lake-mask-footprint (S-Erosion-1 side track): a lake node's mask sample is wet where any cell of its footprint is the lake's (REND-069, REND-065, TEST-170); coarse nodes draw the narrow lakes they cover
- 2026-11-29 epic-checks (S-Erosion-1 E5): spec-lint checks docs/epics/*.md (size, labels, outcome states, the [epic On] link both ways, an open outcome left, no finished epic live); plan prints a line per epic; archive-milestone moves finished epics; the sprint skills name the epic steps (BUILD-079, TEST-167)
- 2026-11-29 editor-rivers (S-Erosion-1 E1 follow-up): editor --rivers on|off (default on) reads the commits of that bake mode as ready; the open line names a non-default mode (VIEW-079, BUILD-078, TEST-168)
- 2026-11-29 ADR 0132 Two-grid river limits: B's rivers are off by default, proposed (explorer)
- 2026-11-28 region-keys-rivers (S-Erosion-1 E1): region_inputs_id hashes the K5, H1, lakes, K7, graph and format version constants (REGION_BAKE_VERSION removed); bake-region --rivers on|off (default on; off: no K7 burn, no graph; on byte-equal to before) (WDEF-019, GEN-177, BUILD-078, TEST-168)
