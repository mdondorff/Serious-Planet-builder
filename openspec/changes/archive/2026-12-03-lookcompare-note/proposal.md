## Why
A look-compare sheet shows the variants side by side, but each still of a variant carries no word of which variant drew it: a still opened alone (in the viewer of the lead or the owner) cannot be told from another variant's. S-Erosion-6 side track S1 (owner, 2026-12-03).

## What Changes
- `cargo xtask look-compare` passes each variant's label to `test-render --scene capture-stills` as `--note "<name> - <what>"` (`<name>` alone without `--what`); the scene prints `--note` on every still already (VIEW-069, TEST-128).
- `still_args` and its tier-A test; BUILD-085 gets one Detail line.

## Impact
- Specs: BUILD-085 modified (a Detail line).
- Code: `xtask/src/lookcompare.rs`.
- No stage, manifest or golden changes.
