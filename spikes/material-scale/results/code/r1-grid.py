# SPIKE-167 grid probe: speck share and edge statistics in a band along tile edges against tile interiors.
# usage: r1-grid.py <base.png> <tiles.png> <name=img.png>...   (base and tiles: the same frame without and with the tile overlay)
import sys
import numpy as np
from PIL import Image


def rgb(p):
    return np.asarray(Image.open(p).convert('RGB')).astype(np.float64)


def lum(a):
    return 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]


def box(L, k):
    pad = k // 2
    P = np.pad(L, pad, mode='edge')
    c = np.pad(P.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    h, w = L.shape
    return (c[k:k + h, k:k + w] - c[:h, k:k + w] - c[k:k + h, :w] + c[:h, :w]) / (k * k)


def dilate(m, r):
    return box(m.astype(np.float64), 2 * r + 1) > 0


base, tiles = rgb(sys.argv[1]), rgb(sys.argv[2])
D = np.abs(tiles - base).sum(axis=2)
terrain = box(D, 9) > 0.5
# The tint is a smooth multiple of the colour; the outline is a thin outlier of the difference.
E = D - box(D, 9)
line = (E > 40) & terrain & (tiles.min(axis=2) > 150)
from scipy import ndimage
lab, n = ndimage.label(dilate(line, 1))
sizes = ndimage.sum(np.ones_like(D), lab, range(1, n + 1))
line &= np.isin(lab, 1 + np.flatnonzero(sizes >= 60))
band = dilate(line, 1) & terrain
interior = ~dilate(line, 6) & terrain
print(f'mask: terrain {100 * terrain.mean():.1f} %, line {100 * line.mean():.2f} %, band {100 * band.mean():.2f} %, interior {100 * interior.mean():.1f} %')
Image.fromarray((np.stack([line, band, interior], axis=2) * 255).astype(np.uint8)).save(sys.argv[2].replace('.tiles.png', '.mask.png'))
print('image | speck band % | speck interior % | ratio | grad band | grad interior | ratio')
imgs = {}
for spec in sys.argv[3:]:
    name, path = spec.split('=')
    L = lum(rgb(path))
    imgs[name] = L
    s = np.abs(L - box(L, 9)) > 12
    gy, gx = np.gradient(L)
    g = np.hypot(gx, gy)
    sb, si = 100 * s[band].mean(), 100 * s[interior].mean()
    print(f'{name} | {sb:.2f} | {si:.2f} | {sb / max(si, 1e-9):.2f} | {g[band].mean():.2f} | {g[interior].mean():.2f} | {g[band].mean() / g[interior].mean():.2f}')
names = list(imgs)
if len(names) >= 2:
    d = np.abs(imgs[names[1]] - imgs[names[0]])
    print(f'|{names[1]} - {names[0]}| mean: band {d[band].mean():.2f}, interior {d[interior].mean():.2f}, ratio {d[band].mean() / max(d[interior].mean(), 1e-9):.2f}')
# Control: the band moved by 8 and 12 px (same regions, off the edge); a seam shows as band > control.
ctrl = np.zeros_like(band)
for dy, dx in ((8, 0), (-8, 0), (0, 8), (0, -8), (12, 0), (-12, 0), (0, 12), (0, -12)):
    ctrl |= np.roll(np.roll(band, dy, 0), dx, 1)
ctrl &= terrain & ~dilate(line, 4)
print(f'control band {100 * ctrl.mean():.2f} %')
print('image | speck band % | speck control % | ratio | grad band | grad control | ratio')
for name, L in imgs.items():
    s = np.abs(L - box(L, 9)) > 12
    gy, gx = np.gradient(L)
    g = np.hypot(gx, gy)
    sb, sc = 100 * s[band].mean(), 100 * s[ctrl].mean()
    print(f'{name} | {sb:.2f} | {sc:.2f} | {sb / max(sc, 1e-9):.2f} | {g[band].mean():.2f} | {g[ctrl].mean():.2f} | {g[band].mean() / g[ctrl].mean():.2f}')
if len(names) >= 2:
    print(f'|{names[1]} - {names[0]}| mean: band {d[band].mean():.2f}, control {d[ctrl].mean():.2f}, ratio {d[band].mean() / max(d[ctrl].mean(), 1e-9):.2f}')
