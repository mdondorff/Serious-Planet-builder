## Why
S6 of S-Erosion-2's side track (#1760): GEN-064's text says `GLOBAL_VERSION` SHALL be 6 and its known-answers scenario names GLOBAL_VERSION 5, while `crates/generators/src/global.rs` holds 9 (bumped by the orographic climate, the continental shelf and one later change) and the recorded answers in `crates/generators/tests/global.rs` are version 9. The spec text lagged the code.

## What Changes
- GEN-064's Detail: `GLOBAL_VERSION` SHALL be 9, the code's current value; its scenario "Known answers" names GLOBAL_VERSION 9.
- Spec text only: no code, no stage version, no golden.

## Impact
- Specs: GEN-064 (generator-pipeline) edited.
