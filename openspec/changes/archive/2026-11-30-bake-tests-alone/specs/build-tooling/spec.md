## MODIFIED Requirements

### Requirement: BUILD-070 The planet library's bake tests take slots in proportion to their work
The nextest profile SHALL give each of the planet library's bake tests that take 10 s or more in `test fast` (named one by one in one override, filter `package(=planet) and kind(lib)`) `threads-required = 4`, and each of them that still hits the slow-timeout when other work runs (named one by one in a second override that comes first, filter `kind(lib) and package(=planet)`) `threads-required = "num-test-threads"`, so it runs alone. It SHALL NOT give them a test group, a retry, a changed slow-timeout (the default's 180 s) or a changed test body.

Verify: A
Status: active
Source: Lead 2026-11-26 (after four prepushes of #1662 timed them out; tracked in #1666), lead 2026-11-30 (S4), BUILD-003, BUILD-045
Detail:
| Run (`planet-render`, `planet-editor`, `planet`, `xtask`; 816 tests; idle machine) | Total | Slowest bake test |
|---|---|---|
| before (no override) | 106.5 s | 95.6 s (`generate_bakes_the_class_source...`) |
| after (`threads-required = 4`) | 99.9 s | 68.1 s (`the_base_under_a_commit...`) |
- Before, with other work on the machine, two to four of them ran past 180 s (2026-11-25).
- A test group is not used: BUILD-003's software GPU tier rule keeps every test group to `gpu_all` tests, so tier A and B are not capped by groups.
- The list is the planet tests of 10 s or more in the before run; a new heavy bake test joins it.
- The 4 slots did not stop the 180 s kill of the region-bake tests (61-75 s alone, over 180 s in a full `test fast` beside other work; the tracked entry in `docs/status.md`, #1755 and two more hits on 2026-11-30): `a_region_of_a_regions_file_bakes_over_the_worlds_definition_and_items_and_opens_as_a_commit`, `the_base_under_a_commit_is_the_bakes_base_bit_for_bit_and_carries_the_commits_base_id` and `two_regions_baked_one_after_the_other_open_together_and_drop_out_when_an_edit_makes_them_stale` run alone.
- For a setting nextest takes the first override that matches a test, so the run-alone override comes before the 4-slot one, which still names the same tests.

#### Scenario: The override
- **WHEN** `.config/nextest.toml` is read
- **THEN** one override names the bake tests, sets `threads-required = 4`, and sets no slow-timeout and no test group
- **AND** an override before it names the region-bake tests that hit the kill, sets `threads-required = "num-test-threads"`, and sets no slow-timeout, no retries and no test group
