## 1. Tests first
- [x] 1.1 TEST-169: the cache test `a_command_that_names_no_rivers_bakes_without_them_and_prints_the_mode_only_when_it_is_on` fails on the old default.
- [x] 1.2 The app's region tests (`a_region_of_a_regions_file...`, `two_regions_baked...`, `regions_is_an_editor_option`, the placed-box test) are restated for the new default.
## 2. The default
- [x] 2.1 `RIVERS_DEFAULT = false` and its comment.
## 3. Specs and checks
- [ ] 3.1 The deltas applied to `openspec/specs/`; `cargo xtask spec-lint`.
- [ ] 3.2 `cargo xtask test fast`; verifier; spec-guardian before the archive.
