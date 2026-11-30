## ADDED Requirements

### Requirement: TEST-176 The side-track route and its section on fixtures
Tier-A tests SHALL cover the section's reading and its checks (the two lists, `none`, unique `S<n>` IDs, at most three open, a source and `no, because ...`, the states), the route (an open item admitted; a done, unlisted or missing one refused; the manifest, a named golden and a named constant refused; an unnamed golden and constant allowed), the constants a diff changes, `--diff-file`, and the section's cap outside the sprint file's 4,096 bytes.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-2 E2), BUILD-086, BUILD-076

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of BUILD-086 and of BUILD-076's side-track scenario has an assertion that cites its ID and TEST-176
