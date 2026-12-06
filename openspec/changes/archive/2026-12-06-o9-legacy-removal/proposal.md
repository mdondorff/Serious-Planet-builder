## Why
S-Erosion-8 E3 part 2 (O9): the legacy erosion chain (pass 1 face records, the kind 13 pass-2 store with its manifest, the channels of kinds 14 and 15, the fill of kinds 17 and 18, the bounded reader `StoreLayer` and the channel reader `LayerChannels`) is replaced by the one bake path: the region bake writes kind 13, the kind 21 channels (GEN-208) and the fill plane (GEN-213), and the viewer reads the commit (STRM-083, STRM-089). ADR 0135 retires it; E2 and the fill plane (#1862, #1872) were its prerequisites.

## What Changes
- `planet-cache`: removed `layer_channels`, `layer_fill`, `layer_fillpass`, `layer_manifest`, their tests, and the examples `bake_pass1`, `bake_layer`, `k_calib`; `layer_store` keeps only `LayerStoreError`, `layer_tiles` only what the new chain's keys and codec use (`KIND_LAYER_TILE`, `TILE_LAYER_VERSION`, `TileLayerSpec`, `layer_tile_id`, the count packing, `encode_change_core`); the kind numbers 12, 14, 15, 17 and 18 stay judged by `is_live` and are never reused.
- `planet` (viewer): `--erosion on` reads a folder with a commit record only; the legacy store branch, its manifest, `--erosion-face-res`, `--erosion-res` (refused naming ADR 0135) and the baked channels of the legacy layer are removed; `--channels on` over a commit says no reader fills the driver block from kind 21 yet.
- `xtask`: `bake pass1` and `bake layer` removed (`bake-region` stays).
- Specs: GEN-110, GEN-111, GEN-120, STRM-072, STRM-074 to STRM-077 deprecated; STRM-065, STRM-073, VIEW-062 to VIEW-066 reworded; GEN-213 says the legacy chain is retired.
- `regions_file`: the stage entry `channel lines` keeps its value 4 as `LEGACY_CHANNEL_LINES_VERSION`, so no region commit goes stale for a removal.

## Impact
- No region commit changes; nothing a commit reads changes. A legacy layer store (kinds 12 to 18) is no longer opened by the viewer (neither read nor deleted).
- Left for later: the generators' pass-1 and pass-2 kernels (`pass1_face*`, `pass2_tile*`, GEN-100, GEN-101, with their own tests), the pipeline catalog's two `m9-*` stages and the cockpit's `m9-layer` mode (summaries say retired), `build_resident`'s uniform drivers (O8), the E3 literals list.
