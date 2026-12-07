---
name: look-review
description: First automated look review of a row's picture sheets against the owner's recorded look verdicts (the canon below), before the row goes look-pending. Use on every exit or switch row whose gate has a `look:` class, after `look-compare` or the stage sheets exist and before the owner's look. Findings with crops and attribution; the owner's look stays the gate.
---
A filter before the owner's look, not a gate. It catches what the owner has already named once, so the owner's look goes to what is new. It never passes a row: the owner decides (`look:` class, ADR 0130).

**1. Inputs.**
- The row's sheets: `cargo xtask look-compare` output (`target/review/look-compare/<run>/`) or the row's sheet folder under `lanes/digest/`. Without sheets, stop and ask the lane for them (poses per `look-compare` step 1, plus a low-sun oblique view and the owner frames the row names).
- The reference variant is main's last owner-approved build at the same poses; name it.
- Previews go through the production path; a sheet that skips a stage says so on the sheet, or the review stops (owner, 2026-11-04).

**2. Look.** Open every sheet and every crop before writing (an unopened image is not reviewed). Then go through the canon (section 4) item by item against each pose and the diff panel. A suspect is a place, not a mood: pose, pixel box, a crop saved as `crop-<n>.png` beside the report.

**3. Attribute before reporting.** For each suspect, name the mechanism or say it is unknown:
- grid-aligned? measure its run length and whether it lies on an H1 cell (about 816 m), L tile, node or region boundary;
- baked or runtime? the lane's grid probe (live `B + L + items` and the lake source's answer per point) or the debug views (albedo, lighting, mask);
- present on the reference? then it is not this row's regression; say so and keep it listed if it breaks the canon.

**4. The canon (the owner's verdicts; one line each, newest last).** A line is added only from an owner's `look:` verdict or a direct owner statement, with its date and an example frame.
- Grids must be invisible: no straight or block shapes along cell, tile, node or region edges; no pyramid facets, "feather pixel" texture or stair-stepped "Bresenham lines". A fix removes the shape at its source stage; softening a grid edge is not a fix (owner, 2026-12-06; frames 34611, 23074).
- Lakes: water reaches every cell under its level inside the basin (no dry or tan rectangles inside a lake: 23074); no one-cell wall or ledge at a rim standing over lower open ground (34611, 1675); no water drawn over dry ground; the shoreline follows the terrain's contour (owner, 2026-12-04 to 12-06).
- No ground cut into node-aligned colour blocks or sand blocks, no ground "teeth" with dark wedges along node edges (frames 55698, 7317, 19035; owner, 2026-12-04).
- Dry inland ground under the sea level is not drawn as seabed; base depressions behind a sill stay dry land (owner, 2026-12-06; frame 11912).
- Valleys: an accidental cut through a ridge is a fault; channels follow valley floors; canyons only on purpose (owner, 2026-11-13).
- Cliffs are out of a heightfield's reach by design: do not file a missing cliff as a bake fault; name it for the cliff layer (owner, 2026-11-01).
- Desired looks come from authored drivers, not from switching drivers off (owner, 2026-12-05).
- Rivers-on views are not judged (deprecated switch; owner, 2026-12-02).
- Popping water or terrain between LOD levels during a flight is a fault even when each settled still is right (owner flights, 2026-12-04).
- Valley floors keep relief: a floor filled flat between ridges is a fault even when no cell is exactly flat; a 0.1 m flatness count does not see it, compare the floor's 9 x 9 and 3 km relief with the reference (owner, 2026-12-07; alpine oblique30 left band, S-Erosion-9 E1).

**5. Report** `look-review.md` beside the sheets (at most 2 KB) and a line in the lane's outbox:
| # | Pose | Box | Canon line | Mechanism (or unknown) | On the reference? | Crop |
- Readings are "my reading, not measured"; numbers only from probes or indexes.
- Name no variant better; say only which canon lines each one breaks.
- No finding: write "no canon finding", and the row may go look-pending.
- A finding: the lane fixes it, or writes in the row's sheet why it is not a fault; the owner reads both. The row goes look-pending only then (routing rule 14).

**6. Learning.** After the owner's look, compare it with this review: a fault the owner found that the canon missed becomes a canon line (with the owner's words, date and frame) in the same docs PR as the row's state change.
