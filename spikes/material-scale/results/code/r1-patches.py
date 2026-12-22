# SPIKE-167 patch-size reading: green (vegetated) against grey/brown (rock, scree, bare) pixels, by hue; connected patches of each class.
# usage: r1-patches.py <img>[@x0,x1,y0,y1]...  Reading, not a gate: the class split is a hue proxy for the drawn material.
import sys
import numpy as np
from PIL import Image
from scipy import ndimage


def box(L, k):
    pad = k // 2
    P = np.pad(L, pad, mode='edge')
    c = np.pad(P.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    h, w = L.shape
    return (c[k:k + h, k:k + w] - c[:h, k:k + w] - c[k:k + h, :w] + c[:h, :w]) / (k * k)


print('image | region | speck % | green % | green patches /Mpx | green median px | grey patches /Mpx | grey median px')
for spec in sys.argv[1:]:
    path, reg = spec.split('@') if '@' in spec else (spec, None)
    a = np.asarray(Image.open(path).convert('RGB')).astype(np.float64)
    x0, x1, y0, y1 = map(int, reg.split(',')) if reg else (0, a.shape[1], 0, int(a.shape[0] * 0.88))
    a = a[y0:y1, x0:x1]
    L = 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]
    speck = 100 * (np.abs(L - box(L, 9)) > 12).mean()
    # The hue on a 5 px mean, so texture grain does not split a patch.
    m = [box(a[..., i], 5) for i in range(3)]
    green = (m[1] - np.maximum(m[0], m[2])) > 8
    mpx = green.size / 1e6
    out = []
    for cls in (green, ~green):
        lab, n = ndimage.label(cls)
        sizes = np.bincount(lab.ravel())[1:]
        sizes = sizes[sizes >= 16]
        out += [len(sizes) / mpx, float(np.median(sizes)) if len(sizes) else 0.0]
    name = '/'.join(path.replace('\\', '/').split('/')[-2:])
    print(f'{name} | {x0}..{x1},{y0}..{y1} | {speck:.2f} | {100 * green.mean():.1f} | {out[0]:.0f} | {out[1]:.0f} | {out[2]:.0f} | {out[3]:.0f}')
