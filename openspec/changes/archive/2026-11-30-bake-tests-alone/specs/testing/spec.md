## MODIFIED Requirements

### Requirement: TEST-156 The planet bake tests' slot rule is checked
A tier-A test SHALL check BUILD-070's overrides: the 4-slot one (`threads-required = 4`, no slow-timeout, no test group, at least 20 names, no name twice, and each name's function a `#[test]` function of `crates/app/src`) and the run-alone one, which comes before it in the file (`threads-required = "num-test-threads"`, no slow-timeout, no retries, no test group, at least 3 names, each a `#[test]` function of `crates/app/src`).

Verify: A
Status: active
Source: Lead 2026-11-26, lead 2026-11-30 (S4), BUILD-070

#### Scenario: A renamed test
- **WHEN** a name in the override is not a function of `crates/app/src`
- **THEN** the test fails, naming it
