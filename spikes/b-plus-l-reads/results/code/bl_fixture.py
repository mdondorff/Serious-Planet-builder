"""S-Erosion-5 E1: the B + L background fixture of TEST-155's calibration of the gate's lattice reads (crates/cache/tests/support/bl-main-r1h-256.f32).
A 256 x 256 crop of main's B + L (final.f32 of `bl_dump r1h 1 14 8056,8675,760,1379 --margin 391`), at the S0 fixture's place: global L (65936, 8056) on face 1 (the dump's origin is (63744, 5376): window cell (2192, 2680)).
Little-endian f32 heights (m), row-major. Usage: python -I bl_fixture.py <dump dir> <out.f32>"""
import sys

import numpy as np

d, out = sys.argv[1], sys.argv[2]
text = open(f"{d}/window.txt").read()
w, h = [int(v) for v in text.split("L window")[1].split("origin")[0].replace("x", " ").split()]
ox, oy = [int(v) for v in text.split("origin (")[1].split(")")[0].split(",")]
z = np.fromfile(f"{d}/final.f32", dtype="<f4").reshape(h, w)
gx, gy = 65936, 8056
c = z[gy - oy : gy - oy + 256, gx - ox : gx - ox + 256]
assert c.shape == (256, 256) and c.min() > 0.0, (c.shape, c.min())
c.astype("<f4").tofile(out)
print(f"wrote {out}: 256 x 256 f32 at global ({gx}, {gy}), min {c.min():.1f} m, max {c.max():.1f} m")
