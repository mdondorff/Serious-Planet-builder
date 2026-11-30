## ADDED Requirements

### Requirement: TEST-173 An F9 capture is no stall
The stall probe (VIEW-056) SHALL take the time an F9 capture spends writing the repro files and the screenshot (VIEW-024) off the frame's clock: a frame is a stall when its time without the capture reaches the limit, and the capture's phase keeps its time in the report.
Tier-A tests SHALL show a frame of 1,300 ms with a 1,100 ms capture is no stall, a capture beside 1,000 ms of frame work is, and nothing stays excluded in the next frame.
The files still are written (VIEW-024, its smoke test).

Verify: A
Status: active
Source: lead 2026-11-29 (side track 2; the owner's F9 reports: "plan refusals, sweep, repro files and the preview end" 1,051 ms), VIEW-056, VIEW-024

#### Scenario: The capture in a frame
- **WHEN** a frame holds a 1,100 ms F9 capture and 200 ms of other work
- **THEN** the probe reports no stall, and the phase list of a stall still names the capture's phase with its time
