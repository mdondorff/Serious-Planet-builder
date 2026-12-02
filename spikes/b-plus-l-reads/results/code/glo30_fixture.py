"""S-Erosion-5 E1: the GLO-30 background fixture of TEST-155's calibration of the gate's lattice reads (crates/cache/tests/support/glo30-n40w078-256.f32).
A 256 x 256 crop of the Copernicus GLO-30 tile N40 W078 (Appalachian ridges and valleys, 10 km relief p50 449 m: real terrain at the L cell's scale, with no 814 m lattice), block-averaged to about 100 m
(3 x 3 samples at 30 m, as glo30_relief.py), little-endian f32 heights above the sea (m), row-major, rows from north to south. The crop's top-left block is the tile's block (row 400, column 400).
Usage: python -I glo30_fixture.py <out.f32> """
import sys

import numpy as np
import rasterio

PATH = "C:/DEV/SeriousPlanetData/dem/glo30-samples/Copernicus_DSM_COG_10_N40_00_W078_00_DEM.tif"
F, R0, C0, N = 3, 400, 400, 256

with rasterio.open(PATH) as src:
    z = src.read(1).astype(np.float64)
h, w = (z.shape[0] // F) * F, (z.shape[1] // F) * F
zb = z[:h, :w].reshape(h // F, F, w // F, F).mean(axis=(1, 3))
crop = zb[R0 : R0 + N, C0 : C0 + N]
assert crop.shape == (N, N) and crop.min() > 0.5, (crop.shape, crop.min())
crop.astype("<f4").tofile(sys.argv[1])
print(f"wrote {sys.argv[1]}: {N} x {N} f32, min {crop.min():.1f} m, max {crop.max():.1f} m, relief {crop.max() - crop.min():.1f} m")
