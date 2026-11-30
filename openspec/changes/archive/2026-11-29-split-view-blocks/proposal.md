## Why
BUILD-027 lists VIEW-053 to VIEW-056 with a `#### Detail` block each. Lead's order 2026-11-29 (S-Erosion-1 side track): split them, keep every normative statement and number.

## What Changes
- VIEW-078 carries VIEW-053's Detail (the title names the lens and the run's state), VIEW-080 VIEW-054's (the title and help), VIEW-081 VIEW-055's (the table answers every lookup), VIEW-082 and VIEW-083 VIEW-056's (the stall report; named threads), word for word, each with scenarios (moved, or one new for VIEW-078).
- The `// spec:` citations of the tests that cover the moved text name the new IDs. One test is new: `the_title_words_name_the_lens_and_say_where_the_run_stands` (VIEW-078, tests `lens_status` as it is), the only test the split adds; no assertion changes.
- VIEW-053 to VIEW-056 leave `xtask/src/detail_blocks.txt`.

## Impact
- Specs: VIEW-053 to VIEW-056 modified; VIEW-078 and VIEW-080 to VIEW-083 added.
- Code: comments and one test (`crates/app/src/coupledworld.rs`), `xtask/src/detail_blocks.txt`; no viewer code.
