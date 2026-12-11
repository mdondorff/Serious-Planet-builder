# ADR 0140: The ground textures' block encoder and decoder
Status: proposed (spikes lane, 2026-12-10; the lead chose the encoder, 2026-12-10; the owner decides)

## Context
- S-GroundTex-5 E3 packs the library's PBR sets (ADR 0139) into BC7 and BC5 arrays (REND-090, BUILD-092).
- SPIKE-160's own mode-6 BC7 encoder missed REND-087 (-2.40 %); a full encoder is needed.
- Adapters without BC (lavapipe in CI) need the same pack decoded at load.
- The pack is an offline asset build, not world data: CON-14's bit-exactness does not bind its bytes.
- CON-27: third-party code needs recorded provenance and compatible licences (`cargo deny`).

## Decision
1. **The encoder is `intel_tex_2`** (MIT or Apache-2.0; Traverse Research's bindings of Intel's ISPC Texture Compressor; its prebuilt kernels, no ISPC toolchain): BC7 and BC5; used by the pack command only, never at runtime.
2. **The decoder is `bcdec_rs`** (MIT; a pure-Rust port of bcdec): the renderer's fallback for adapters without BC and the tests' decode.
3. **Packs are pinned by sha256** in their `pack.toml`; every reader refuses a file that differs.
4. **The committed CI pack is the only pack bytes CI reads**; CI checks decode error against TEST-231's bounds, never the encoder's bytes (the ISPC kernels may differ by CPU target).
5. **Fallback:** `texture-compressor` (MIT or Apache-2.0, pure Rust, deterministic) if the prebuilt kernels fail `cargo deny` or a platform.

## Consequences
- A pack re-made on another machine may differ in bytes; it is re-pinned in its `pack.toml` and must pass the same bounds.
- New dependencies: `intel_tex_2` (with its prebuilt static kernels), `png` and `libm` in xtask, which extends ADR 0005's exception for xtask beyond `flate2`; `bcdec_rs` in the renderer.
- The encoder's measured quality is TEST-231's reference; a fallback encoder needs its own run against it.

## Licences of adopted code or techniques
- `intel_tex_2`: MIT OR Apache-2.0 (https://github.com/Traverse-Research/intel-tex-rs-2), with `ispc_rt`; the ISPC Texture Compressor kernels: MIT (Intel). `cargo deny check licenses` passes (2026-12-10, Windows; challenge-adr F3: Linux CI on the first code push).
- `bcdec_rs`: MIT (https://github.com/ScanMountGoat/image_dds).
- Versions: `Cargo.lock`; the encoder's profiles: BUILD-092.
