## MODIFIED Requirements

### Requirement: VIEW-066 --channels fills the driver block from the commit's kind 21 channels
The viewer and the stills SHALL take `--channels on|off` (off by default). `on` SHALL be refused without a commit of the new chain to read (`--erosion on`, `--commit` or `--regions`), and refused over a commit that names no kind 21 channels, naming the commit's folder; over a commit that names them it SHALL fill the driver block of the compact tiles from the reader of STRM-075 (GEN-119). The baked channels of the legacy layer store (kinds 14 and 15) are retired (ADR 0135). The default look's picture SHALL not change (GEN-073).

Verify: A
Status: active
Source: planner inbox #65 (2026-11-05), ground-channels-2b, VIEW-062, GEN-119; lead 2026-12-07 (S-GroundTex-1 E5, the reader of STRM-075)

#### Scenario: The option
- **WHEN** `--channels on` is given without a commit to read, with a bad value, over a commit that names no channels, and over a commit that names them
- **THEN** the first two are refused naming the option, the third naming the commit's folder, and the fourth opens, and the erosion note says the driver block is read from the kind 21 channels
