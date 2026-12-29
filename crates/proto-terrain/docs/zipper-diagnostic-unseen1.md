# Diagnostic Report: "Zipper" Artifacts on Narrow `204 m` Ravines (`Unseen1`)

## Summary

- **Problem:** Under grazing cross-sun (`45° NE`) at 1:1 zoom (`102 m/px`), narrow steep ravines cut by the `204 m` Voronoi erosion pass (`05_mesh_204`) show periodic alternating notches/beads ("zipper" teeth, spaced `~2–5` local pixels / `~200–500 m`) along both banks.
- **Root cause (measured, not inferred):** Eight controlled A/B experiments on `Unseen1` rule out fixed `814 m` river beds (`--no-fixed-rivers`), unweighted MLS quadrature (`w * poly_area`), `204 m` single-receiver breaching (`breach_204 = 0`), `crest_fade` lip-locking (`ridge_slope = 0`), and 1-cell hillslope rilling (fading stream power below `8` or `24` cells made the zipper **sharper**). The zipper is **the 1-cell-wide zig-zagging chain of full-jitter `204 m` Voronoi channel sites itself**, cut `55–164 m` deep into a flat highland plateau and sampled onto the `2×` finer `102 m` grid.
- **Key finding for Step 6 / the lab:** Box 2 contains **two** zippered ravines:
  1. The main SW→NE ravine (`A = 133–139 km²`, `158–164 m` deep, `0` fixed `814 m` sites): lies **above** the `50 km²` network cutoff (Rule 28), so **Step 6 Rule 33** (*valleys cut last from fitted smooth polylines*) will replace its raw 1-cell mesh cut.
  2. The lower E→W tributary (`A = 14.6–18.0 km²`, `55–68 m` deep): lies **below** the `50 km²` cutoff, so **Step 6 Rule 33 as currently scoped will NOT overwrite it**.
- **Recommendation:** Do **not** blur `102 m`, widen `MLS R`, or relax Voronoi jitter at Gate G3 (violates Rules 3 and 23, and `MLS R = 3.5` still leaves scalloping). Keep `12f2629` unchanged for G3, add `Unseen1` Box 1 & Box 2 alongside `M1b` Spot A as mandatory **Gate G5** visual checks, and align with the lab on handling `10–50 km²` plateau ravines in Step 6 (either extending smooth polyline valley carving down to `~10–15 km²` where cuts are deep, or preventing 1-cell-wide deep trenches from surviving into the `102 m` store per Rule 3).

---

## 1. Test Location & Reproduction

- **Branch / commit:** `proto/terrain-rivers` @ `12f2629` (Spec v16 Gate G3 baseline, `margin = 320`, `threads = 4`, `k_dt` and `diff_kappa` untouched).
- **Region:** `Unseen1` (`face = 4`, `seed = 16`, regional `814 m` cells `i = 8640..8831`, `j = 672..863`; `1536 × 1536` local `102 m` cells, `x0 = 69120`, `y0 = 5376`).
- **Base command:**
  ```bash
  ./target/release/proto-terrain bake --region Unseen1 --margin 320 --threads 4 --mesh --exits --crossings --l13 --no-raw --out target/proto-runs/v16-g3
  ```
- **Marked spots (exact coordinates in the `1536 × 1536` region box and the centered `512 × 512` `compare_zoom1x` crop, which starts at `(512, 512)`):**

| Spot | `compare_zoom1x` `[0..512)` (padded) | `1536`-box `[0..1536)` (padded) | Footprint | What is inside |
|---|---|---|---|---|
| **Box 1** (left orange mark, `315° NW`) | `x = 165..455, y = 150..338` (`153..467, 138..350`) | `x = 677..967, y = 662..850` (`665..979, 650..862`) | `32.0 × 21.6 km` | Main plateau canyon + 3 sharp western side-gullies + SW→NE ravine entering SE corner (`max_A = 150.2 km²`, `max_204_cut = 283.4 m`, `max_slope = 0.754`) |
| **Box 2** (right orange mark, `45° NE`) | `x = 306..429, y = 245..389` (`290..445, 229..405`) | `x = 818..941, y = 757..901` (`802..957, 741..917`) | `15.8 × 18.0 km` | Two sharp zippered ravines cut into flat plateau (`max_A = 156.9 km²`, `max_204_cut = 172.5 m`, `max_slope = 0.625`) |
| **Box 2a — SW→NE ravine** | `x = 333..413, y = 273..343` | `x = 845..925, y = 785..855` | `8.2 × 7.1 km` | **`A = 133–139 km²`** (`53` sites `>= 50 km²`, **`0` fixed `814 m` sites**), **`cut = 158–164 m`** |
| **Box 2b — Lower E→W tributary** | `x = 333..423, y = 348..386` | `x = 845..935, y = 860..898` | `9.2 × 3.9 km` | **`A = 14.6–18.0 km²`** (**`0` sites `>= 50 km²`**, `18` sites `>= 10 km²`, `4` fixed), **`cut = 55–68 m`** |

