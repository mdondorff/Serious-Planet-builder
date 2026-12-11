## Why
S-GroundTex-5 E3 (order #243): the product needs the library's PBR sets as GPU textures in a block-compressed format with one bind-group layout that E1's port of the material function and M2 binds. SPIKE-160 packed 1K RGBA8 at load with a spike mode-6 encoder, which missed REND-087 (-2.40 %); the product packs offline with a proper BC7/BC5 encoder.

## What Changes
- **REND-090** the ground textures' format and bind group: bindings 8 (BC7 albedo + height), 9 (BC5 normal), 12 (BC5 roughness + L; AO out, owner 2026-12-11), 11 (the sampler); one layer per set; the normal-length-in-g rule that keeps REND-087; an uncompressed fallback for adapters without BC.
- **BUILD-092** `cargo xtask pack-assets`: packs library sets (ADR 0139) offline into a pack with a manifest, flattening, mean-tilt removal and mips on the CPU.
- **LOOK-016** f0, metallic and the texture set per surface material in the look.
- **TEST-231** the packer's oracles: decode references (design 5a, moved after a result), the manifest's refusals, the CI pack.
- **ADR 0140** (proposed): the encoder `intel_tex_2` and the decoder `bcdec_rs`; packs pinned by sha256; CI checks decode error, not encoder bytes.
- One committed CI pack under 1 MB (`tests/assets/ground-pack/`).

## Impact
- Specs: renderer (REND-090), build-tooling (BUILD-092), look (LOOK-016), testing (TEST-231).
- Dependencies: `intel_tex_2` 0.5.0 in xtask only; `bcdec_rs` 0.2.1 in the renderer (the fallback).
- E1 (crusader) binds REND-090's layout and adds the uniform's per-slot and per-set fields (design section 4).
- No golden moves: the material function stays off until S-GroundTex-5 D1.
