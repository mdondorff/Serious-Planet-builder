# SPIKE-167 speckle metric: fine luminance energy mean |L - box5(L)| over a region, and the share of pixels with |L - box9(L)| > 12.
import sys
import numpy as np
from PIL import Image


def lum(p):
    a = np.asarray(Image.open(p).convert('RGB')).astype(np.float64)
    return 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]


def box(L, k):
    pad = k // 2
    P = np.pad(L, pad, mode='edge')
    c = np.pad(P.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    h, w = L.shape
    return (c[k:k + h, k:k + w] - c[:h, k:k + w] - c[k:k + h, :w] + c[:h, :w]) / (k * k)


for spec in sys.argv[1:]:
    path, reg = spec.split('@') if '@' in spec else (spec, None)
    L = lum(path)
    x0, x1, y0, y1 = map(int, reg.split(',')) if reg else (0, L.shape[1], 0, L.shape[0])
    f5 = np.abs(L - box(L, 5))[y0:y1, x0:x1]
    f9 = np.abs(L - box(L, 9))[y0:y1, x0:x1]
    print(f"{path.split('/')[-1]} [{x0}..{x1},{y0}..{y1}] fine5 mean {f5.mean():.2f}  share|d9|>12 {100 * (f9 > 12).mean():.2f} %")
