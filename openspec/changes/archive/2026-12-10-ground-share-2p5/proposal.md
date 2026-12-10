## Why
S-GroundTex-4 D2 (owner via Carbon's review, 2026-12-10; the lead's order the same day) chose option A: widen REND-044 to 2.5 ms. Options B+, C and D are rejected.

The basis is E4's numbers (`spikes/sgt4-e4/results/`, #1978). With E1 feeding M2 at level 11, front to back, the 13 baseline poses measure:

| Pass | Median |
|---|---|
| per-pixel ground shading | 2.11 to 3.39 ms (hills 2.12 to 2.26, piedmont 2.11 to 2.44, coast 2.11 to 2.42, alpine 2.65 to 3.39) |
| terrain pass | 3.65 to 5.63 ms |

## What Changes
- REND-044 (modified): the per-pixel ground shading costs at most 2.5 ms of the terrain pass (was 2.0 ms). The measure is unchanged.
- REND-044's scenario becomes a 6.0 ms full draw against a 3 ms draw without the ground shading. That pose fails at 3.0 ms; a pose at 2.1 ms is flagged as within 20 %.
- BUDG-002 (modified): the extra 0.5 ms comes out of the frame's headroom. The 16.6 ms frame is unchanged:

  | Share | Before (ms) | After (ms) |
  |---|---|---|
  | terrain, water and shadows | 5.0 | 5.5 |
  | sky and weather | 3.0 | 3.0 |
  | physics | 0.5 | 0.5 |
  | game rendering | 4.0 | 4.0 |
  | post and present | 1.0 | 1.0 |
  | headroom | 3.1 | 2.6 |
  | frame | 16.6 | 16.6 |

- Inside terrain's share, shadow layer 1 stays 1.5 ms (REND-052) and the per-pixel ground shading is 2.5 ms (REND-044).
- `COST_BUDGET_MS` in `crates/app/src/stills.rs` becomes 2.5, and the cost verdict's test uses the new numbers. `accept_m8.rs` keeps 1.5 ms: it is M8's historical acceptance.
- No new ID, and no shader, stage or golden change.

## Impact
- Specs: renderer (REND-044), compute-budgets (BUDG-002).
- Code: `crates/app/src/stills.rs` only.
- Not in this change: the sprint's D2 row (the lead's), E4's promotion, and explorer's grouped front-to-back order (REND-089).