*(Exact `204 m` Voronoi channel site hops along Box 2a: `(846.0, 845.8) → (849.3, 845.8) → (850.6, 844.0) → (852.1, 843.2) → (854.3, 843.1) → (856.0, 841.3) → (858.1, 841.3) → (858.6, 839.3)` in `102 m` box coordinates — visibly alternating E/N steps of `0.5–3.3` local pixels along a 1-cell-wide `160 m`-deep trench.)*

---

## 2. Diagnostic Experiments (All Measured on `Unseen1`, `m = 320`, `08_final_bl`)

Each experiment changed **one** mechanism at a time relative to `12f2629` and was inspected visually at `4×`–`5×` nearest-neighbor pixel zoom under both `315° NW` and `45° NE` sun.

| Experiment | Change vs `12f2629` baseline | `Box 2` `max_slope` | `A1` plain `L6/L8/L2` (`Lctrl`) | `X8` | `R2 / R10` (m) | `up% / blk%` | Visual zipper verdict (`45° NE`, `4×`–`5×`) |
|---|---|---:|---|---:|---:|---:|---|
| **Baseline (`12f2629`)** | Spec v16 G3 (`MLS R=2.4`, `fixed_rivers`, `l13`) | `0.625` | `0.021/0.019/0.003` (`0.018`) | `+0.035` | `29.5 / 154.7` | `18.0 / 0.73` | Clear zipper on Box 2a (`139 km²`) and Box 2b (`18 km²`) |
| **`--no-fixed-rivers`** | Disable fixed `814 m` beds on `204 m` | — | `0.028/0.023/0.002` (`0.020`) | `+0.048` | `28.8 / 149.5` | `10.8 / 0.36` | **Unchanged** (proves unlike `M1b` Spot A, NOT from fixed `814 m` beds) |
| **Exp A: Area-MLS** | Weight `eval_mls` by `w(r) * poly_area_m2` | `0.534` | `0.019/0.023/0.004` (`0.014`) | `+0.052` | `29.7 / 154.8` | `17.1 / 0.56` | **Unchanged** (rules out unweighted MLS clumping) |
| **Exp B: `breach_204 = 0`** | Disable single-receiver `140 m` breach on `204 m` | `0.625` | `0.021/0.018/0.004` (`0.019`) | `+0.036` | `29.5 / 154.7` | `18.6 / 0.74` | **Identical** (rules out `204 m` breach slot) |
| **Exp C1: `talus = 0.25`** | Rule 26 slope collapse on `204 m` (`s_crit = 0.25`) | `0.395` | `0.017/0.016/0.001` (`0.018`) | `+0.018` | `29.5 / 155.0` | `9.2 / 0.51` | **Still present** (greatly improves `up%`/`A1`/`X8`, but 1-cell centerline still zig-zags) |
| **Exp C2: `talus = 0.35`** | Rule 26 slope collapse on `204 m` (`s_crit = 0.35`) | `0.451` | `0.021/0.014/0.003` (`0.015`) | `+0.022` | `29.5 / 154.8` | `11.1 / 0.56` | **Still present** |
| **Exp D: `ridge_slope = 0`** | Disable `crest_fade` at `204 m` only | `0.585` | `0.021/0.020/0.003` (`0.017`) | `+0.035` | `29.5 / 154.8` | `16.3 / 0.68` | **Virtually identical** (rules out `crest_fade` lip-locking) |
| **Exp E: `MLS R = 3.5`** | Widen `204 → 102 m` MLS radius `2.4 → 3.5` | `0.625` | `0.017/0.017/0.001` (`0.013`) | `+0.035` | `28.7 / 148.9` | `20.8 / 0.80` | **Softened, still scalloped** (`450–600 m` zig-zag remains; loses `R2/R10`, `A1b` `4.4 → 5.8 km`) |
| **Exp F: `talus = 0.12`** | Aggressive `204 m` slope collapse (`s_crit = 0.12`) | `0.507` | `0.017/0.018/0.003` (`0.013`) | `+0.014` | `29.6 / 157.3` | `4.8 / 0.44` | **Still present; outer-rim ribs lengthen** (slumping feeds more MFD flow into rim notches) |
| **Exp G: `A0 = 8` cells** | Smooth stream-power fade `q/(q+A0)` (`0.33 km²`) | `0.911` | `0.018/0.023/0.004` (`0.023`) | `+0.032` | `29.2 / 153.6` | `29.3 / 1.02` | **Sharper / worse** (confirms teeth are the channel vertices, not hillside rills) |
| **Exp H: `A0 = 24` cells** | Smooth stream-power fade `q/(q+A0)` (`1.0 km²`) | `1.016` | `0.017/0.026/0.004` (`0.027`) | `+0.034` | `28.3 / 151.7` | `34.4 / 1.05` | **Much sharper / worse** (isolates the raw 1-cell-wide Voronoi channel polyline cleanly) |

