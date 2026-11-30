## ADDED Requirements

### Requirement: TEST-175 The look-compare tool on fixtures
Tier-A tests SHALL cover the command line (a variant's options, the refusals of BUILD-085, the `capture-stills` arguments, `variants.txt` and the step-row arguments), the difference panel and its numbers on synthetic stills, the composed sheet's layout, the sheets of the poses every variant has, `index.md`, and the step scale of `look-sheet --steps` on a crop store.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-2 E1), BUILD-085, TEST-158

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of BUILD-085 has an assertion that cites BUILD-085 and TEST-175, and no test needs a GPU

