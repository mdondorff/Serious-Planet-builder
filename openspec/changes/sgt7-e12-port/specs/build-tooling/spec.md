## MODIFIED Requirements

### Requirement: BUILD-092 The pack command packs library sets into block-compressed ground textures offline
`cargo xtask pack-assets --sets NAME[,NAME]... [--library DIR] [--out DIR] [--size N]` SHALL read each named set from the library (ADR 0139) through its `manifest.txt`, refuse a set whose licence is not CC0 1.0 or whose file's sha256 or size differs from the manifest, and write a pack: `pack.toml` (manifest version 2) and three block files `albedo_height.bc` (BC7), `normal.bc` (BC5) and `rough_ao.bc` (BC5), one layer per set in the order given, `N` x `N` texels (default 1024, a power of two of at least 4) with the full mip chain.

Verify: A
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), S-GroundTex-7 E1 (pack manifest v2 storing `mean_height` and `far_g`, `docs/archive/S-GroundTex-6/{E2,E3}-record.md`), ADR 0139, ADR 0140, BUILD-090, REND-090, REND-091, SPIKE-160 ((F), T0)
Detail:
- the processing per set, in f32 linear light before the mips: the Color map's luminance divided by its periodic blur (three box passes of radius N/16), the set's mean kept (SPIKE-160 (F)); the NormalGL map's mean x and y subtracted (T0), then each vector longer than 1 scaled to length 1 (so mip 0's L and the chain's averaging see the same vectors); the direction stored stereographically (REND-090); the height from the Displacement map scaled to [0, 1]; roughness and AmbientOcclusion as read; a source larger than `N` is box-reduced to `N` first;
- the mips are box means of the level above, in linear light; per texel the normal's direction (the unit of the mean unnormalised normal) and L (its length) are stored as REND-090 says, g = L; the AO map is read and checked against its manifest but not stored (owner, 2026-12-11);
- the encoder is `intel_tex_2` 0.5.0 (ADR 0140): BC7 with the alpha profile `slow`, BC5 for the normal and for rough_ao; packing runs offline only;
- a block file is a 32-byte header (`b"PBCK"`, version 1, the format id, size, layers, levels, reserved) and then the blocks layer by layer and level by level, a level of fewer than 4 texels padded to one block by its edge texels;
- `pack.toml` holds `version = 2`, `size`, `levels`, per set in layer order `name`, `period_m` and `period_u` (the period in 1/32 m, a multiple of 15, so M2's hex row spacing of 13/15 of a period is an integer; from `docs/tools/library/periods.toml`, which refuses any other period), `bedded` (true or false: no in-plane turn or rotation of the set's cells), `mean_roughness` (the mean of the roughness map), `mean_luminance` (the linear Rec. 709 luminance of the albedo's mip 0 after the flatten, its mean), `mean_g` (the mean of g = L over mip 0: the sets' normal maps are not unit length, so a set's mean g darkens it as a whole), `mean_height` (the mean of the mip-0 displacement height in `[0, 1]`, replacing load-time BC7 decode), `far_g` (the 1 x 1 last-mip normal length `L` in `[0.01, 1.0]`, replacing per-pixel last-mip fetches), and `source_sha256` (the set's archive hash), and per block file its sha256 and size;
- `GroundPack::load` requires `version = 2`, validates `mean_height` in `[0, 1]` and `far_g` in `[0.01, 1.0]`, and refuses any other manifest version (including version 1) with an error naming `cargo xtask pack-assets`; a pack whose file differs from `pack.toml` is refused by every reader, naming the file;
- `--out DIR` defaults to `library/packs/<name>/` of the data root; the CI pack is `tests/assets/ground-pack/` (the five sets at `--size 128`, manifest version 2), committed, under 1 MB, and the only pack bytes CI reads;
- a set named twice, an unknown set or a missing map is an error naming it; nothing is written for a refused run.

#### Scenario: A pack from fixtures
- **WHEN** the command packs two fixture sets at size 16 into a temp folder, twice
- **THEN** the files and `pack.toml` (`version = 2` with `mean_height` and `far_g`) are written, each block file's sha256 matches `pack.toml`, and the second run's decode equals the first's

#### Scenario: Refusals
- **WHEN** a fixture set has a changed byte, a CC-BY licence, a missing Roughness map, or is named twice
- **THEN** the command fails naming the set and the file and writes nothing

#### Scenario: Manifest v2 fields and v1 refusal
- **WHEN** a version 2 pack is loaded, and when a version 1 manifest or out-of-range `mean_height` / `far_g` is loaded
- **THEN** version 2 loads `mean_height` and `far_g` directly without BC decode, and version 1 or invalid bounds are refused naming `cargo xtask pack-assets` or the bad field