### What This Proves
- At `04_mesh_814`, `Unseen1`'s Box 2 is still a smooth plateau slope (`CAND 814M` shows zero trench there).
- At `05_mesh_204`, because the `814 m` level only fixes rivers `>= 300 km²` (Rule 25), a `139 km²` tributary (Box 2a) and an `18 km²` side tributary (Box 2b) incise `164 m` and `68 m` deep **entirely on the `204 m` Voronoi mesh** as 1-cell-wide channels.
- Because `204 m` sites have full `[0, 1)` random jitter (Rule 23), a 1-cell-wide channel path steps through alternating left/right-offset Voronoi sites (`0.5–3.3` local pixels per hop). Once a `60–160 m`-deep trench is 1 mesh cell wide on a jittered Voronoi graph, **no local smoothing, slope collapse, area weighting, or moderate MLS radius change removes the zig-zag of the centerline itself**.

---

## 3. Related Spec v16 Rules

| Rule | Spec v16 text / intent | Relevance to the zipper |
|---|---|---|
| **Rule 3** (Exact reading) | *"In an erosion level, shapes one or two mesh cells wide are noise of the method and must not reach the result."* / *"Blurring or refining a grid to hide it is no fix."* | Directly classifies 1-cell-wide `204 m` mesh trenches as method noise that must not survive raw into the final `102 m` store, and rules out blurring / wider `MLS R`. |
| **Rule 23** (Erosion method) | *"A point may lie anywhere in its cell with equal chance (full jitter, no relaxation); neighbours are symmetric."* | Rules out Lloyd relaxation / jitter reduction (which would bring back `L2` square-grid lock). |
| **Rule 25** (`814 → 204 m` handover) | *"The 814 m level fixes only large rivers, about 300 km² and more... The 204 m level takes over these and the broad shape. Smaller streams follow the water there..."* | Explains why the `139 km²` Box 2a river was not fixed at `814 m` and cut `164 m` deep on `204 m`. |
| **Rule 26** (`204 m` mesh) | *"Sediment and slope collapse, if wanted, run on the 204 m mesh."* | Tested in Exp C1/C2/F: helps `W1` (`18% → 4.8%`) and `A1`/`X8`, but does not remove the 1-cell channel zig-zag. |
| **Rule 28** (River network) | *"Width = 7.2 · √discharge, so the network must reach down to about 50 km²."* | Places Box 2a (`139 km²`) **inside** the river network, and Box 2b (`18 km²`) **outside** it. |
| **Rule 30 & Rule 33** (Fit & Valleys cut last, Step 6) | *"After the 204 m level, each river... moves as a whole into the lowest line of its valley... Valleys are cut last, from the final rivers, into the stored ground... from smooth curves, not straight pieces."* | Solves Box 2a (`139 km²`) and `M1b` Spot A cleanly in Step 6 — **provided** the raw 1-cell `204 m` mesh trench is replaced/masked by the smooth fitted valley carve, and raises the question of what happens to `10–50 km²` trenches like Box 2b. |

---

## 4. Solution Options

