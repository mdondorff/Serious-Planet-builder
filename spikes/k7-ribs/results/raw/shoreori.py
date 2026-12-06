"""SPIKE-155 pre-read: orientation of lake shorelines (the wet mask's boundary) in the grid frame: histogram of the boundary direction (mod 180) in 8 bins of 22.5 degrees centred on 0 (along +x = rows), 45, 90 (columns), 135."""
import sys
import numpy as np
from scipy import ndimage as ndi
for path in sys.argv[1:]:
    wet = np.fromfile(f"{path}/wet.u8", dtype=np.uint8)
    n = int(round(wet.size ** 0.5)); m = (wet.reshape(n, n) > 0).astype(np.float64)
    g = ndi.gaussian_filter(m, 1.2)
    gy, gx = np.gradient(g)
    mag = np.hypot(gx, gy)
    sel = mag > 0.05
    # boundary direction = perpendicular to the gradient; angle in grid frame, x right, y 'north' (index j increasing): atan2(dy, dx) of the boundary tangent
    ang = (np.degrees(np.arctan2(gx, -gy)) % 180)[sel]     # tangent = (-gy, gx) -> angle atan2(gx, -gy)
    w = mag[sel]
    bins = ((ang + 11.25) // 22.5).astype(int) % 8
    h = np.bincount(bins, weights=w, minlength=8); h /= h.sum()
    names = ["0 (rows)", "22.5", "45", "67.5", "90 (columns)", "112.5", "135", "157.5"]
    print(f"[{path}] boundary pixels {int(sel.sum())}: " + ", ".join(f"{a} {100*b:.1f} %" for a, b in zip(names, h)) + "   (isotropic 12.5 % each)")
