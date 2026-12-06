"""SPIKE-155 pre-read: TEST-182's direction share of the fine band (2.5-6.5 cells) on 256-cell crops of B + L, split by the crop's relief. Ribs along x = along L's rows (wave vector along y)."""
import sys
import numpy as np
D = "C:/DEV/SeriousPlanetData/tmp/s7-z0/after"
def read(name):
    L = np.fromfile(f"{D}/{name}/L.f32", dtype="<f4").reshape(3072, 3072).astype(np.float64)
    B = np.fromfile(f"{D}/{name}/base.f32", dtype="<f4").reshape(3072, 3072).astype(np.float64)
    return B + L, L
n = 256
w1 = np.hanning(n)
win = np.outer(w1, w1)
ky, kx = np.meshgrid(np.fft.fftfreq(n) * n, np.fft.fftfreq(n) * n, indexing="ij")
kr = np.hypot(kx, ky)
wl = np.where(kr > 0, n / np.maximum(kr, 1e-9), np.inf)
band = (wl >= 2.5) & (wl < 6.5)
ang = np.degrees(np.arctan2(kx, -ky)) % 180           # TEST-182: rib angle = atan2(kx, -ky) mod 180 (0 along +x ... see spec)
def share(crop, centre, half=20.0):
    z = crop - crop.mean()
    P = np.abs(np.fft.fft2(z * win)) ** 2
    tot = P[band].sum()
    if tot <= 0: return np.nan, 0.0
    d = np.abs(((ang - centre) + 90) % 180 - 90)
    return P[band & (d <= half)].sum() / tot, np.sqrt(tot / (n ** 4 * (3 / 8) ** 2))
for name in sys.argv[1:]:
    Z, L = read(name)
    rows = []
    for j in range(0, 3072 - n + 1, n):
        for i in range(0, 3072 - n + 1, n):
            c = Z[j:j + n, i:i + n]
            if (c <= 0).any(): continue
            sx, rms = share(c, 90.0)     # ribs along x: rib angle 90 in the spec's convention (sinusoid along x reads 1 at 90 degrees)
            sy, _ = share(c, 0.0)
            sd1, _ = share(c, 45.0); sd2, _ = share(c, 135.0)
            rows.append((sx, sy, max(sx, sy, sd1, sd2), rms, c.max() - c.min()))
    a = np.array(rows)
    print(f"[{name}] land crops {len(a)}")
    q = lambda v: np.percentile(v, [10, 50, 90]).round(3)
    print("  share along x (L's rows) p10/p50/p90", q(a[:, 0]), "; along y", q(a[:, 1]), "; lattice share", q(a[:, 2]), "; fine band RMS m", q(a[:, 3]))
    order = np.argsort(a[:, 4]); t = len(a) // 3
    for nm, sl in (("flat third (crop range low)", order[:t]), ("middle", order[t:2 * t]), ("steep third", order[2 * t:])):
        s = a[sl]
        print(f"  {nm}: range {np.median(s[:,4]):.0f} m, x-share p50 {np.median(s[:,0]):.3f} p90 {np.percentile(s[:,0],90):.3f}, y-share p50 {np.median(s[:,1]):.3f}, lattice p50 {np.median(s[:,2]):.3f}, band rms p50 {np.median(s[:,3]):.2f} m")
