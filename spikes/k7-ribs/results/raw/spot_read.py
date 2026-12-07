"""SPIKE-155: TEST-182 shares at a spot from a frame_map dump of one baked tile. usage: spot_read.py DIR X Y [BASELINE_DIR]"""
import re, sys
import numpy as np
D, X, Y = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
base_dir = sys.argv[4] if len(sys.argv) > 4 else None
txt = open(f"{D}/window.txt").read()
w, h = (int(v) for v in re.search(r"size (\d+) x (\d+)", txt).groups())
ox, oy = (int(v) for v in re.search(r"origin \((\d+), (\d+)\)", txt).groups())
def load(d):
    L = np.fromfile(f"{d}/L.f32", dtype="<f4").reshape(h, w).astype(np.float64)
    B = np.fromfile(f"{d}/base.f32", dtype="<f4").reshape(h, w).astype(np.float64)
    return B, L
n = 256
w1 = np.hanning(n); win = np.outer(w1, w1)
ky, kx = np.meshgrid(np.fft.fftfreq(n) * n, np.fft.fftfreq(n) * n, indexing="ij")
kr = np.hypot(kx, ky); wl = np.where(kr > 0, n / np.maximum(kr, 1e-9), np.inf); band = (wl >= 2.5) & (wl < 6.5)
ang = np.degrees(np.arctan2(kx, -ky)) % 180
def shares(c):
    z = c - c.mean(); P = np.abs(np.fft.fft2(z * win)) ** 2; tot = P[band].sum()
    r = {a: P[band & (np.abs(((ang - a) + 90) % 180 - 90) <= 20)].sum() / tot for a in (0, 45, 90, 135)}
    return r, float(np.sqrt(tot / (n ** 4 * (3 / 8) ** 2)))
B, L = load(D)
i0, j0 = X - ox - n // 2, Y - oy - n // 2
assert i0 >= 0 and j0 >= 0 and i0 + n <= w and j0 + n <= h, "the crop must lie in the dump"
Z = B + L
c = Z[j0:j0 + n, i0:i0 + n]
r, rms = shares(c)
land = float((c > 0).mean())
print(f"{D}: spot ({X},{Y}) crop land {land:.3f}; share 0:{r[0]:.3f} 45:{r[45]:.3f} 90:{r[90]:.3f} 135:{r[135]:.3f}; lattice {max(r.values()):.3f}; fine band RMS {rms:.2f} m; L p5/p50/p95 {np.percentile(L[j0:j0+n,i0:i0+n],[5,50,95]).round(2)}")
if base_dir:
    B0, L0 = load(base_dir)
    d = (L - L0)[j0:j0 + n, i0:i0 + n]
    print(f"   vs {base_dir}: L difference p50/p95/max abs {np.percentile(np.abs(d),[50,95,100]).round(2)} m")
