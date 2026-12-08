"""E3 H2: the jump of the picture across a level boundary of the plan (mask) minus the local gradient, against non-boundary pairs.
usage: python -I seam.py DIR [DIR...]  (each DIR holds <pose>.png and <pose>-levels.png)"""
import sys, os, glob
import numpy as np
from PIL import Image

def load(p):
    return np.asarray(Image.open(p).convert("RGB")).astype(np.int32)

def stats(img, mask):
    h, w, _ = img.shape
    sky = (mask == np.array([255, 0, 255])).all(axis=2)
    # the pose label (bottom left) and the horizon strip are excluded
    valid = ~sky
    valid[h - 70:, :300] = False
    out = {"boundary": [], "interior": []}
    for axis in (0, 1):
        # pair (p, p+1) along `axis`; the neighbours p-1 and p+2 give the local gradient
        a = np.take(img, range(1, (h if axis == 0 else w) - 2), axis=axis)
        b = np.take(img, range(2, (h if axis == 0 else w) - 1), axis=axis)
        am = np.take(mask, range(1, (h if axis == 0 else w) - 2), axis=axis)
        bm = np.take(mask, range(2, (h if axis == 0 else w) - 1), axis=axis)
        pm = np.take(mask, range(0, (h if axis == 0 else w) - 3), axis=axis)
        qm = np.take(mask, range(3, (h if axis == 0 else w)), axis=axis)
        pv = np.take(img, range(0, (h if axis == 0 else w) - 3), axis=axis)
        qv = np.take(img, range(3, (h if axis == 0 else w)), axis=axis)
        va = np.take(valid, range(1, (h if axis == 0 else w) - 2), axis=axis)
        vb = np.take(valid, range(2, (h if axis == 0 else w) - 1), axis=axis)
        jump = np.abs(a - b).max(axis=2)
        g0 = np.abs(a - pv).max(axis=2)
        g1 = np.abs(qv - b).max(axis=2)
        seam = jump - 0.5 * (g0 + g1)
        diff = (am != bm).any(axis=2)
        # clean pairs: only one boundary in the four pixels, no sky
        clean_b = diff & (pm == am).all(axis=2) & (qm == bm).all(axis=2) & va & vb
        clean_i = ~diff & (pm == am).all(axis=2) & (qm == bm).all(axis=2) & (am == bm).all(axis=2) & va & vb
        out["boundary"].append(seam[clean_b])
        out["interior"].append(seam[clean_i])
    return {k: np.concatenate(v) for k, v in out.items()}

def summarize(v):
    if len(v) == 0:
        return "n=0"
    return f"n={len(v):6d} median {np.median(v):6.2f}  p90 {np.percentile(v, 90):6.2f}  p99 {np.percentile(v, 99):6.2f}  over2 {100.0 * np.mean(v > 2):5.1f}%"

if __name__ == "__main__":
    for d in sys.argv[1:]:
        print(f"== {os.path.basename(d)}")
        for p in sorted(glob.glob(os.path.join(d, "*-levels.png"))):
            name = os.path.basename(p)[: -len("-levels.png")]
            img = load(os.path.join(d, name + ".png"))
            s = stats(img, load(p))
            print(f"  {name:18s} boundary {summarize(s['boundary'])}")
            print(f"  {'':18s} interior {summarize(s['interior'])}")
