## ADDED Requirements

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
