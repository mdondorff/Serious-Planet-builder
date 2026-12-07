# S-Erosion-9 E4 record: K7's east-west comb ribs
Parked 2026-12-07 on the park counter (rounds 2 -> park, keep today's K7); Decision "reject (park; keep today's K7)", spikes lane, the lead signed 2026-12-07. Research package: `spikes/k7-ribs/results/results.md` (SPIKE-155, #1882, #1886).

## Criteria
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| TEST-182 lattice share at the hills slit (face 0, L 23600, 78800; 256-cell crop) | dom | at most 0.30, bench medians at most main + 0.02 (D3, set 2026-12-07 before round 1, #1883) | main 0.451; best candidate 0.372 (incision to all lower neighbours with jitter 1.0) | not met |
| 2 and 5 km relief p50/p95 within 15 % of main, rims 0 | num | 2026-12-07 (#1883) | not run (the dom gate failed first) | - |
| look: hills slits, p24 peninsula | look | owner | not run | - |

## Finding
- Only K7's incising carve makes the fine band at the slit spot (2.36 m RMS; 0.40 m with the carve off); thermal, deposition and pit spreading change nothing.
- Its diagonal share is the D8 receiver's bias (jitter 0: 0.596; jitter 1.0: 0.411; all-neighbour incision 0.378; both 0.372).
- With the carve off the spot still reads 0.413 and its mid band (660-1,120 m) holds 3.2 m RMS at 0.57 diagonal share: the ripples are in the surface K7 starts from, probably K5's 814 m regional change (an inference, not run with K5's change off).

## What stays
- Main keeps today's K7. The spike code stays on `spike/k7-ribs` (f52badf74), never merged.
- Follow-ups: E2 reports the 814 m family at the slit spot; the next K7 candidate is a receiver-free incision; a band-amplitude bar beside the share would be fairer; whether K5's 814 m family returns as an outcome before O8 is the owner's call at the sprint's close.
