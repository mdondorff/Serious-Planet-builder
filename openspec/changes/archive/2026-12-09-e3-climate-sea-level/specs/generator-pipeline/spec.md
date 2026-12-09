## MODIFIED Requirements

### Requirement: GEN-021 Climate field of a tile
A tile SHALL carry its climate (ADR 0039 point 2): the temperature at sea level T0 in degrees C (GEN-220) and the precipitation in mm per year at 9 x 9 points, texel `(a, b)` at tile sample `(a, b)` of a tile grid of 8 cells, two f16 values per texel, 324 bytes per tile, (the compact tile's climate block in its slot, GEN-025). It is a **field** (ADR 0035 point 1): it is produced by a generator, stored and keyed with the tile and read by the renderer, so it has its own implementation id (`cpu-climate-v1`) and version, and one implementation per cache with the CPU canonical (CON-07). Its values come from the global bake read with the integer reader of ADR 0027 (`read_tile_sample`, by every field over a bake: the terrain field and the eroded field; a wrapper of a field, such as the streamer's cancellable one, delegates `climate`, `climate_version_word` and `heights_and_climate` so a tile built through it has the key and the climate of the inner field; lattice position from integers, face-edge-symmetric interpolation, `READER_VERSION`); the bake's lattice temperature, made with the bake's own elevation, is converted to T0 per lattice sample before the read (GEN-220); a field without a bake (the reference generator, synthetic fields) takes the analytic global-coarse function of its seed at sea level at the same directions, a pure function of `(seed, mapping, tile)`. Both producers measure latitude in COORD's axes: +z is the north pole, so at +z the climate is that of latitude 90, at -z that of latitude -90 and at +x and +y that of the equator (the analytic function once took the latitude from the y component, which put its poles at +-y; fixed with `GLOBAL_VERSION` 3, whose bump re-keys every tile through the version word). The stored value SHALL be the f16 rounding (round to nearest, ties to even) of the reader's f32 value, computed with integer arithmetic and `libm` only, so the CPU result is the definition of the field, the implementation id `cpu-climate-v1` is part of the version word, the GPU decode (`unpack2x16float`) is exact and CON-14's CPU/GPU bound for this field is zero; against the bake the rounding costs at most 2^-11 of the value (declared quantisation: half a step, at most 0.008 degrees below 16 C and 0.016 below 32 C, 2 mm of precipitation below 2,048 mm and 4 mm below 4,096 mm; the field's range is 0 to 4,500 mm), a deviation from ADR 0039's "abs 0.01 degrees and 0.1 mm" that f16 cannot meet for large values, recorded here. The version word that enters every mesh key and persistent mesh key (`PARAM_CLIMATE_VERSION`) SHALL cover the climate version, `READER_VERSION` and `GLOBAL_VERSION`. Texels SHALL be bit-identical across runs, thread counts and operating systems, with known answers, neighbouring tiles SHALL share their border texels bit for bit (also across face edges), and an unreadable block SHALL be an error naming it (recorded like a height's, never a default).

Verify: A, C
Status: active
Source: ADR 0039 point 2, ADR 0027, ADR 0035, ADR 0033, CON-07, CON-14, CON-05, GEN-025, ADR 0062, GEN-220

#### Scenario: f16 rounding
- **WHEN** every finite f16 is decoded and re-encoded, and values at ties, at the largest finite value, at the subnormal range and beyond it are encoded
- **THEN** every round trip is exact, ties go to even, overflow gives infinity and the error of a normal value is at most 2^-11 relative

#### Scenario: Values from the bake
- **WHEN** the climate of tiles at several levels and faces is built over a bake and compared with `read_tile_sample` at the 81 positions
- **THEN** each texel is the f16 rounding of the reader's sea-level temperature (the bake's temperature plus the lapse of its elevation) and precipitation

#### Scenario: Shared borders
- **WHEN** neighbouring tiles of one face and tiles of different faces that share a border are built
- **THEN** texels at bit-equal directions are bit-equal

#### Scenario: Determinism
- **WHEN** the climate of 24 tiles is built on 1, 5 and 24 threads
- **THEN** the content hashes are equal to each other and to the committed known answers, and the version word equals its committed value

#### Scenario: Storage
- **WHEN** a compact tile of a field is built
- **THEN** it carries the climate of the field at the tile's 81 points, its climate block is 324 bytes in its slot, its texels are 8,712 bytes and hold no climate, and a field with another climate version word has another mesh key

