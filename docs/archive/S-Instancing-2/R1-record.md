# S-Instancing-2 R1 record: relief-aware material term (parked)
Row: R1, mode P, lead (opus). Code: `spike/material-relief-term` c51f121e2 (throwaway, pushed). Package: `spikes/material-relief-term/results/README.md` (SPIKE-169, #2138). Evidence: digest `sprints/S-Instancing-2/r1/`.
Term: `u = f * sum_i s_i r_i b_i box3x3(v_i / A_i)` from the ADR 0144 recipes, carried in the height word's free top byte; shader `slope_cos - K u`.

## Criteria (set at sprint open 2026-12-22; flip metric 2026-12-23 02:30)
| criterion | class | value and date set | result | verdict |
|---|---|---|---|---|
| no single-facet flips where the term acts | look + metric | owner 2026-12-22 | alpine 30 m isolated flips 0.179 -> 0.042 % (K 0.30); piedmont crop-3 1.117 -> 0.595 % | pass |
| no pattern of the term's own | look | brief 2026-12-22 | piedmont: bare blotches at the meadow noise's 48 m scale; full-frame flips 0.399 -> 1.207 %; bare 13 -> 45 % in crop-3 | fail |
| relief features keep a distinct material | look | owner 2026-12-22 | rock and scree on crests in patches; coverage changes (alpine grey 21 -> 46 %) | pass, coverage moved |
| speck metric (threshold 12) | dom | owner 2026-12-22 | rises where measured on lit stills (counts the grown scree texture) | descriptive |
| no grid form | func | SPIKE-167 grid probe | band / control 0.87 off, 0.94 on | pass |
| BUILD-093 | num | ADR 0142 | FS 168 regs, 0 B local, +2,176 B | pass |

## Owner's verdict
- Look: the owner judged the R1 sheets (`sprints/S-Instancing-2/r1/`) before deciding (owner, 2026-12-23).
- "R1: decision park that, do not promote" (owner, 2026-12-23); no further round in this sprint.
- Remaining improvement (a coverage-neutral form: shift by `K (u - E[u | landform])` inside the facet-flip band, stamps carried, noise only where a recipe opts in) goes to ground-textures O6; the owner decides at that epic's close whether to drop it.

## What stays
- Main's drawn material unchanged (mesh-normal slope, specks accepted).
- The branch and package stay as reference; nothing of it is on main except the results.
