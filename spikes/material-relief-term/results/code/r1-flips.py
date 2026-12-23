# SPIKE-169 flip metric on the surface-material view (REND-080 mode 14: one flat colour per dominant material, no lighting, no texture):
#  - isolated share: pixels whose material differs from the 9 x 9 window's most common material while that material holds >= 75 % of the window
#    (a minority speck inside a uniform patch: a single-facet flip at the pose's scale);
#  - minority components: connected regions of a class smaller than 64 px, per Mpx of ground (small flipped islands);
# Classes by hue: green (grass, forest) against grey/brown (rock, scree, soil, snow); sky excluded.
#  - the speck metric of SPIKE-167 (share of |L - box9(L)| > 12) on the same image, for comparison.
# usage: r1-flips.py <img>[@x0,x1,y0,y1]...   (the bottom 12 % holds the note text and is cut unless a region is given)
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


print('image | region | isolated flips % of ground | small islands (<64 px) /Mpx ground | speck % | classes')
for spec in sys.argv[1:]:
    path, reg = spec.split('@') if '@' in spec else (spec, None)
    a = np.asarray(Image.open(path).convert('RGB')).astype(np.int64)
    x0, x1, y0, y1 = map(int, reg.split(',')) if reg else (0, a.shape[1], 0, int(a.shape[0] * 0.88))
    a = a[y0:y1, x0:x1]
    # Classes by hue (the view's flat colours under the aerial haze): 0 green (grass, forest), 1 grey/brown (rock, scree, soil, snow), 2 sky (excluded).
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    inv = np.where(g - np.maximum(r, b) > 12, 0, 1)
    inv = np.where((b > g + 10) & (b > r + 20), 2, inv)
    ground = inv != 2
    top = [0, 1]
    best = np.zeros(inv.shape)
    bestlab = np.full(inv.shape, -1)
    for t in top:
        s_ = box((inv == t).astype(np.float64), 9)
        m = s_ > best
        best[m] = s_[m]
        bestlab[m] = t
    iso = (best >= 0.75) & (inv != bestlab) & ground
    islands = 0
    for t in top:
        lab, n = ndimage.label(inv == t)
        sizes = np.bincount(lab.ravel())[1:]
        islands += int((sizes < 64).sum())
    key = inv
    vals = np.array([0, 1])
    counts = np.array([(inv == 0).sum(), (inv == 1).sum()])
    L = 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]
    speck = 100 * (np.abs(L - box(L, 9)) > 12).mean()
    shares = f'green {100 * counts[0] / max(ground.sum(), 1):.1f}, grey {100 * counts[1] / max(ground.sum(), 1):.1f} (of ground)'
    name = '/'.join(path.replace('\\', '/').split('/')[-2:])
    print(f'{name} | {x0}..{x1},{y0}..{y1} | {100 * iso.sum() / max(ground.sum(), 1):.3f} | {islands / (ground.sum() / 1e6):.0f} | {speck:.2f} | {shares}')
