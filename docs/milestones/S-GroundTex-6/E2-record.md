# S-GroundTex-6 E2 record: the height blend alone (draft, waiting for the owner)
Row: E2 [ground-textures O5], mode P, lane crusader
Final state: draft; row `waiting-owner` (the lead, 2026-12-12 23:4x): the owner's "D1 promote both" (2026-12-12, answering the lead's "D1: promote E1 and E2 (at S5's cut)?") awaits the three answers below; at S1's cut, into the port with E1; the low cut stays a later option
Branch: tag `spike/sgt6-e12-look` (a1b0fa63d; E2 on `spike/sgt6-e2` 6584c7570 on main 3f49b0b86 with S1); tables in `lanes/digest/sprints/S-GroundTex-6/`

## Waiting for the owner (research-review NOT READY f582b5452; the lead asks in the morning summary)
1. Which launch "Alpine low" was: B (S1's cut) or C (the low cut); the look verdict rests on the cut promoted.
2. REND-083 (c) and the no-pop check over LOD 6.5 to 8: waived, or deferred to the port.
3. The cost: E2 alone fails 0.15 ms (+0.20 to +0.39); an exception that E1 pays (net -0.08 to -0.31 at all 13).

## Criteria (set at the sprint's opening, 2026-12-12)
| Criterion | Class | Value | Result | Verdict |
|---|---|---|---|---|
| Cost | num | at most 0.15 ms at the 13 poses (E2 alone) | at S1's cut +0.20 to +0.39 ms | owner exception (2026-12-12, D1 promote both): paid by E1 (net -0.08 to -0.31 at all 13, `e12-net-table.txt`) |
| shader-stats | num | before the stills, no register step (BUILD-093) | 168 registers both ways; +32 B local, +2.7 KB code | pass |
| REND-083 (c) | num | at most 1 m on the ramp | not run on this build | not run; owner asked 2026-12-12 |
| No pop at LOD 6.5 to 8 | num | the owner's flight | not named in the owner's verdict (inferred: the term fades with M2's distance fade) | not run; owner asked 2026-12-12 |
| Look | look | the owner's flight on the spike build (owner, 2026-12-12) | "Alpine low: looking correct afaict", other areas reasonable (22:25); which launch "Alpine low" was (B at S1's cut or C at the low cut): owner asked 2026-12-12 | pass at the owner's word (D1) |

## The change
- Each set's height (the albedo's alpha) rides M2's taps, planes and fades as its albedo does, faded to the set's mean with M2's distance fade.
- In ground_sets both sets are sampled first, then e = w + k (h - mean) (k 0.5), b = w max(e - max(e) + d, 0) (d 0.05), scaled back to the weights' sum.
- The mean height: the pack's 8 x 8 level's mean alpha at load (pack version 1 holds none), in set_aux.w above the bedded bit.

## Cost (`e2-cost.txt`, one binary, "off" = main's shader with S1)
| Variant | Change at the 13 poses |
|---|---|
| E2 at S1's cut | +0.20 to +0.39 |
| E2 at the low cut [0.05, 0.10] | +0.16 to +0.79 (hills-30m +0.79, alpine-30m +0.57) |
| E1's fix + flag + E2 at S1's cut, against main with S1 (`e12-net-table.txt`, all 13) | -0.08 to -0.31; worst 2.92 at alpine-30m |
- Reading (inferred): both sets are sampled before the composite, so the first set's sample is held across the second set's M2; the height rides every tap.

## The look
- `e2-compare-alpine-30m.png` (main with S1 | S1's cut | low cut | diff x4): 3.0 % of pixels change at S1's cut, 12.9 % at the low cut, on the transitions.
- The owner flew `planet_e12_c8d69dd3e.exe` with `e2-flight.md`'s launches and bookmarks.

## Named limit
- alpine-30m stays over 2.5 ms with E1 and E2 together (2.92 ms); the next lever is E1's per-node pruning of the material function.

## The port's entry criteria
- An OpenSpec change with IDs: the height through M2 and the blend (REND-091), the mean height in the pack's manifest (BUILD-092, pack version 2) in place of the load-time decode, REND-083 (c) measured on the port (the E4 twin's local form, at most 1 m), a no-pop check over LOD 6.5 to 8 (a still pair across the fade), TEST-226 and the M2 oracles green, numerics-reviewer on the WGSL.
- Lands with E1 (the net cost needs E1); the cost re-measured on main with REND-077's three rounds.
