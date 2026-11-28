## ADDED Requirements

### Requirement: TEST-168 A region's identity holds the stage versions and the rivers flag
Tier-A tests SHALL check that `region_inputs_id` is the class inputs' key, the definition's hash and the version constants `region_stage_versions` lists, that its K5, H1 and K7 entries are the stages' own constants, and that raising any one entry moves the id to a value no other entry's raise gives.
They SHALL bake the fixture region of TEST-125 with `rivers` off and see no graph, no channel and the same bytes at one and eight threads, and see its identity and bytes differ from the bake with rivers.
They SHALL check that a spec with rivers on has the identity it had before the flag, that `bake-region` takes `--rivers on|off` (BUILD-078), and that a commit of one mode is not `ready` for the other.

Verify: A
Status: active
Source: lead 2026-11-28 (S-Erosion-1 E1), WDEF-019, GEN-177, BUILD-078, TEST-125, TEST-165

#### Scenario: A stage changes
- **WHEN** one of the K5, H1 or K7 version constants is raised
- **THEN** every region commit of the world reads `stale` with no other edit

#### Scenario: Rivers off
- **WHEN** the fixture region is baked with `rivers` off and with it on
- **THEN** the first has no graph and no burnt channel, both are the same bytes at any thread count, and each commit is `stale` for the other mode
