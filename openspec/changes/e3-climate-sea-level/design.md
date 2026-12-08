## Context
The climate block (GEN-021) holds the temperature and the precipitation at 9 x 9 points of a tile. Today the temperature is the bake's, made with the bake's elevation by `global::temperature_c` (`30 - 55 sin^2(lat) - 6.5 max(h, 0)/1000 + noise`). The lapse term has a knee at sea level and a steep slope on a ramp; nine samples per tile edge cut it at the tile's own spacing, so the interpolated iso-line moves between levels.

## Decisions
1. The block stores T0, the same formula at height 0. The shader's `tile_climate` subtracts `LAPSE_C_PER_M * max(in.height, 0)`, the height above the datum (the reference surface the bake's sea level 0 is on; not the water level W, so the climate does not move with it). One Rust constant (`global::LAPSE_C_PER_KM`) feeds `temperature_c`, `ClimateTexture::sample_at` and the shader text (`{LAPSE_C_PER_M}`, as `{CLIMATE_WORD}` is). No new globals, no new binding.
2. A bake's lattice holds T made with its elevation. A `LatticeSource` adapter (`SeaLevelLattice`) converts each lattice sample to T0 (`T + LAPSE * max(e, 0) / 1000`, `e` the elevation the source gives, the relief scale included, so the fragment's lapse at the scaled mesh height gives back the bake's temperature, GEN-033), and `climate_tile_direct` reads through it, so the integer reader, the face-edge symmetry and the gathered batch (GEN-020) are unchanged. A relief scale moves no climate: the block holds the temperature at sea level that the scaled relief's lapse returns to the bake's own.
3. A field without a bake: `height_climate` and `analytic_climate` take T0 from `temperature_c(seed, d, 0)`; `height_climate` no longer reads the field's heights (its parameter goes).
4. The coupled lens stores `lens colour + lapse(z)` with its own height `z`, so the lapse at the lens's fragment returns the colour to within the difference of the interpolated `z` and the mesh height.
5. The twin of the shader's reads in `materialbench::tile_reads` subtracts the lapse at the field's height at the point.

## Earth-specific values (ADR 0108 point 4)
| Value | Default | Unit | Source | Held by |
|---|---|---|---|---|
| `global::LAPSE_C_PER_KM` | 6.5 | K per km | Earth's standard atmosphere; the value `temperature_c` always used (`docs/design/adr-a3-earth-audit.md`, climate row) | no world-definition parameter yet |

## Risks
- Every mesh key changes (the climate version word); stored meshes and bundles of the old version are refused as for any version bump.
- Lit and temperature goldens change by the fragment's lapse: declared, `golden-review`.
- The shader copy of `tile_climate` reads `in.height`: the reference renderer's `tile_climate` (zeros) is unchanged.
