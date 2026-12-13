## Why
O5 sign-off (S-GroundTex-5; the lead, 2026-12-11): the rock and grass requirements REND-081 to REND-088 and their metric tool TEST-227 were reserved by the lead and given bars by the owner's D2 (with Carbon, 2026-12-09), but they live only in SPIKE-159's package (`spikes/rock-grass-reqs/results/results.md`) and the sprint records (`docs/archive/S-GroundTex-3/E5-record.md`, `docs/archive/S-GroundTex-4/E3-record.md`). Code and records cite the IDs; no spec holds them (ADR 0055: the spec is the single home of current rules).

## What Changes
- REND-081 to REND-088 (new, renderer): SPIKE-159's requirement texts with D2's bars (REND-081 split into 1.25 at 0-30 degrees and 1.75 worst / 1.50 mean at 0-90 degrees; REND-083 (b) islands of 1-2 m reported, (c) measured in O5; the other six as proposed), their tiers, and the latest results of the product's method (M2: SPIKE-160, S-GroundTex-4 E3) in their Detail.
- TEST-227 (new, testing): the metrics as one CPU tool over a method's twin, each with its synthetic control.
- No code, no golden.
- The results' known misses stay recorded, not moved: REND-083 (a) (the material table's band), REND-084 (crest max over flanks), REND-085 (no bedded set in the library), REND-088 (b) (D1, owner 2026-12-10: M2 promoted with the 1.0 ms not met; the ground shading's whole cost is REND-044's 2.5 ms).

Expected golden changes: none.
