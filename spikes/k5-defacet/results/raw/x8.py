"""SPIKE-145: X8, SPIKE-143's lattice excess at the 814 m lattice (period 8 L cells), as TEST-177 defines it (`planet_cache::metric_calibration::lattice_excess_at`): over the land cells of the counted
box (a cell counts when it and both neighbours along the axis are land), the share of the squared second differences held by the two adjacent phases (x mod 8, y mod 8) that hold most, over 2/8, minus 1;
the mean of the two axes. A lattice-free surface reads about 0. Reads a window dump's s0.f32 (8,160 x 8,160 L cells, origin a multiple of 8). Usage: python -I x8.py <dump dir> [label]"""
import sys
import numpy as np

d = sys.argv[1]
label = sys.argv[2] if len(sys.argv) > 2 else d
N, a, b, P = 8160, 1600, 6560, 8
z = np.fromfile(f"{d}/s0.f32", dtype="<f4").reshape(N, N).astype(np.float64)
land = z > 0


def share(h):
    t = h.sum()
    if t <= 0:
        return None
    return max((h[i] + h[(i + 1) % P]) / t for i in range(P))


res = []
for axis in (0, 1):
    zz = z[a - 1:b + 1, a - 1:b + 1] if True else z
    L = land[a - 1:b + 1, a - 1:b + 1]
    if axis == 0:   # along x (columns)
        d2 = zz[1:-1, 2:] - 2 * zz[1:-1, 1:-1] + zz[1:-1, :-2]
        m = L[1:-1, 2:] & L[1:-1, 1:-1] & L[1:-1, :-2]
        phase = (np.arange(a, b)[None, :] % P) * np.ones((b - a, 1), dtype=int)
    else:           # along y (rows)
        d2 = zz[2:, 1:-1] - 2 * zz[1:-1, 1:-1] + zz[:-2, 1:-1]
        m = L[2:, 1:-1] & L[1:-1, 1:-1] & L[:-2, 1:-1]
        phase = (np.arange(a, b)[:, None] % P) * np.ones((1, b - a), dtype=int)
    h = np.bincount(phase[m], weights=(d2[m] ** 2), minlength=P)
    res.append(share(h))
per = 2.0 / P
vals = [r for r in res if r is not None]
x8 = (sum(vals) / len(vals)) / per - 1.0 if vals else float("nan")
print(f"{label}: X8 {x8:.3f} (x share {res[0]:.4f}, y share {res[1]:.4f}, uniform {per:.4f})")
