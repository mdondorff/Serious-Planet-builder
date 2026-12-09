## Why
S-GroundTex-3 E5's first step (lead's order, 2026-12-09; D3 answered yes by the owner, ADR 0139): rock and grass methods need third-party texture sets with every map their source offers, kept locally under `SeriousPlanetData/library/` and fetched only by an xtask command, with a manifest of each file's URL, sha256, licence and date; a hash that differs stops the fetch.

## What Changes
- BUILD-XXX (added, ID from the lead): `cargo xtask fetch-assets [--from DIR] [--dest DIR] [--pins FILE] [--set NAME]... [--dry-run]` fetches the sets pinned in `docs/tools/library/pins.txt` (SPIKE-32's five ambientCG CC0 sets at 1K) into `library/assets/<source>/<set>/` with a manifest; std only, so xtask carries its own sha256, CRC-32, inflate and zip reader, each with known-answer tests.
- `docs/tools/library/pins.txt` (added): the five pins with SPIKE-32's hashes.

## Impact
- Code: `xtask/src/fetchassets.rs` (new), `xtask/src/main.rs` (dispatch and help). No crate outside xtask, no golden, no stage version.
- Data: writes only under the library root; the first real download waits for the owner's approval in the session that runs it (ADR 0139 Consequences).
- Not in this change: the loader and validator of E5, any use of the maps.