1. **Option 1 — Step 6 Rule 30/33 smooth valley carving + evaluate sub-`50 km²` coverage (Spec-aligned, fixes source):**
   - For all rivers `>= 50 km²` (including Box 2a at `139 km²` and `M1b` Spot A), Step 6 fits smooth river polylines (Rule 30) and carves smooth valley walls last (Rule 33). If the stored `204 m` ground before Rule 33 transfers the **broad `204 m` shape** (or smooths out 1-cell channel slots along carved rivers) rather than keeping raw 1-cell Voronoi trenches, Box 2a's zipper disappears completely.
   - **Open gap:** Box 2b (`15–18 km²`, `68 m` deep) is below `50 km²`. To cover it under Option 1, either extend smooth polyline valley-carving (no river rendering needed, ground-only valley carve) down to `~10–15 km²` wherever `204 m` cut exceeds `~20 m`, or pair Option 1 with Option 2 below.
   - *Pros:* Follows Rules 3, 23, 30, 33 directly; zero blurring of ridges/crests; fixes `M1b` Spot A and Box 2a together.
   - *Cons:* Requires Step 6 (not yet built at G3); sub-`50 km²` ravines need a deliberate policy from the lab.

2. **Option 2 — Prevent 1-cell-wide trenches in `204 m` erosion (`mesh_204` channel-width / `mfd_p` / broad-transfer split):**
   - Follow Rule 3 (*"shapes one or two mesh cells wide are noise of the method and must not reach the result"*) directly on the `204 m → 102 m` handover for non-network (`< 50 km²`) streams — e.g., limit `204 m` incision depth/sharpness for small streams (or spread flow wider on `204 m` via lower `mfd_p`), while relying on Step 6 Rule 33 for real incised valleys `>= 50 km²` (and Step 8 close-view local relief for fine gullies `< 1 km`).
   - *Pros:* Eliminates sub-`50 km²` zippers (Box 2b and Box 1 side gullies) at the source without adding thousands of tiny `10 km²` polylines to the river graph.
   - *Cons:* Needs testing across `F1`, `n2`, `M1b`, `R1h`, `Unseen1` to ensure `R2` (`2 km` relief) does not drop below `90%` of Control.

3. **Option 3 — Add Rule 26 `204 m` slope collapse (`talus ~ 0.25`) as a secondary aid (NOT a standalone zipper fix):**
   - Measured benefit on `Unseen1`: cut `up%` in half (`18.0% → 9.2%`), halved `X8` (`+0.035 → +0.018`), brought all `A1` values `< 1.0× Lctrl`, with `0.0 m` relief loss (`R2 = 29.5`, `R10 = 155.0 m`).
   - *Limitation:* Does **not** remove the zipper visually; would only be considered later if needed for `W1` / steep-wall stability, after checking `M1b` and `R1h` alpine crests.

4. **Ruled-out options (do not pursue):**
   - Widening `MLS R` (`Exp E`, `R = 3.5`) or blurring `102 m`: violates Rule 3, loses relief, worsens `A1b` (`4.4 → 5.8 km`), and still leaves `450–600 m` zig-zag scallops.
   - Relaxing Voronoi jitter: violates Rule 23 and reintroduces `L2` grid lock.
   - Area-weighted MLS (`Exp A`), `breach_204 = 0` (`Exp B`), `crest_fade = 0` (`Exp D`), or `A0` channelization fade (`Exp G/H`): proven ineffective or harmful on the zipper.

---

## 5. Recommendation & Questions for the Lab

1. **Keep `12f2629` unchanged for Gate G3.** The diagnostic proves the zipper is not a bug in our `12f2629` fixes (Rules 10, 11, 34) and cannot be fixed cleanly by any simple `204 m` parameter tweak without violating Rule 3 or Rule 23.
2. **Track `Unseen1` Box 1 (`x = 665..979, y = 650..862`) and Box 2 (`x = 802..957, y = 741..917`) as mandatory Gate G5 visual checks** alongside `M1b` Spot A (`x = 756..967, y = 516..597`).
3. **Questions for the lab session:**
   - Did the lab observe this same `204 m` Voronoi zipper on `Unseen1` (or other steep plateau cuts) before Step 6 Rule 33, and does Step 6's Rule 30 + Rule 33 cleanly remove it on `>= 50 km²` rivers like Box 2a (`139 km²`)?
   - How did the lab handle deeply incised `< 50 km²` plateau ravines like Box 2b (`15–18 km²`, `55–68 m` deep) that fall below the Rule 28 river network cutoff — did they stay clean in the lab (and if so, why didn't they zipper there?), or should Step 6 extend smoothed valley carving / Rule 3 filtering down to `~10–15 km²`?
