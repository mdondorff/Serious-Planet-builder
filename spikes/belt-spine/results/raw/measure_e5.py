"""S-Erosion-7 E5: the reads of D2 on a bl_dump window (base.f32, s0.f32; L cells of 101.8 m; the counted box is the dump's `box (bx0, by0, bx1, by1)` of window.txt, rivers off).
Safety bars: detail under 25 km (10 km, 5 km and 2 km relief p50 and p95 of S0 on the land of the box, against main); closed basins and their depth p95 (the SPIKE-140 rules: priority fill raising a cell by more than 0.5 m,
connected sets of at least 16 cells, outlets the sea and the dump border). Reported only: the 5 km relief CV over 25 km blocks and the 25 km block-mean elevation std (of land blocks).
Usage: python -I measure_e5.py <dump dir> <label>"""
import re, sys
import numpy as np
from scipy.ndimage import maximum_filter, minimum_filter, label as cc
from skimage.morphology import reconstruction

d, label = sys.argv[1], sys.argv[2]
txt = open(f"{d}/window.txt").read()
W, H = [int(v) for v in re.search(r"L window (\d+) x (\d+)|window (\d+) x (\d+)", txt).group(0).split() if v.isdigit()][:2] if "L window" in txt else (0, 0)
m = re.search(r"solve .*?L window (\d+) x (\d+)", txt)
W, H = int(m.group(1)), int(m.group(2))
bx0, by0, bx1, by1 = [int(v) for v in re.search(r"box \((\d+), (\d+), (\d+), (\d+)\)", txt).groups()]
CELL = 101.8


def load(name):
    return np.fromfile(f"{d}/{name}.f32", dtype="<f4").reshape(H, W).astype(np.float64)


def relief(z, km):
    k = max(3, int(round(km * 1000 / CELL)))
    return maximum_filter(z, size=k) - minimum_filter(z, size=k)


def blocks25(a):
    b25 = int(25e3 / CELL)
    ny, nx = a.shape[0] // b25, a.shape[1] // b25
    return a[: ny * b25, : nx * b25].reshape(ny, b25, nx, b25)


def cv5(z, land):
    rel = relief(z, 5)[by0:by1, bx0:bx1]
    lb = land[by0:by1, bx0:bx1]
    bl = blocks25(rel).mean(axis=(1, 3))
    return float(bl.std() / bl.mean())


def block_std(z, land):
    zz = z[by0:by1, bx0:bx1]
    lb = land[by0:by1, bx0:bx1]
    b = blocks25(zz).mean(axis=(1, 3))
    ok = blocks25(lb.astype(float)).mean(axis=(1, 3)) > 0.5
    return float(b[ok].std()), float(b[ok].mean())


def basins(z):
    seed = np.full_like(z, z.max() + 1.0)
    edge = np.zeros(z.shape, bool)
    edge[0, :] = edge[-1, :] = edge[:, 0] = edge[:, -1] = True
    out = edge | (z <= 0)
    seed[out] = z[out]
    depth = reconstruction(seed, z, method="erosion") - z
    lab, _ = cc(depth > 0.5, structure=np.ones((3, 3)))
    big = np.bincount(lab.ravel()) >= 16
    big[0] = False
    return big[lab], depth


for name in ["base", "s0"]:
    z = load(name)
    land = z > 0
    lb = land[by0:by1, bx0:bx1]
    mm, dep = basins(z)
    mb = mm[by0:by1, bx0:bx1] & lb
    dm = dep[by0:by1, bx0:bx1][mb]
    rel = {km: relief(z, km)[by0:by1, bx0:bx1][lb][::7] for km in (2, 5, 10)}
    bs, bm = block_std(z, land)
    print(f"{label} {name}: land {100 * lb.mean():.1f} % of the box; closed basins {100 * mb.sum() / lb.sum():.2f} % of land, depth p50 {np.median(dm) if dm.size else 0:.0f} p95 {np.percentile(dm, 95) if dm.size else 0:.0f} m; "
          + "; ".join(f"{km} km relief p50 {np.percentile(r, 50):.0f} p95 {np.percentile(r, 95):.0f} m" for km, r in rel.items())
          + f"; 5 km relief CV {cv5(z, land):.3f}; 25 km block-mean elevation std {bs:.0f} m (mean {bm:.0f} m)", flush=True)
