## ADDED Requirements

### Requirement: TEST-180 The F9 sun is recorded and read back
Tier-A tests SHALL cover the sun line (its round trip bit for bit, the local hours and declination of a sun and a position rebuilding that sun, malformed lines refused with their text), the path file and the bundle carrying it and reading it back, a file without it reading as before, and a pose's `sun_from` reading a path file and a bundle and refusing what cannot give a sun. A tier-C test SHALL show that the window's F9 files carry the same sun line.

Verify: A, C
Status: active
Source: lead 2026-11-30 (S-Erosion-3 E5), VIEW-084

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of VIEW-084 has an assertion that cites VIEW-084 and TEST-180

## MODIFIED Requirements

### Requirement: TEST-050 Poses file
The poses file (TOML) SHALL hold the keys of the table; a bad value SHALL be refused naming the key and the value. A key the table does not list (`chunk_timeout_s`, `horizon_cell_m`, `coarse_horizon`) SHALL be ignored.

| Key | Meaning | Default |
|---|---|---|
| `[place]` `anchor = "largest-river"` | largest river, at least `min_height_m` high (0) | or `lat`, `lon` |
| `[[pose]]` `name` | names the PNG | required |
| `altitude_m`, `back_m` | eye over the ground; behind the anchor | required |
| `heading_deg`, `pitch_deg` | clockwise from north; down | required |
| `sun_local_hours` | local solar time, or `sun_from` an F9 file (VIEW-084) | required |
| `sun_declination_deg` | degrees | 0 |

Verify: A
Status: active
Source: TEST-048

#### Scenario: A bad value
- **WHEN** `heading_deg` is a string, or `pitch_deg` is missing, or a name is given twice
- **THEN** the file is refused naming the key and the value
