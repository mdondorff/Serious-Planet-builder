# Instancing: near-range realism (O7)
Status: proposed design concept, non-binding (lead opus-architect, 2026-12-22, on the owner's request). Epic: `docs/epics/instancing.md` O7. Placement rules: ADR 0145 (proposed).
Binding versions live in each OpenSpec change's design and tasks; current values live in the specs (ADR 0055).

## 1. Problem
- Today's cover visuals are placeholders: X2's placement marks, X1's two procedural rocks and grass as crude geometry clumps or one alpha card.
- Owner, 2026-12-22: billboards read far off the target; wanted near the eye: grass blades, rocks, pebbles, small dust areas, "stuff", with natural variety.
- Placement (O1) and the draw path (O2, O3) stay unchanged; O7 replaces what the mesh library hands out, through its interface.

## 2. Target look
References (owner, 2026-12-22): `C:/DEV/SeriousPlanetData/library/references/look-2026-12-22/` (README: credits, licence, notes). Internal only; never committed or shipped.

| Ref | Place | What to match |
|---|---|---|
| 01 | alpine foothill | rock outcrops, scattered conifers, high grass; size, density and clumping vary |
| 02 | piedmont | meadow, shrubs, single trees, forest edges |
| 03 | tundra, volcanic | pebbles and small stones; grass, moss and boulders along a stream; bare sand and gravel, grass on top; sharp class changes by water and slope |
| 04 | grass plain | uniform dense grass at eye height into a smooth far field |

- Judge shapes, variety and mixing; the photos are over-saturated, colour is not a target (owner, 2026-12-22).
- Trees in 01 and 02 stay a non-goal of this epic (owner, 2026-12-05).

## 3. Scope by kind
| Kind | Form | Gap today |
|---|---|---|
| grass | blade geometry instances; cards only as a far LOD step | blade shape, bend, colour and height variation, sway |
| rocks | displaced meshes, textured from the ground pack's rock material | shapes, displacement, the rock/ground colour match |
| pebbles | dense tiny instances, near range only; a rock sub-tier (ADR 0145 sub-tiers) | no sub-tier yet |
| shrubs | geometry instances | none drawn yet |
| textures | per-kind albedo, normal, roughness | no texture path in the mesh library |
| dust, sand, gravel patches | ground material layer, not instances | `docs/parking.md` (ground textures) |

## 4. Research row (first row of O7)
- Question: procedural generation against a licensed asset pack (CC0 photogrammetry rocks and grass), per kind.
- Judged on: a `look-compare` sheet at eye height, 30 m and 300 m against the references; triangles and fragments per instance on `instancing-bench`; pack size against the CI pack's 1 MB.
- Licence check per asset before any download into `library/`; CC0 or a licence allowing redistribution in a pack.
- Ends in a research package with a `Decision:` line per kind; the owner's look picks.

## 5. Constraints
- Budgets: the triangle and fragment counts of O2 and O4; the game share stays reserved for lighting (owner, 2026-12-11).
- Handover: instance colour against the ground pack within O4's 5 % per range bin.
- Wind: a sway only (epic non-goal: wind beyond a sway).
- No golden moves before O6; off by default like O2-O3.
