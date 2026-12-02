"""S-Erosion-5 E1: the 10 km (and 2 km, 1 km) relief of the GLO-30 samples (SeriousPlanetData/dem/glo30-samples), the outside reference of the gate's relief reads.
Each tile (1 degree, about 30 m) is block-averaged to about 100 m (the L cell's scale; SPIKE-140's mtn167.py rule), the central 100 km square is read, and the relief is the range (max - min) in a square of
10 km, 2 km or 1 km round every land cell (a height above 0.5 m), sampled every 7th land cell in row-major order as the gate's reads do; p50 and p95 by linear interpolation, in floats.
Usage: python -I glo30_relief.py <out.txt>   (reads every .tif of the samples folder, and the unpacked tile folders' .tif)"""
import glob
import os
import sys

import numpy as np
import rasterio
from scipy.ndimage import maximum_filter, minimum_filter

DEM = "C:/DEV/SeriousPlanetData/dem/glo30-samples/"
DX = 100.0
SIDE = 1000
SCALES_KM = (10.0, 2.0, 1.0)


def tile_paths():
    tifs = sorted(glob.glob(DEM + "*.tif")) + sorted(glob.glob(DEM + "*/*.tif")) + sorted(glob.glob(DEM + "*/*/*.tif"))
    seen, out = set(), []
    for p in tifs:
        name = os.path.basename(p)
        if name.startswith("Copernicus_DSM_COG_10_") and name.endswith("_DEM.tif") and name not in seen:
            seen.add(name)
            out.append(p)
    return out


def tile_lat(name):
    # Copernicus_DSM_COG_10_N47_00_E011_00_DEM.tif: the south-west corner; the tile's centre is half a degree north
    ns, deg = name.split("_")[4][0], int(name.split("_")[4][1:])
    return (deg + 0.5) * (1 if ns == "N" else -1)


def square(path):
    lat = tile_lat(os.path.basename(path))
    with rasterio.open(path) as src:
        z = src.read(1).astype(np.float64)
    ny, nx = z.shape
    dy = 111320.0 / ny
    dx = 111320.0 * np.cos(np.radians(lat)) / nx
    fy, fx = max(1, int(round(DX / dy))), max(1, int(round(DX / dx)))
    h, w = (ny // fy) * fy, (nx // fx) * fx
    zb = z[:h, :w].reshape(h // fy, fy, w // fx, fx).mean(axis=(1, 3))
    cell = (dx * fx + dy * fy) / 2.0
    n = min(zb.shape[0], zb.shape[1], SIDE)
    r0, c0 = (zb.shape[0] - n) // 2, (zb.shape[1] - n) // 2
    return zb[r0 : r0 + n, c0 : c0 + n], cell


def relief(z, k):
    return maximum_filter(z, size=k) - minimum_filter(z, size=k)


def main():
    out = open(sys.argv[1], "w")
    out.write("tile | cell m | land % | " + " | ".join(f"{int(s) if s >= 1 else s} km p50 / p95 (m)" for s in SCALES_KM) + "\n")
    for path in tile_paths():
        name = os.path.basename(path).replace("Copernicus_DSM_COG_10_", "").replace("_DEM.tif", "")
        z, cell = square(path)
        land = z > 0.5
        if land.sum() < 1000:
            out.write(f"{name} | {cell:.1f} | {100 * land.mean():.1f} | no land\n")
            continue
        cols = []
        for km in SCALES_KM:
            k = max(3, int(round(km * 1000.0 / cell)))
            v = np.sort(relief(z, k)[land][::7])
            cols.append(f"{np.percentile(v, 50):.2f} / {np.percentile(v, 95):.2f}")
        out.write(f"{name} | {cell:.1f} | {100 * land.mean():.1f} | " + " | ".join(cols) + "\n")
        out.flush()
    out.close()


if __name__ == "__main__":
    main()
