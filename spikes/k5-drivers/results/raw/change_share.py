"""SPIKE-153: per region, the share of the window's land cells whose B + L (the ground of the commit) or L alone differs by more than 20 m between K5 drivers off and on.
Usage: python -I change_share.py <tmp/s7-k5d>   (reads <dir>/{off,on}/win-<region>/{L.f32,base.f32,window.txt}, written by frame_map)"""
import re, sys
import numpy as np
D = sys.argv[1]
for region in ("alpine", "hills", "piedmont", "coast"):
    try:
        w = {}
        for m in ("off", "on"):
            txt = open(f"{D}/{m}/win-{region}/window.txt").read()
            wd, hd = [int(v) for v in re.search(r"size (\d+) x (\d+)", txt).groups()]
            f = lambda n: np.fromfile(f"{D}/{m}/win-{region}/{n}.f32", dtype="<f4").reshape(hd, wd).astype(np.float64)
            w[m] = (f("L"), f("base"))
    except FileNotFoundError as e:
        print(region, "missing", e); continue
    (l0, b0), (l1, b1) = w["off"], w["on"]
    z0, z1 = b0 + l0, b1 + l1
    ok = np.isfinite(z0) & np.isfinite(z1) & (z0 > 0) & (z1 > 0)
    dz, dl = np.abs(z1 - z0)[ok], np.abs(l1 - l0)[ok]
    print(f"{region}: {ok.sum()} land cells; |d(B+L)| > 20 m on {100*(dz>20).mean():.1f} % (p50 {np.median(dz):.1f} m, p95 {np.percentile(dz,95):.1f} m, max {dz.max():.0f} m); |dL| > 20 m on {100*(dl>20).mean():.1f} % (p50 {np.median(dl):.1f} m, p95 {np.percentile(dl,95):.1f} m); base differs by more than 0.01 m on {100*(np.abs(b1-b0)[ok]>0.01).mean():.1f} %")
