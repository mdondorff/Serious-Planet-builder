## ADDED Requirements

### Requirement: TEST-234 The look layers are tested against CPU twins, at the gate's bars and for their cost
REND-093 SHALL be tested: at tier A, LOOK-017's keys (defaults, ranges, migration) and their packing into the uniform; at tier B, against CPU twins from compute entries, the height blend (the formula exactly: weights 0 and 1, the sum, continuity), GEN-222's km octaves (within TEST-226's 2e-6) and the 8 m octave's gradient against the CPU's derivative, and the composite's bounds as in TEST-232; at tier C, the keys at 0 drawing REND-091's frame byte for byte; and at the gate: REND-081, 082, 084, 085 and 086 no worse than REND-091's, REND-083 (c) in its local form at most 1 m on the ramp, REND-087 at most 2 % per set at 30 degrees, and the lit ground's cost at most 0.4 ms above REND-091's on the RTX.

Verify: A, B, C, D
Status: planned
Source: Lead 2026-12-11 (S-GroundTex-5 E4, the IDs), SPIKE-163, TEST-232, the bars of SPIKE rock-grass-reqs (REND-081 to 087)
Detail:
- REND-083 (c)'s local form (SPIKE-163): over the ramp's rows (slope 20 to 50 degrees over 200 m, break-up 24 m and 6 m), the length of the runs where the blended rock share is between 0.1 and 0.9; the rows' mean-luminance form averages a moving boundary and reads 40 to 47 m for any blend;
- the cost: E1 against E1 with the layers at the 13 baseline poses (a window from the lead);
- the look (the descents and the 13 stills) is the owner's at D1.

#### Scenario: The gate
- **WHEN** the layers run with LOOK-017's defaults on the twin, the ramp and the 13 baseline poses
- **THEN** REND-081, 082, 084, 085 and 086 are no worse than REND-091's, REND-083 (c)'s local form is at most 1 m, REND-087 is at most 2 % per set at 30 degrees, and the RTX cost is at most 0.4 ms above REND-091's
