## MODIFIED Requirements

### Requirement: BUILD-085 One command draws the look-compare sheets
`cargo xtask look-compare` SHALL accept `--ground-pack DIR` (none by default). The command SHALL pass it to every variant's `test-render --scene capture-stills`, so all stills bind the same pack, record it in `variants.txt`, and name it (or `none`) in `index.md`.

#### Scenario: A ground pack
- **WHEN** the command runs with `--ground-pack DIR` and two variants
- **THEN** each variant's `capture-stills` arguments carry `--ground-pack DIR`, `variants.txt` records it and `index.md` names `DIR`; without the option no still binds a pack and `index.md` says `none`
