## ADDED Requirements

### Requirement: REND-075 The lit ground has endpoint views of its shading: material, shading normal and footprint
The lit terrain SHALL offer three endpoint views of the ground shading on both lit paths, appended to `ShadeView` after the existing views (indices 11 to 13; the others keep theirs): `material`, the flat colour of the dominant material of the weights (the first of equal weights; black where none is on); `normal`, the shading normal of the ground (the tile's normal with the ground detail's tilt) as `n / 2 + 1 / 2`; and `footprint`, the footprint of a pixel on the ground, 1 mm to 1 km on a logarithmic scale from dark blue to yellow. No other view SHALL change; `material` and `normal` SHALL not need the ground detail's strength.

Verify: A, B, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 PR 2: views for dominant material, shading normal, footprint), epic ground-textures O1, REND-074, REND-076, CON-18
Detail:
- the colours of the materials, in the order of the weights: rock (0.50, 0.50, 0.55), sand (0.90, 0.80, 0.40), grass (0.20, 0.70, 0.20), soil (0.50, 0.30, 0.15), scree (0.80, 0.55, 0.45), wet ground (0.10, 0.30, 0.80);
- the footprint colour is `mix(dark blue (0.05, 0.10, 0.45), yellow (0.95, 0.90, 0.20), t)` with `t` the log10 of the footprint over 1 mm, divided by 6 decades, clamped to [0, 1];
- the weights are those of the ground detail: `material_weights` over the slope cosine with the patch break-up, the height, the climate, the driver and the channel slots;
- the footprint is `max |fwidth(local)|` in metres;
- the normal is the one `ground_detail` returns, the tile's normal tilted by the detail's octaves in proportion to its strength;
- the views are written as the radiance of a surface facing the sun (`/ pi`) like the other false-colour views;
- the pure colour function exists twice: `look::shading::endpoint_view_colour` (f64) and the shader's `endpoint_colour`;
- the CPU reference `terrain_radiance` shows no material and a footprint of 1 mm for them, since the weights and the footprint are the ground detail's;
- `ground_detail` returns the weights and the footprint;
- its early return for a strength of 0 is unchanged for every other view and skipped for these three, so no other view's code path changes;
- the water pass is not changed: under these views it draws as under the views 4 to 10;
- not changed: the viewer's J cycle (five views) and the look file's view names beyond the three new names.

#### Scenario: The material view
- **WHEN** the material view is drawn over the bench's flat pad
- **THEN** the pad shows the one flat colour of its dominant material

#### Scenario: The footprint view
- **WHEN** the footprint view is drawn from 1.8 m over flat ground
- **THEN** the red channel is lower at the bottom of the frame than just under the horizon (bluer at the bottom, yellower under the horizon)
