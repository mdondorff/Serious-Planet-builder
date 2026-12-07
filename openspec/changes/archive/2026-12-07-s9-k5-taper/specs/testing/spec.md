## ADDED Requirements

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

## MODIFIED Requirements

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
