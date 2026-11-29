"""E2 (ADR 0132 claim 1): the R1h valley crop, rivers on against rivers off. Reads the two stored grounds of commit_ground.rs (f32, 3,072 x 3,072 L cells of 101.8 m, the `alpine` box inside R1h),
picks the 384-cell crop where the two differ most (sum of |on - off|), and draws three panels side by side: rivers off, rivers on, and the difference (red lower with rivers on, blue higher; full at 10 m),
hillshaded under a 10 degree sun from azimuth 315. Prints the numbers. Usage: python -I rivers_crop.py <ground-on.f32> <ground-off.f32> <out.png>"""
import sys
import numpy as np
from PIL import Image

on_p, off_p, out = sys.argv[1], sys.argv[2], sys.argv[3]
N = 3072
on = np.fromfile(on_p, dtype="<f4").reshape(N, N).astype(np.float64)
off = np.fromfile(off_p, dtype="<f4").reshape(N, N).astype(np.float64)
d = on - off
land = (on > 0) | (off > 0)
print(f"cells changed (|diff| > 0.01 m): {100 * (np.abs(d) > 0.01).mean():.2f} % of the box; lowered by rivers on: {100 * (d < -0.01).mean():.2f} %, raised: {100 * (d > 0.01).mean():.2f} %")
print(f"diff p50 / p95 / p99 / max lowering over changed cells: " + " / ".join(f"{v:.1f}" for v in [np.percentile(-d[d < -0.01], 50), np.percentile(-d[d < -0.01], 95), np.percentile(-d[d < -0.01], 99), -d.min()]) + " m")
S = 384
best = (-1.0, 0, 0)
for y in range(0, N - S + 1, 64):
    for x in range(0, N - S + 1, 64):
        v = np.abs(d[y:y + S, x:x + S]).sum()
        if v > best[0]:
            best = (v, x, y)
_, bx, by = best
print(f"crop {S} x {S} L cells at box cell ({bx}, {by}); mean |diff| {best[0] / S / S:.2f} m")


def shade(z, cell=101.8, az=315.0, alt=10.0):
    gy, gx = np.gradient(z, cell)
    slope = np.hypot(gx, gy)
    aspect = np.arctan2(gy, -gx)
    zen = np.radians(90 - alt)
    azr = np.radians(360 - az + 90)
    h = np.cos(zen) * np.cos(np.arctan(slope)) + np.sin(zen) * np.sin(np.arctan(slope)) * np.cos(azr - aspect)
    return np.clip(h, 0, 1)


def panel(z):
    g = shade(z)[by:by + S, bx:bx + S]
    return np.repeat((40 + 200 * g)[:, :, None], 3, axis=2).astype(np.uint8)


dd = d[by:by + S, bx:bx + S]
t = np.clip(dd / 10.0, -1, 1)
diff = np.zeros((S, S, 3), np.uint8)
diff[..., 0] = np.where(t < 0, 255, 255 * (1 - t)).astype(np.uint8)
diff[..., 1] = (255 * (1 - np.abs(t))).astype(np.uint8)
diff[..., 2] = np.where(t > 0, 255, 255 * (1 + t)).astype(np.uint8)
img = np.concatenate([panel(off), panel(on), diff], axis=1)
Image.fromarray(img).resize((img.shape[1] * 2, img.shape[0] * 2), Image.NEAREST).save(out)
print("written", out, "left to right: rivers off, rivers on, difference (red lower with rivers on, full at 10 m)")
