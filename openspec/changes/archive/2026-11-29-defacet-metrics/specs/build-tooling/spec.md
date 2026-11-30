## MODIFIED Requirements

### Requirement: BUILD-069 A geometric gate or look column is registered only with a passing calibration
One line added to the requirement's Detail (the text is otherwise unchanged): `metric_calibration::unregistered()` lists the entries calibrated since this rule that failed or have no band (TEST-177): they are never a gate or a look column, and their tables are written.
