"""Project the bowl and wet outlines of a frame_map window into the owner's frame (pinhole, fov 60 deg vertical, the path file's last pose).
Usage: python -I overlay55698.py"""
import re
import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from PIL import Image
D = "C:/DEV/SeriousPlanetData/tmp/s7-e4/f1675/after-w3"
img = np.asarray(Image.open("C:/DEV/Serious-Planet-Builder/target/review/frame-55698-clean.png").convert("RGB"))
H, W = img.shape[:2]
txt = open(f"{D}/window.txt").read()
w, h = [int(v) for v in re.search(r"size (\d+) x (\d+)", txt).groups()]
ox, oy = [int(v) for v in re.search(r"origin \((\d+), (\d+)\)", txt).groups()]
cx, cy = [int(v) for v in re.search(r"centre cell \((\d+), (\d+)\)", txt).groups()]
f = lambda n: np.fromfile(f"{D}/{n}.f32", dtype="<f4").reshape(h, w).astype(np.float64)
u8 = lambda n: np.fromfile(f"{D}/{n}.u8", dtype="u1").reshape(h, w).astype(bool)
z = f("base") + f("L"); wet, bowl = u8("wet"), u8("bowl")
ei, ni, nj = 81.046, 15.503, 100.620
ax, ay = cx - ox, cy - oy
yy, xx = np.mgrid[0:h, 0:w]
east = (xx - ax) * ei
north = (xx - ax) * ni + (yy - ay) * nj
up = z - z[ay, ax] - 258.4
hd, pt = np.radians(69.79), np.radians(39.34)
fwd = np.array([np.sin(hd) * np.cos(pt), np.cos(hd) * np.cos(pt), -np.sin(pt)])
right = np.array([np.cos(hd), -np.sin(hd), 0.0])
upv = np.cross(right, fwd)
dv = np.stack([east, north, up], -1)
df = dv @ fwd
F = (H / 2) / np.tan(np.radians(30))
px = W / 2 + F * (dv @ right) / df
py = H / 2 - F * (dv @ upv) / df
ok = (df > 1) & (px >= 0) & (px < W) & (py >= 0) & (py < H)
def outline(m):
    return m & ~(np.roll(m, 1, 0) & np.roll(m, -1, 0) & np.roll(m, 1, 1) & np.roll(m, -1, 1))
fig, ax_ = plt.subplots(figsize=(16, 9))
ax_.imshow(img)
for m, c, name in ((outline(bowl), "cyan", "bowl outline (H1 zone + floored shore)"), (outline(wet), "red", "wet outline")):
    s = m & ok
    ax_.scatter(px[s], py[s], s=1.5, c=c, label=f"{name}: {s.sum()} cells in view")
ax_.legend(loc="lower left", markerscale=6); ax_.set_xlim(0, W); ax_.set_ylim(H, 0)
fig.tight_layout(); fig.savefig("C:/DEV/SeriousPlanetData/lanes/digest/look-S-Erosion-7-E4/frame-1675/f55698-outline-overlay.png", dpi=100)
