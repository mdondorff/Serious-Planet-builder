"""E3: the seam statistic by level pair (the mask's colour is level_color(level)). usage: python -I seam_levels.py POSE DIR..."""
import sys, os
import numpy as np
from PIL import Image
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
def lc(l): return (55 + (l * 53) % 200, 55 + (l * 97 + 30) % 200, 55 + (l * 31 + 10) % 200)
TABLE = {lc(l): l for l in range(0, 26)}
def spacing_m(l): return 10_000_000.0 / (2 ** l) / 32.0
def load(p): return np.asarray(Image.open(p).convert("RGB")).astype(np.int32)
def run(d, name):
    img, mask = load(os.path.join(d, name + ".png")), load(os.path.join(d, name + "-levels.png"))
    h, w, _ = img.shape
    lev = np.full((h, w), -1, dtype=np.int32)
    for c, l in TABLE.items():
        lev[(mask == np.array(c)).all(axis=2)] = l
    rows = {}
    for axis in (0, 1):
        n = h if axis == 0 else w
        sl = lambda a, lo, hi: np.take(a, range(lo, hi), axis=axis)
        a, b, pv, qv = sl(img, 1, n - 2), sl(img, 2, n - 1), sl(img, 0, n - 3), sl(img, 3, n)
        la, lb, lp, lq = sl(lev, 1, n - 2), sl(lev, 2, n - 1), sl(lev, 0, n - 3), sl(lev, 3, n)
        seam = np.abs(a - b).max(axis=2) - 0.5 * (np.abs(a - pv).max(axis=2) + np.abs(qv - b).max(axis=2))
        ok = (la >= 0) & (lb >= 0) & (lp == la) & (lq == lb)
        bd = ok & (la != lb)
        for x, y, s in zip(la[bd], lb[bd], seam[bd]):
            rows.setdefault((min(x, y), max(x, y)), []).append(s)
    return rows
if __name__ == "__main__":
    name = sys.argv[1]
    for d in sys.argv[2:]:
        print(f"== {os.path.basename(d)}  {name}")
        for k, v in sorted(run(d, name).items()):
            v = np.array(v)
            if len(v) < 30: continue
            print(f"  levels {k[0]:2d}-{k[1]:2d} (spacing {spacing_m(k[0]):7.0f} m)  n={len(v):5d}  median {np.median(v):5.1f}  p90 {np.percentile(v,90):5.1f}  over2 {100*np.mean(v>2):5.1f}%")
