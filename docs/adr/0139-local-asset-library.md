# 0139 The local asset library is a root of SeriousPlanetData
Status: accepted (owner, 2026-12-09)
Date: 2026-12-09
Source: owner, 2026-12-09 ("the assets should move to a SeriousPlanetData/library/assets or some kind of structure to pick and choose files from locally"); amends ADR 0121; S-GroundTex-3 D3

## Context
- Ground textures need third-party sets (CC0 first) with every map a set offers: albedo, normal, roughness, height or displacement, AO or cavity, specular.
- Sets are large binaries and stay out of git (CLAUDE.md); ADR 0121 has no root for data kept locally for the long term that is not a bake.
- A look picks files per material; the source, licence and hash must travel with each file.

## Decision
1. `C:/DEV/SeriousPlanetData/library/` is a fourth root beside `worlds/`, `lanes/` and `tmp/`: data kept locally for the long term that is not produced by a bake.
2. `library/assets/<source>/<set>/` holds one set with every map its source offers, and a manifest of each file's URL, sha256, licence and fetch date.
3. Sets are fetched only by an xtask command; a hash that differs from the manifest stops the fetch; nothing re-pins without the owner.
4. A look picks files from the library by set and map name through the manifest; no material system beyond that manifest is required.

## Consequences
- CLAUDE.md's data-root line names `library/`.
- A clone of the repository does not carry the library; CI uses the one tiny committed pack of the ground-textures epic.
- A fetch is a download: the owner approves it in the session that runs it.
