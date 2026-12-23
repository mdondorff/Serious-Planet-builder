# SPIKE-167 speck metric calibration (TEST-155 style): known speck share in, measured share out.
import sys
import numpy as np
from PIL import Image


def box(L, k):
    pad = k // 2
    P = np.pad(L, pad, mode='edge')
    c = np.pad(P.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    h, w = L.shape
    return (c[k:k + h, k:k + w] - c[:h, k:k + w] - c[k:k + h, :w] + c[:h, :w]) / (k * k)


def measure(L):
    return 100 * (np.abs(L - box(L, 9)) > 12).mean()


rng = np.random.default_rng(167)
H, W = 450, 1240
y, x = np.mgrid[0:H, 0:W]
backs = {
    'flat': np.full((H, W), 120.0),
    'gradient+lowfreq': 90 + 0.05 * x + 15 * np.sin(x / 40.0) * np.cos(y / 55.0),
}
if len(sys.argv) > 1:
    a = np.asarray(Image.open(sys.argv[1]).convert('RGB')).astype(np.float64)
    L = 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]
    L = L[:H, :W]
    backs['real crop blurred'] = box(box(box(L, 9), 9), 9)
print('background | speck | contrast | share in % | share out %')
for name, B in backs.items():
    print(f'{name} | none | - | 0.00 | {measure(B):.2f}')
    for size in (1, 2):
        for c in (8, 13, 16, 30, 60):
            for s in (1.0, 5.0, 20.0):
                H, W = B.shape; n = int(s / 100 * H * W / (size * size))
                ys = rng.integers(0, H // size, n) * size
                xs = rng.integers(0, W // size, n) * size
                mask = np.zeros((H, W), bool)
                for dy in range(size):
                    for dx in range(size):
                        mask[ys + dy, xs + dx] = True
                sign = np.where(rng.random((H, W)) < 0.5, -1.0, 1.0)
                Ls = B + mask * sign * c
                print(f'{name} | {size}x{size} | {c} | {100 * mask.mean():.2f} | {measure(Ls):.2f}')
