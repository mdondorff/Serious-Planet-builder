## ADDED Requirements

### Requirement: TEST-216 The endpoint views are tested at tiers A, B and C
Tier-A tests SHALL cover the names, the shader indices and the f64 colour function of the endpoint views (REND-075). A tier-B test (`oracle_ground_shading.rs`) SHALL run the shader's `endpoint_colour` from a compute entry against that function within declared bounds. Tier-C tests SHALL draw the three views on the lit path without the atmosphere (`gpu_shading.rs`) and through the atmosphere path of the material bench (`gpu_bench.rs`), the goldens of the other views unchanged.

Verify: A, B, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 PR 2), owner 2026-12-07 (P2, P3), REND-075
Detail:
- tier A (`crates/frame/tests/endpoint_views.rs`): the old views keep their indices, `material`, `normal` and `footprint` are 11 to 13, `ShadeView::ALL` has 14; each material wins with the largest weight, the first of equal weights wins, no weight gives black, no two materials share a colour; the normal view of a normal of any length is `n / 2 + 1 / 2` of the unit normal; the footprint view is the dark blue at 1 mm, the yellow at 1 km, clamps outside, and a sixth of the way at 1 cm;
- tier B bounds, declared in the test header before the cases: the material colour within 1e-7 (the palette is f32 constants; the choice compares the same f32 numbers), the normal within 2e-6, the footprint within 5e-6 (an f32 `log2` of at most 30 in magnitude over a span of 19.93, and a mix); the cases cover ties, zeros, all-zero weights, normals of length 0.5 to 2 and footprints from 1 um to 10 km with the clamps;
- tier C, lit path without the atmosphere: every covered pixel of the material view is a palette colour or black and some are not black, every pixel of the normal view has a unit normal, every pixel of the footprint view lies on the blue to yellow line and the footprint varies by a factor of 2 or more over the picture;
- tier C, the bench's atmosphere path: from 1.8 m the footprint view is yellower under the horizon than at the bottom of the frame (a row-band median), and a patch of the flat pad holds one flat colour in the material view (95 % of its pixels, the pose label's text excluded, within 3/255 of the commonest colour);
- the goldens and the tests of the other views pass unchanged: no golden candidate.

#### Scenario: The twin
- **WHEN** `cargo xtask test fast` runs
- **THEN** the colour function and the indices hold

#### Scenario: The oracle
- **WHEN** `cargo xtask test` runs tier B
- **THEN** the shader's colours agree with the twin within the bounds

#### Scenario: The pictures
- **WHEN** `cargo xtask test gpu` runs
- **THEN** the views draw on both lit paths and no other view's picture changes
