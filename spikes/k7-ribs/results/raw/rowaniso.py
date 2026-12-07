"""SPIKE-155 pre-read: is L (the stored change) row-structured? Ratio of second-difference energy across rows (along y) to along rows (along x), on land, overall, by local relief, and per 256-crop."""
import sys
import numpy as np
D = "C:/DEV/SeriousPlanetData/tmp/s7-z0/after"
for name in sys.argv[1:]:
    L = np.fromfile(f"{D}/{name}/L.f32", dtype="<f4").reshape(3072, 3072).astype(np.float64)
    B = np.fromfile(f"{D}/{name}/base.f32", dtype="<f4").reshape(3072, 3072).astype(np.float64)
    Z = B + L
    land = Z > 0
    # second differences of Z (B is smooth, so Z's fine structure is L's)
    dyy = Z[2:, 1:-1] - 2 * Z[1:-1, 1:-1] + Z[:-2, 1:-1]
    dxx = Z[1:-1, 2:] - 2 * Z[1:-1, 1:-1] + Z[1:-1, :-2]
    m = land[1:-1, 1:-1] & land[2:, 1:-1] & land[:-2, 1:-1] & land[1:-1, 2:] & land[1:-1, :-2]
    # local relief (5 x 5 range) to stratify
    from scipy.ndimage import maximum_filter, minimum_filter
    rel = (maximum_filter(Z, 9) - minimum_filter(Z, 9))[1:-1, 1:-1]
    print(f"[{name}] land cells {int(m.sum())}")
    ey, ex = (dyy[m] ** 2).mean(), (dxx[m] ** 2).mean()
    print(f"  overall: E_y/E_x = {ey/ex:.3f} (RMS dyy {np.sqrt(ey):.3f} m, dxx {np.sqrt(ex):.3f} m); median |dyy| / median |dxx| = {np.median(np.abs(dyy[m]))/np.median(np.abs(dxx[m])):.3f}")
    for lo, hi in ((0, 1), (1, 5), (5, 20), (20, 80), (80, 1e9)):
        s = m & (rel >= lo) & (rel < hi)
        if s.sum() > 1000:
            ey, ex = (dyy[s] ** 2).mean(), (dxx[s] ** 2).mean()
            print(f"  9x9 relief {lo:>4}..{hi:>6.0f} m: cells {int(s.sum()):>8}, E_y/E_x {ey/ex:.3f}, median |dyy|/|dxx| {np.median(np.abs(dyy[s]))/max(np.median(np.abs(dxx[s])),1e-9):.3f}")
    # per 256 crop
    r = []
    for j in range(0, 3072 - 256 + 1, 256):
        for i in range(0, 3072 - 256 + 1, 256):
            s = m[j:j + 256 - 2, i:i + 256 - 2] if False else m[j:j + 254, i:i + 254]
            if s.mean() < 0.99: continue
            a, b = dyy[j:j + 254, i:i + 254][s], dxx[j:j + 254, i:i + 254][s]
            r.append(np.sqrt((a ** 2).mean() / (b ** 2).mean()))
    r = np.array(r)
    print(f"  per 256-crop sqrt(E_y/E_x): n {len(r)}, p10/p50/p90 {np.percentile(r,[10,50,90]).round(3)}, max {r.max():.3f}")
