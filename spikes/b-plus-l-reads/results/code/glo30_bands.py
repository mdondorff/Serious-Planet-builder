"""S-Erosion-5 E1: the rib bands of the GLO-30 samples, the outside reference of the fine band read (planet_cache::window_reads::band_rms, the same method in numpy).
Each tile is block-averaged to about 100 m (glo30_relief.py), the central 1000 x 1000 square is cut into 3 x 3 crops of 256 x 256 (a 100 m grid), and per crop the RMS (m) of the wavelengths 2.5-6.5, 6.5-11 and 11-30 cells
comes from the Hann-windowed (product of two 1D Hann windows, mean square (3/8)^2) 2D power spectrum with the crop's mean removed; Parseval: RMS^2 = band power / (n^4 (3/8)^2).
Reported per tile: the median and the maximum over the 9 crops that lie wholly on land. `--check <f32>` prints the three bands of one 256 x 256 crop (to compare with window_read on the same grid).
Usage: python -I glo30_bands.py <out.txt> | python -I glo30_bands.py --check <crop.f32>"""
import sys

import numpy as np

import os  # noqa: E402

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import glo30_relief as g  # noqa: E402  (its main() is guarded below)

N = 256
BANDS = [(2.5, 6.5), (6.5, 11.0), (11.0, 30.0)]


def band_rms(z, lo, hi):
    n = z.shape[0]
    hann = 0.5 - 0.5 * np.cos(2.0 * np.pi * (np.arange(n) + 0.5) / n)
    w = np.outer(hann, hann)
    f = np.fft.fft2((z - z.mean()) * w)
    p = f.real**2 + f.imag**2
    ky = np.fft.fftfreq(n) * n
    kx = np.fft.fftfreq(n) * n
    k = np.hypot(*np.meshgrid(kx, ky))
    with np.errstate(divide="ignore"):
        lam = np.where(k > 0, n / np.where(k > 0, k, 1), np.inf)
    sel = (lam >= lo) & (lam < hi)
    return float(np.sqrt(p[sel].sum() / (n**4 * 0.375 * 0.375)))


if __name__ == "__main__":
    if sys.argv[1] == "--check":
        z = np.fromfile(sys.argv[2], dtype="<f4").reshape(N, N).astype(np.float64)
        print("bands " + " ".join(f"{band_rms(z, lo, hi):.3f}" for lo, hi in BANDS))
        sys.exit(0)
    out = open(sys.argv[1], "w")
    out.write("tile | cell m | crops on land | fine 250-660 m median / max (m) | mid 660-1120 m | coarse 1.1-3 km\n")
    for path in g.tile_paths():
        name = path.split("/")[-1].replace("Copernicus_DSM_COG_10_", "").replace("_DEM.tif", "")
        z, cell = g.square(path)
        vals = [[], [], []]
        for r in range(3):
            for c in range(3):
                crop = z[r * N : (r + 1) * N, c * N : (c + 1) * N]
                if crop.shape != (N, N) or (crop <= 0.5).any():
                    continue
                for i, (lo, hi) in enumerate(BANDS):
                    vals[i].append(band_rms(crop, lo, hi))
        if not vals[0]:
            out.write(f"{name} | {cell:.1f} | 0\n")
            continue
        out.write(f"{name} | {cell:.1f} | {len(vals[0])} | " + " | ".join(f"{np.median(v):.3f} / {max(v):.3f}" for v in vals) + "\n")
        out.flush()
    out.close()
