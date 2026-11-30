## ADDED Requirements

### Requirement: TEST-180 The F9 sun is recorded and read back
Tier-A tests SHALL cover the sun line (its round trip bit for bit, the local hours and declination of a sun and a position rebuilding that sun, malformed lines refused with their text), the path file and the bundle carrying it and reading it back, a file without it reading as before, and a pose's `sun_from` reading a path file and a bundle and refusing what cannot give a sun. A tier-C test SHALL show that the window's F9 files carry the same sun line.

Verify: A, C
Status: active
Source: lead 2026-11-30 (S-Erosion-3 E5), VIEW-084

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of VIEW-084 has an assertion that cites VIEW-084 and TEST-180
