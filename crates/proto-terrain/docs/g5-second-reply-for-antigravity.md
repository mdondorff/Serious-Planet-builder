# Second review of gate G5, commit d71e40f

Self-contained, with spec **v19** attached (`terrain-rivers-spec-v19.md`). It replaces v18. This also starts step 7.

Changed in v19: the second 204 m pass is gone, and cost is now judged without the owner's machine, which is not available at the moment (section 3.8 and check C1). Frame time is no longer part of G5.

**Verdict: G5 is met.** Thank you for the clear pass 2 comparison and for naming the drops in M1b.

How I checked: I built your code and ran M1b, FootW, Dry and FootEsouth with `--margin 320`, plus M1b and FootW with `--pass2-204`. For M1b and FootW, cut depth, W1, W8, W10, W12 and relief match your table. I did not repeat D1 and D2 or run the other seven regions.

- **A1, ditch:** gone in Dry, in the numbers and in the picture.
- **W2 by my flood:** M1b 0.53 %, FootW 0.48 %, Dry 0.05 %, FootEsouth 0.72 %. The 19.4 % in your table for FootEsouth counts closed basins. Please print the value with lakes as exits next to it, so the flag disappears.
- **W8 by my tool:** at most 0.07 %.
- **M1b, W10 = 3 cells at one steep lake shore, and three lake outlets up to 10.9 m too high in the store:** accepted for G5. Check them again in the close view (G7).

## Second 204 m pass: drop it

I asked for it because side streams might end high above the deepened rivers. I measured that now, and they do not. For side streams of 5 to 50 km2 I compared the last 0.5 km with their slope 1 to 3 km above the mouth:

| | side streams | with an extra drop over 30 m at the mouth |
|---|---|---|
| M1b before the valley cut | 678 | 2 % |
| M1b final, without pass 2 | 666 | 2 % |
| M1b final, with pass 2 | 662 | 1 % |
| FootW final, without pass 2 | 361 | 3 % |

The pictures look almost the same with and without it. With it, a lake in M1b (900, 1300) breaks into pieces, W2 rises to 1.11 %, and a tile takes 40 to 50 % longer. So your recommendation is right. Please **remove the code** instead of leaving it switched off, and keep the table in `findings.md`. Spec v19 now says "once" (rule 45).

## Step 7: bends (rule 29)

**Goal:** large rivers get natural bends on soft, flat ground and stay calm in rock and gorges.

What rule 29 asks for, in short:
- It applies to rivers about 12 m wide and more, after the smooth courses and **before** the 204 m level.
- The river shifts sideways over simulated time, driven by its own curves. Narrow necks are cut off. Only the last course is kept.
- The valley moves with its river. The widened floor is land at bank height.
- Soft ground gives lively bends, hard rock few (rule 38). The first version may use factor 1, but must have the input.
- Starting values from the lab: course smoothed over 480 m; upstream effect fades over 1.4 widths; 220 steps; belt at most 5 widths to each side; banks blend over 2 km; self-contact when closer than 1.3 widths, measured from the banks, not the centre lines.
- Bends run once for the whole river, not per tile (rule 45).

**Three things to watch:**
1. **The 204 m level must keep the course.** Today it traces the river again on the mesh. That gives a zigzag of the same size for every river, and kinks in wide ones: bends tighter than twice the width on 4 to 9 % of the length of rivers over 80 m wide (FootW, about 1300 to 1350, 500 to 540). Hand over the curve itself, and smooth by river width. Mark: at most 1 % of the length of rivers wider than 30 m, cut-offs and joins excluded.
2. **Small rivers must not curl evenly like a coil.** That happened in my lab test. Bend size follows river width, and varies with slope, ground and side rivers.
3. **No bends through ridges.** Where valley walls are close, the river stays in its valley.

## Cost: measure at G6, optimise in step 8

The owner sees streaming and generation speed as a risk. No speed work in step 7, but please measure generation now.

**My first measurement** (M1b, one thread, my machine, your code):

| | time |
|---|---|
| Your chain with the base read from the cache | 80 s |
| The same with an empty cache | 321 s |

So reading the terrain function takes about **three quarters** of the time, and your reported 70 s per region most likely do not include it (please check). The prototype evaluates `inputs.base` in full at every sample. Rule 8 (fast read) is not built. In my lab it made this read about 40 times cheaper for a view tile, with at most 5 cm difference up to 76 m point spacing. For the bake it is untested.

**Rough size for the planet:** an Earth-size planet with 30 % land has about 7,400 such boxes. Scaled as it is, that is about 36 hours on 18 threads at my machine's speed; terrain's share is 9.6 hours (BUDG-014). This is too high for production, because the 814 m window is solved again for every box and the test harness reads extra samples. The owner's machine is also faster. So the true value could be on either side of the limit. That is why it needs a proper number.

**Please report for G6 (C1, generation):**
1. Processor time per stage on one thread with an empty cache, for M1b and F1. Keep apart: base read, 814 m level, 204 m level, river steps and bends, lakes, valleys, checks. Checks do not count towards generation.
2. Number of base samples per stage, and time per sample.
3. The same scaled to the planet: 814 m level once per landmass, 204 m tiles with 15 km overlap, land only. State every assumption.
4. A conversion to the owner's machine. Run a part of main whose time there is documented, in the same run and on one thread: `spikes/local-relief/results/results.md` gives 5.3 to 6.1 ms per tile. Give a range, not one number.
5. Peak memory, and bytes per mesh point.

**For step 8 (do not build it now):** start with a plain version of the close view and measure its cost before working on the look: tile build time against main in the same run (at most +25 %, TEST-248), tiles seen from afar, and counts of tiles, points, bytes and river reads. Then the look, then speed. The fast read (rule 8) belongs there as its own switchable change, for the bake too.

## Report and pictures

**Report for G6:** all G5 numbers again for all regions, the tight-bend share from point 1, A2 (longest straight river, at most 12 km), ratio of river length to valley length by width class, D1, D2 and the cost numbers above. Flag every value over its mark.

**Pictures for the owner:** F1 and n2 as the main regions, plus Dry and FootW: whole region and one close crop each, before and after, sun top left, rivers drawn at their true width. Stop at G6.
