## ADDED Requirements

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
- a full memo starts a shard over and a block made again has the same bits, and so does the slope factors' memo;
- the water halo refuses `LiveLakes` in place of its base, and a tile that holds bowl cells is never certified lake free;
- a floored rim beyond a bowl 2 cells wide is drawn at or above its lake's level (the bowl and its rim are wet), and the water halo refuses a lake mask on another grid than the layer's;
- the falsifier of the wet estimate, tier A: the count of pixels that are wet by a direct read (the plain surface at or under the sea, or a baked lake cell) and have a halo weight over 0 is 0 over synthetic cliff coasts (a wall of 5 to 300 m straight into the sea at the production geometry);
- the falsifier of the wet estimate, reported evidence and not a tier: the same count over a random sample of each of the four bench regions (`e1_bars`, in the PR body);
- in the viewer: a bay and a long channel dug in and beside a lake leave the smoothed height at the shore the plain height and the flood, the tint and the water agreeing (the flood is decided on the drawn surface).

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of GEN-205 that fixes a result has an assertion that cites GEN-205 and TEST-189

