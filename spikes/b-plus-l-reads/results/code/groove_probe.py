"""S-Erosion-5 E1: how sharp are the one-cell grooves of B + L against real terrain? For every cell the best of the four grid directions d (the step is 1 cell, or sqrt(2) cells on the diagonals):
  g1 = (z(c + d) + z(c - d)) / 2 - z(c)       the floor's rise over one step either side
  g2 = (z(c + 2d) + z(c - 2d)) / 2 - z(c)     over two steps
  S  = 2 g1 - g2                                the floor's sharpness: 0 for a V (linear walls), negative for a rounded floor, positive for a groove narrower than the walls' kink
The direction is the one with the largest g1. Reported over the cells where g1 exceeds 3 m (a floor line), percentiles of S, on a B + L dump crop and on a GLO-30 crop (real terrain at 100 m).
Usage: python -I groove_probe.py <dump dir with final.f32 and window.txt> <crop x0,y0,size> <glo30 fixture f32>"""
import sys

import numpy as np


def sharp(z):
    best_g1 = np.full(z.shape, -1e9)
    best_s = np.zeros(z.shape)
    for dy, dx in ((0, 1), (1, 0), (1, 1), (1, -1)):
        p1 = np.roll(z, (-dy, -dx), (0, 1)) + np.roll(z, (dy, dx), (0, 1))
        p2 = np.roll(z, (-2 * dy, -2 * dx), (0, 1)) + np.roll(z, (2 * dy, 2 * dx), (0, 1))
        g1 = p1 / 2.0 - z
        g2 = p2 / 2.0 - z
        s = 2.0 * g1 - g2
        better = g1 > best_g1
        best_g1 = np.where(better, g1, best_g1)
        best_s = np.where(better, s, best_s)
    return best_g1[2:-2, 2:-2], best_s[2:-2, 2:-2]


def report(name, z):
    g1, s = sharp(z)
    m = g1 > 3.0
    v = s[m]
    pc = np.percentile(v, [1, 10, 50, 90, 99, 99.9])
    print(f"{name}: {m.sum()} floor cells of {m.size}; S percentiles 1/10/50/90/99/99.9 = " + " / ".join(f"{x:.2f}" for x in pc) + f" m; g1 p50 {np.percentile(g1[m], 50):.2f} p99 {np.percentile(g1[m], 99):.2f} m")


d = sys.argv[1]
x0, y0, n = [int(v) for v in sys.argv[2].split(",")]
text = open(f"{d}/window.txt").read()
w, h = [int(v) for v in text.split("L window")[1].split("origin")[0].replace("x", " ").split()]
z = np.fromfile(f"{d}/final.f32", dtype="<f4").reshape(h, w).astype(np.float64)[y0 : y0 + n, x0 : x0 + n]
report(f"B + L {d.split('/')[-1]} crop ({x0}, {y0}) {n}", z)
g = np.fromfile(sys.argv[3], dtype="<f4").reshape(256, 256).astype(np.float64)
report("GLO-30 N40 W078 256", g)
