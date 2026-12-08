## Why
S-GroundTex-1 D1 (owner, 2026-12-08; lead order #211): the ground share is 2.0 ms of per-pixel ground shading (today's material map plus the materials of O3), replacing REND-044's 1.5 ms of the material map; the share of terrain, water and shadows in BUDG-002 stays 5.0 ms. E2's baseline: today's material map costs 1.2 to 2.9 ms on the bench's poses.

## What Changes
- REND-044 (modified): the title, the text and the scenario say "the ground shading costs at most 2.0 ms of the terrain pass"; the measure is unchanged (the full draw minus the build with the ground shading compiled out, `MeasureVariant::NoMaterial`); the scenario is 5.5 ms full and 3 ms without (2.5 ms fails), and 1.7 ms is within 20 %.
- BUDG-002 (modified): inside terrain's share, shadow layer 1 has 1.5 ms (REND-052) and the per-pixel ground shading 2.0 ms (REND-044).
- `COST_BUDGET_MS` in `crates/app/src/stills.rs` is 2.0 and the cost verdict's test uses the new numbers. `accept_m8.rs` keeps 1.5 ms: it is M8's historical acceptance.
- No new ID, no shader, stage or golden change; the `shadow-cost` log carries the budget it was judged against (`budget_ms`).

## Impact
- Specs: renderer (REND-044), compute-budgets (BUDG-002). Code: `crates/app/src/stills.rs` only.
- Not in this change: layer 1's 1.5 ms (REND-052; layer 1 at low sun is tracked outside the sprint), the sprint's D1 row (the lead's).
