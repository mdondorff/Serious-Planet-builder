"""S-Erosion-1 E2: the gate's numbers on a window dump (window_dump.rs: base.f32 and s0.f32 on the L grid, 8,160 x 8,160 for a 620-cell window, margin 200).
Measures over the counted box (L cells 1600-6560 a side), cells of 101.8 m (SPIKE-140 raw/mtn167.py and pits167.py, same rules):
- the CV of the 5 km relief over 25 km blocks (relief: max - min in a 5 km square, sampled every 7th cell), of the base and of S0;
- the share of the box's land in closed basins (priority fill raising a cell by more than 0.5 m, connected sets of at least 16 cells, outlets the sea and the dump's border), depth p50 and p95, of the base and of S0;
- the 10 km relief p50 and p95 (the same relief at 10 km), of S0 (and of the base).
Usage: python -I measure.py <dump dir> <label> [--box a,b]"""
import sys
import numpy as np
from scipy.ndimage import maximum_filter, minimum_filter, label as cc
from skimage.morphology import reconstruction

d, label = sys.argv[1], sys.argv[2]
a, b = 1600, 6560
if "--box" in sys.argv:
    a, b = [int(v) for v in sys.argv[sys.argv.index("--box") + 1].split(",")]
CELL = 101.8


def load(name):
    raw = np.fromfile(f"{d}/{name}.f32", dtype="<f4")
    n = int(round(np.sqrt(raw.size)))
    return raw.reshape(n, n).astype(np.float64)


def relief(z, km):
    k = max(3, int(round(km * 1000 / CELL)))
    return maximum_filter(z, size=k) - minimum_filter(z, size=k)


def cv5(z):
    rel = relief(z, 5)[a:b, a:b]
    n = rel.shape[0]
    b25 = int(25e3 / CELL)
    nb = n // b25
    blocks = rel[: nb * b25, : nb * b25].reshape(nb, b25, nb, b25).mean(axis=(1, 3))
    return float(blocks.std() / blocks.mean())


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
    land = z[a:b, a:b] > 0
    m, dep = basins(z)
    mb = m[a:b, a:b] & land
    dm = dep[a:b, a:b][mb]
    r10 = relief(z, 10)[a:b, a:b][land][::7]
    print(f"{label} {name}: 5 km relief CV {cv5(z):.3f}; closed basins {100 * mb.sum() / land.sum():.2f} % of land, depth p50 {np.median(dm) if dm.size else 0:.0f} m p95 {np.percentile(dm, 95) if dm.size else 0:.0f} m; 10 km relief p50 {np.percentile(r10, 50):.0f} m p95 {np.percentile(r10, 95):.0f} m; land {100 * land.mean():.1f} %", flush=True)
    del z, m, dep
