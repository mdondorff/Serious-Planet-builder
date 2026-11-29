"""E2 round 3: the peak crop of a window, main / C1 / C2 side by side (hillshade of S0, 10 degree sun from azimuth 315, one L cell a pixel, the crop's 128 cells inside the stored box).
Usage: python -I crops3.py <window> <out.png> ; reads tmp/explorer-e2/{main,c1,c2}-<window>/crops/peak."""
import sys
import numpy as np
from PIL import Image

w, out = sys.argv[1], sys.argv[2]
T = "C:/DEV/SeriousPlanetData/tmp/explorer-e2"
panels = []
for lab in ["main", "c1", "c2"]:
    d = f"{T}/{lab}-{w}/crops/peak"
    win = open(f"{d}/chain.txt").read().split("window")[1].split("\n")[0].split()
    bw, bh = int(win[2]), int(win[3])
    z = np.fromfile(f"{d}/s0.f32", dtype="<f4").reshape(bh, bw).astype(np.float64)
    crops = open(f"{T}/{lab}-{w}/crops/crops.txt").read().split("\n")
    line = [l for l in crops if l.startswith("crop peak")][0].split()
    x, y, s, bx, by = int(line[2]), int(line[3]), int(line[4]), int(line[5]), int(line[6])
    gy, gx = np.gradient(z, 101.8)
    sl = np.hypot(gx, gy)
    asp = np.arctan2(gy, -gx)
    zen = np.radians(80)
    azr = np.radians(360 - 315 + 90)
    hs = np.clip(np.cos(zen) * np.cos(np.arctan(sl)) + np.sin(zen) * np.sin(np.arctan(sl)) * np.cos(azr - asp), 0, 1)
    c = hs[y - by:y - by + s, x - bx:x - bx + s]
    print(lab, w, "crop", (x, y, s), "relief in crop %.0f m" % np.ptp(z[y - by:y - by + s, x - bx:x - bx + s]))
    panels.append(np.repeat((40 + 200 * c)[:, :, None], 3, axis=2).astype(np.uint8))
img = np.concatenate(panels, axis=1)
Image.fromarray(img).resize((img.shape[1] * 3, img.shape[0] * 3), Image.NEAREST).save(out)
print("written", out, "left to right: main, C1, C2")
