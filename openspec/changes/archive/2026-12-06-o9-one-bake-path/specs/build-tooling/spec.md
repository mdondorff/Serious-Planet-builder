## ADDED Requirements

### Requirement: BUILD-088 A production source names no silent default driver outside a short list
A test of the xtask suite (run by `cargo xtask test`, which prepush's test fast does for a change of xtask, and by CI) SHALL fail when a file under `crates/*/src`, above its test module, names `Drivers::default()`, `solve_rounds_uniform(` or `gather_uniform(` and is not listed in `silentdefault::ALLOWED` with its reason.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E3: no production entrypoint with a silent `Drivers::default()`), GEN-177, TEST-198
Detail:
- the list holds the files that still run the rounds with uniform K, U and runoff (`round.rs`'s wrappers, the resident world build, `solve_region` until S-Erosion-8 E1 wires the drivers), each with the reason;
- the message names the file and the line; a listed file that does not exist is an error;
- the wrappers are named `*_uniform` so that a call says what it does.

#### Scenario: A new default
- **WHEN** a production source outside the list calls `Drivers::default()` or a `*_uniform` wrapper
- **THEN** the test fails naming the file and the line
