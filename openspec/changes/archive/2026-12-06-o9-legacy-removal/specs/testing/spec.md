## MODIFIED Requirements

### Requirement: TEST-168 A region's identity holds the stage versions and the rivers flag
Tier-A tests SHALL check that `region_inputs_id` holds the version constants `region_stage_versions` lists (each equal to its stage's own), that raising any one moves the id, and that the fixture commit's bytes stay pinned while every version is as measured.
They SHALL bake the TEST-125 fixture with `rivers` off and check the scenario below, that rivers on keeps the identity it had before the flag, that `bake-region` takes `--rivers on|off` (BUILD-078), and that a commit of one mode is not `ready` for the other.
The editor tests SHALL bake two regions in the default mode (rivers off), open them together (VIEW-079) and see an editor asked for rivers open none.


Verify: A
Status: active
Source: lead 2026-11-28 (S-Erosion-1 E1), GEN-193, WDEF-019, GEN-177, BUILD-078, TEST-125, TEST-165
Detail: the entry `channel lines` is a frozen constant, `LEGACY_CHANNEL_LINES_VERSION`, until the next stage version change replaces it (the legacy chain that owned the version is retired).

#### Scenario: A stage changes
- **WHEN** one of the K5, H1 or K7 version constants is raised
- **THEN** every region commit of the world reads `stale` with no other edit

#### Scenario: Rivers off
- **WHEN** the fixture region is baked with `rivers` off and with it on
- **THEN** the first has no graph and no burnt channel, both are the same bytes at any thread count, and each commit is `stale` for the other mode
