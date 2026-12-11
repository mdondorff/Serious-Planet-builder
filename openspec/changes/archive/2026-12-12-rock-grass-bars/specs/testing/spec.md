## ADDED Requirements

### Requirement: TEST-227 The rock and grass metrics run as one CPU tool with a control each
The metrics of REND-081 to REND-088 SHALL run as one CPU tool over a method's twin (SPIKE-159's method interface) at tier A, each beside its synthetic control; a metric whose control does not separate is a failure of the metric, not a pass of the method.

Verify: A
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3); SPIKE-159 (the tool `ground_reqs` and the controls); SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- the tool (SPIKE-159's `ground_reqs`) is not on main; main holds parts of M2's twin (`crates/render/tests/support/m2_twin.rs`, REND-081's plane stretch); the status turns active when the tool merges;
- the controls: REND-081 an anisotropic map; REND-082 sets tiled at 4 m and 32 m; REND-084 a hard frame switch; REND-085 a bedded synthetic set;
- two metrics were revised after their controls failed to separate (SPIKE-159, 2026-12-09): REND-081 from the black-box tensor to the white-box plane stretch; REND-084 from a 1 cm to a 2 mm pitch.

#### Scenario: A control that does not separate
- **WHEN** a metric's control reads within the bar
- **THEN** the run fails, naming the metric