#### Scenario: Fields over a bake
- **WHEN** the terrain field and the eroded field are built over a bake, and a tile is built through the streamer's cancellable wrapper of each
- **THEN** their climate is the reader's (not the analytic function's), their version word is the bake's, and the wrapped tile equals the unwrapped one including its key and climate

#### Scenario: Interpolation
- **WHEN** the texture is sampled at texel positions and between them
- **THEN** a texel position gives the texel, a midpoint the mean, and a vertex at a texel position takes the texel's value

#### Scenario: Latitude axis
- **WHEN** the climate texture is built (analytically and over a bake) for the tile at the +z pole, the tile at the -z pole and a tile on the equator at +x
- **THEN** the temperature texels at both poles are at least 30 degrees C colder than the equator's, and the version word names the current `GLOBAL_VERSION`

## ADDED Requirements

### Requirement: GEN-220 The climate block stores the temperature at sea level and the fragment applies the lapse with its own height
The climate block's temperature SHALL be the temperature at sea level T0, and the temperature at a point at height `h` metres above the datum (the reference surface where the bake's sea level is 0, not the water level W) SHALL be `T0 - LAPSE_C_PER_KM * max(h, 0) / 1000` with the climate's own lapse rate (`global::LAPSE_C_PER_KM`, 6.5 K per km): the fragment and the CPU query (`ClimateTexture::sample_at`) apply it with the same constant (CON-28), the shader's copy of the constant formed from the Rust one.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E3, order #217), owner, 2026-12-08 (S-GroundTex-1: one atlas and the climate at sea level), SPIKE-156, GEN-021, CON-28, CON-14
Detail:
- T0 has no height term: a field without a bake takes it from its seed and the texel's direction (`temperature_c(seed, d, 0)`), so it does not depend on the field's heights; the precipitation is as before;
- a bake's lattice temperature was made with the bake's own elevation `e` (as the source gives it, the body's relief scale included, so the fragment's lapse at the scaled mesh height gives back the bake's own temperature, GEN-033): the reader's source converts each lattice sample to `T + LAPSE_C_PER_KM * max(e, 0) / 1000` before the integer reader reads it, so the block is the reader's value of T0 (interpolated in the lattice's own cells like every channel);
- the stored value is the f16 rounding of T0 (GEN-021's declared quantisation); the shader's decode is exact and its lapse is one f32 product, so the shader's temperature is within 0.01 K of the twin's (`sample_at` in f64 over the stored words) from 100 m below the datum to 9,000 m;
- `CLIMATE_VERSION` 2 and `HEIGHT_CLIMATE_VERSION` 2: the version words change, so every mesh key changes; the committed known answers of the climate content hashes are re-recorded;
- bound (S-GroundTex-2 E3): the iso-line of a temperature moves by less than 5 m from one level of the plan to the next on the knee fixture (a coast from which the ground rises 1 : 1 to 300 m, so its height crosses 100 to 300 m over 200 m of ground); the construction before this change moves it by up to 1,400 m, which the test shows. The block's f16 step (GEN-021) limits the bound to steep lapses: on the gentle `lod-step` ramp (0.4 K a km) the same rounding moves an iso-line by about 8 m per pair (measured once, not asserted), which is the block's declared quantisation; the bound is for the block with the point's true height, the mesh heights of the levels being the normals' business (E2);
- the coupled lens (VIEW-053) stores its lens colour plus the lapse of the lens's own height, so the fragment's lapse returns the lens value to within the sub-cell difference of the two heights.

#### Scenario: Sea level
- **WHEN** the climate of one tile is built from fields whose heights differ by hundreds of metres
- **THEN** the temperature texels are equal, and over a bake they are the reader's value of the lattice's temperature plus the lapse of its elevation

#### Scenario: The lapse is applied with the fragment's height
- **WHEN** the temperature is taken at heights below the datum, at it and 1,000 and 9,000 m above it
- **THEN** it is T0 below and at the datum, and T0 less 6.5 and 58.5 K above it, on the CPU and in the shader to 0.01 K

#### Scenario: The iso-line over the levels
- **WHEN** the iso-line of several temperatures is found on the knee fixture from the blocks of consecutive levels, 8 to 17, with the point's true height
- **THEN** it moves by less than 5 m per level pair
