## ADDED Requirements

### Requirement: BUILD-090 The library fetch command fetches pinned asset sets with every map and a manifest
`cargo xtask fetch-assets [--from DIR] [--dest DIR] [--pins FILE] [--set NAME]... [--dry-run]` SHALL fetch every set pinned in `docs/tools/library/pins.txt` into `<library>/assets/<source>/<set>/` (ADR 0139), with every file of the set's archive and a `manifest.txt` that names each file's archive URL, sha256 and size, the set's licence and the fetch date. An archive whose sha256 differs from its pin SHALL stop the command before anything of that set is written, and no further set SHALL be fetched.

Verify: A
Status: active
Source: ADR 0139 (owner, 2026-12-09), ADR 0121, S-GroundTex-3 D3 and side track S3 (lead's order #228 and the answer to spikes DEC-6, 2026-12-09), SPIKE-32 section 4, TEST-228
Detail:
- the pins file: one line per set, `<source> <set> <url> <sha256> <licence>` separated by spaces (the licence the rest of the line), `#` comments and blank lines ignored; a malformed line, a hash that is not 64 lowercase hex digits or a set named twice is an error naming the line; the first pins are SPIKE-32's five ambientCG CC0 sets at 1K (`<id>_1K-PNG.zip`, every map the source offers at that size) with the hashes SPIKE-32 recorded on its download; re-pinning (a changed hash) is the owner's (ADR 0139 point 3);
- `<library>` is `--dest DIR`, else `library/` in the data root `SeriousPlanetData` of the nearest ancestor of the repository (ADR 0121); without a data root and without `--dest` the command refuses, naming both;
- the archive comes from `--from DIR` (a local mirror: the file in `DIR` named by the URL's `file=` parameter, else by its last path segment) or, without it, from the URL through the system's `curl --fail --location --proto =https --proto-redir =https --silent --show-error --output` (HTTPS only); the download goes to `<library>/.partial/`, the file is removed when the command ends, and the folder too when it is empty;
- the archive is a zip: its members, stored (method 0) or deflated (method 8), SHALL be written under the set's folder, each member checked against its CRC-32 and its size from the central directory; another method, an encrypted or ZIP64 member, a member path that is absolute, holds `..`, a drive or a backslash-separated `..`, or two members of one name is an error naming the member, and the set is not written (no `<set>` and no `<set>.partial` folder is left);
- a set is written into `<set>.partial/` and renamed to `<set>/` when every file and the manifest are written; a set folder that exists with a manifest whose files all match their sha256 and size is left as it is (no download); a set folder whose manifest is missing, or whose file differs from it, is an error naming the set and the file (the command never overwrites or deletes a set; the owner removes it); a manifest line whose name would leave the set's folder is an error; a present set is not compared against a changed pin: after a re-pin (the owner's) the owner removes the set and the command fetches it again;
- `manifest.txt` holds the lines `source`, `set`, `url`, `archive_sha256`, `licence`, `fetched` (UTC date `YYYY-MM-DD`) and then one `file <sha256> <bytes> <name>` line per member in the archive's order; the file's URL is the archive URL with the member's name;
- `--pins FILE` reads another pins file (a fixture; the library's pins stay `docs/tools/library/pins.txt`); `--set NAME` (repeatable) fetches only the named sets; `--dry-run` prints per set what it would do (present, fetch, refuse) and writes nothing;
- the sha256 (FIPS 180-4) and the CRC-32 (IEEE) are xtask's own (std); the inflate (RFC 1951) is `flate2` (already in the lock, pure Rust; lead, 2026-12-09); a stream that does not reach its end, or inflates past the member's size, is an error;
- not in this requirement: loading, validating or using the maps (E5's loader: licence, unit normals); other sources and resolutions (a pins line each, the owner's).

#### Scenario: A pinned fetch from a mirror
- **WHEN** the command runs with `--from` on a fixture mirror whose archive matches its pin, twice
- **THEN** the first run writes every member and the manifest with each file's sha256, size and URL, and the second run leaves the set as it is

#### Scenario: A hash that differs
- **WHEN** a mirror's archive differs from its pin by one byte, or a written file of a present set differs from its manifest
- **THEN** the command fails naming the set, the pinned and the actual hash (or the file), writes nothing of that set and fetches no further set

#### Scenario: A hostile or broken archive
- **WHEN** an archive holds a member `../x`, an absolute path, an unsupported method, a wrong CRC-32 or two members of one name
- **THEN** the command fails naming the member and writes nothing of the set

#### Scenario: The codecs
- **WHEN** the sha256, the CRC-32 and the inflate run on their known answers (the empty string, `abc`, the 448-bit FIPS vector, a million `a`; `123456789`; stored, fixed and dynamic deflate streams of a reference compressor)
- **THEN** each gives the known answer, and a truncated or corrupt deflate stream is an error, never a panic
