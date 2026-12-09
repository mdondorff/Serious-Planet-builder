## ADDED Requirements

### Requirement: TEST-228 The library fetch command is tested at tier A on fixtures
The fetch command (BUILD-090) SHALL be tested at tier A in xtask, on archives the tests build and on a local mirror, with no network: its codecs on known answers, its zip reader on stored and deflated members and on hostile archives, and its fetch on a mirror for the first run, the second run, a hash that differs, a file that differs from its manifest and a dry run.

Verify: A
Status: active
Source: Lead 2026-12-09 (order #228: write and test the command against a local fixture before the first real download; spikes DEC-6: TEST-228), BUILD-090, ADR 0139
Detail:
- the sha256 on the FIPS 180-4 vectors (the empty string, `abc`, the 448-bit message, a million `a`), the CRC-32 on `123456789` (0xCBF43926);
- the inflate on three raw deflate streams of zlib (a stored, a fixed-Huffman and a dynamic-Huffman block; the dynamic one's output checked by its length, CRC-32 and sha256), a stream cut at six lengths and a reserved block type are errors, 2,000 corrupted streams return without a panic, and the output limit holds;
- the zip reader: stored and deflated members read back; a wrong CRC-32, an unsupported method, two members of one name (case-insensitive), a member path `../x`, an absolute path, a drive, a backslash and a member named `manifest.txt` are refused naming the member;
- the fetch from a mirror: the first run writes every member and the manifest (the archive's sha256, the licence, the URL, the date, each file's sha256 and size) and removes the download; the second run finds the set present without the mirror; a tampered archive stops the fetch naming both hashes and writes neither its set nor the next; a file changed after the fetch is named; a hostile archive leaves no set and no partial folder; a dry run writes nothing; `--set` of an unpinned set is refused;
- the pins file: comments and blank lines skipped, uppercase or short hashes, path-like names and a set pinned twice refused; the committed pins are SPIKE-32's five ambientCG CC0 sets with archive names `<set>_1K-PNG.zip`;
- not tested here: the real download (it needs the owner's approval in the session that runs it, ADR 0139) and the `curl` path, which only replaces the mirror's copy.

#### Scenario: The fixtures
- **WHEN** `cargo test -p xtask fetchassets` runs
- **THEN** every case above passes with no network access
