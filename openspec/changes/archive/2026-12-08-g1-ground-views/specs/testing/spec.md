## ADDED Requirements

### Requirement: TEST-216 The endpoint views are tested at tiers A, B and C
Tier-A tests SHALL cover the names, the shader indices and the f64 colour function of the endpoint views (REND-075). A tier-B test (`oracle_ground_shading.rs`) SHALL run the shader's `endpoint_colour` from a compute entry against that function within declared bounds. Tier-C tests SHALL draw the three views on the lit path without the atmosphere (`gpu_shading.rs`) and through the atmosphere path of the material bench (`gpu_bench.rs`), the goldens of the other views unchanged.

Verify: A, B, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 PR 2), owner 2026-12-07 (P2, P3), REND-075
Detail:
- tier A (`crates/frame/tests/endpoint_views.rs`): the old views keep their indices and the three new ones come after them, in the order material, normal, footprint;
- tier A: each material wins with the largest weight, the first of equal weights wins, no weight gives black, and no two materials share a colour;
- tier A: the normal view of a normal of any length is `n / 2 + 1 / 2` of the unit normal;
- tier A: the footprint view is the dark blue at 1 mm, the yellow at 1 km, clamps outside, and a sixth of the way at 1 cm;
- tier B, bounds derived in the test header before the cases: the material colour within 1e-7 (the palette is f32 constants; the choice compares the same f32 numbers);
- tier B: the normal within 1e-6 (an inverse-square-root normalisation of a relative error of 2^-21);
- tier B: the footprint within 5e-7 (a `log2` of 3 ulp at a magnitude of at most 10 over a span of 19.93, and a mix);
- tier B cases: random weights, ties of two random weights, the first, a middle and the last of six equal weights, the top two equal, all-zero weights, normals of length 0.5 to 2, footprints from 1 um to 10 km and the ends of the scale;
- tier C, lit path without the atmosphere: every covered pixel of the material view is a palette colour or black and some are not black;
- tier C, lit path: every pixel of the normal view has a unit normal, and the normal view with the ground detail on differs from the one with it off on a fifth of the ground (the detail's tilt reaches the view);
- tier C, lit path: every pixel of the footprint view lies on the blue to yellow line and the footprint varies by a factor of 2 or more over the picture;
- tier C, the bench's atmosphere path: from 1.8 m the median red of the rows 47 to 52 of a 160 x 90 frame, just under the horizon, exceeds that of the rows 82 to 87 at the bottom by 20 of 255 in the footprint view (the pose label's text stays out of a median);
- tier C, the bench's atmosphere path: in the material view from 5 km above the pad, 95 % of the pixels of a patch of ground (rows 10 to 30, columns 60 to 100, within 2.3 km of the pad's centre, where the plain and the pad are both sand) that are not the label's text lie within 3/255 of the commonest colour, and the patch holds over 200 such pixels;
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
