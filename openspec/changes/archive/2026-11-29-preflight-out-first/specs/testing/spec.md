## ADDED Requirements

### Requirement: TEST-174 A bad preflight report path is refused before any setup
A preflight run (`test-render --scene preflight`, smoke or measured) SHALL check its `--out` before it asks for an adapter or sets up a world: a path that is not a directory is refused with `give a directory`, the directory is made, and `--out` absent writes no file.
The check SHALL be a pure option and file-system check, so the refusal does not depend on the machine's load.

Verify: A, C
Status: active
Source: lead 2026-11-29 (side track 2; status Tracked "Local test gpu worse": the refusal took 47 s under load against its 8 s limit), TEST-040

#### Scenario: A bad path
- **WHEN** a preflight run is given `--out report.json`
- **THEN** the run returns the refusal within 500 ms of the check, before the adapter is asked for, and the test of TEST-040 keeps its 8 s limit
