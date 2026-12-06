"""S-Erosion-8 valley-floor read (the owner's seabed-tint question), read only.
Usage: python -I valley_floors.py <tmp/s7-z0>
Reads (alpine, main's bench = E4 v2, drivers off): after/alpine/{L,base}.f32 (frame_map: the stored change L and B over the whole region, 3072 x 3072 cells of 101.8 m), wet.u8, bowl.u8, level.f32;
alpine-s0/{s0,base}.f32 (bl_dump --margin 200 --s0 --base --no-k7, the region window: s0 = B + K5's regional change); alpine-wide/base.f32 when present (B over the region and 300 regional cells round it, for the distance to the sea).
z = B + L (the final ground); d5 = s0 - B (K5's change); d7 = z - s0 (K7's change, with the stored rounding of 0.25 m).
"""
import sys, os, re
import numpy as np
from scipy import ndimage as ndi

D = sys.argv[1]
N = 3072
DX = 0.1018020  # km
f32 = lambda p, n=N: np.fromfile(p, dtype="<f4").reshape(n, n).astype(np.float64)
u8 = lambda p: np.fromfile(p, dtype=np.uint8).reshape(N, N) > 0
B = f32(f"{D}/after/alpine/base.f32"); L = f32(f"{D}/after/alpine/L.f32")
B2 = f32(f"{D}/alpine-s0/base.f32"); S0 = f32(f"{D}/alpine-s0/s0.f32")
print(f"B of frame_map equals B of bl_dump: max |dB| {np.nanmax(np.abs(B - B2)):.4f} m")
wet, bowl = u8(f"{D}/after/alpine/wet.u8"), u8(f"{D}/after/alpine/bowl.u8")
level = f32(f"{D}/after/alpine/level.f32")
z = B + L
d5, d7 = S0 - B, z - S0
land = B > 0
print(f"region {N} x {N} cells; land (B > 0) {land.sum()} ({100*land.mean():.1f} %); z min {z.min():.2f}, B min {B.min():.2f}; d5 min {d5.min():.1f} p1 {np.percentile(d5,1):.2f}; d7 min {d7.min():.1f} max {d7.max():.1f}")

# ---- the valley floors: land cells with z < 50 m
vf = land & (z < 50)
print(f"\n## valley floors: land cells (B > 0) with z < 50 m: {vf.sum()} cells ({vf.sum()*DX*DX:.0f} km2), {100*vf.sum()/land.sum():.2f} % of the land")
bins_z = [(-1e9, 0.25, "z <= 0.25 m (at the floor)"), (0.25, 5, "0.25 - 5 m"), (5, 20, "5 - 20 m"), (20, 50, "20 - 50 m")]
bins_b = [(-1e9, 0, "B <= 0"), (0, 1.2, "B 0 - 1.2"), (1.2, 5, "B 1.2 - 5"), (5, 20, "B 5 - 20"), (20, 50, "B 20 - 50"), (50, 1e9, "B > 50")]
print("| z of the final ground | cells | mean B | B 0-1.2 | B 1.2-5 | B 5-20 | B 20-50 | B > 50 | mean d5 (K5) | mean d7 (K7) | d5 < -1 m | d7 < -1 m |")
print("|---|---|---|---|---|---|---|---|---|---|---|---|")
for lo, hi, name in bins_z:
    m = vf & (z > lo) & (z <= hi) if lo > -1e8 else vf & (z <= hi)
    n = m.sum()
    if n == 0:
        print(f"| {name} | 0 |"); continue
    bb = [100 * (m & (B > a) & (B <= b)).sum() / n for a, b, _ in bins_b[1:]]
    print(f"| {name} | {n} | {B[m].mean():.1f} | " + " | ".join(f"{x:.0f} %" for x in bb) + f" | {d5[m].mean():.2f} | {d7[m].mean():.2f} | {100*(d5[m] < -1).mean():.0f} % | {100*(d7[m] < -1).mean():.0f} % |")
# the cells with B <= 0 (the base itself under the sea) are not land: reported
bz = (B <= 0)
print(f"\ncells with B <= 0 in the region (the base under the sea level): {bz.sum()}; of them z > 0: {(bz & (z > 0)).sum()}")

# ---- B histogram of the low ground
print("\n## where the base sits: B over the cells whose final ground z is under 50 m (land and not)")
lowz = z < 50
edges = [-1e9, -20, -5, 0, 0.5, 1.5, 3, 5, 10, 20, 50, 100, 1e9]
for a, b in zip(edges[:-1], edges[1:]):
    n = (lowz & (B > a) & (B <= b)).sum()
    print(f"  B in ({a:g}, {b:g}]: {n}")

# ---- the lakes: components of the bowl mask
lab, nl = ndi.label(bowl, structure=np.ones((3, 3), bool))
rows = []
for i in range(1, nl + 1):
    m = lab == i
    a = m.sum()
    lv = level[m]
    lv = lv[np.isfinite(lv)]
    if a < 20 or lv.size == 0:
        continue
    rows.append((i, a, float(np.median(lv)), float(wet[m].mean()), B[m], z[m], d5[m], d7[m], m))
rows.sort(key=lambda r: -r[1])
print(f"\n## lakes (components of the bowl mask of 20 cells or more): {len(rows)} of {nl}")
print("| # | cells | level m | wet share | B min / p5 / mean | z min / mean | mean d5 | mean d7 | cells z <= 0.25 | cells B < 1.5 |")
print("|---|---|---|---|---|---|---|---|---|---|")
for k, (i, a, lv, wt, b, zz, a5, a7, m) in enumerate(rows[:40]):
    print(f"| {k+1} | {a} | {lv:.2f} | {wt:.2f} | {b.min():.1f} / {np.percentile(b,5):.1f} / {b.mean():.1f} | {zz.min():.2f} / {zz.mean():.1f} | {a5.mean():.2f} | {a7.mean():.2f} | {(zz <= 0.25).sum()} | {(b < 1.5).sum()} |")
tot = np.zeros(1)
allb = np.concatenate([r[4] for r in rows]) if rows else np.zeros(0)
print(f"all lake bowls: {sum(r[1] for r in rows)} cells; B < 1.5 on {(allb < 1.5).sum()}, B < 5 on {(allb < 5).sum()}, B < 20 on {(allb < 20).sum()}, mean B {allb.mean():.1f}")

# ---- flat low plateaus in the base: do they recur?
print("\n## flat low plateaus of the base (C1): connected patches of B in [0.9, 1.1] m, and of B in (0, 3] m")
for lo, hi in [(0.9, 1.1), (0.0, 3.0)]:
    m = (B > lo) & (B <= hi)
    lb, n = ndi.label(m, structure=np.ones((3, 3), bool))
    sizes = np.bincount(lb.ravel())[1:] if n else np.zeros(0, int)
    big = np.sort(sizes)[::-1][:8]
    print(f"  B in ({lo}, {hi}]: {m.sum()} cells in {n} patches; patches of 100+ cells: {(sizes >= 100).sum()} (largest {', '.join(str(int(x)) for x in big)})")
# flat = local range of B in a 9 x 9 window under 0.1 m
rng = ndi.maximum_filter(B, 9) - ndi.minimum_filter(B, 9)
flat = (rng < 0.1) & (B > 0) & (B < 20)
lb, n = ndi.label(flat, structure=np.ones((3, 3), bool))
sizes = np.bincount(lb.ravel())[1:] if n else np.zeros(0, int)
print(f"  flat ground (9 x 9 range under 0.1 m) with 0 < B < 20 m: {flat.sum()} cells in {n} patches, 500+ cells: {(sizes >= 500).sum()}; their B: median {np.median(B[flat]) if flat.any() else float('nan'):.2f}")
for name in ("hills", "piedmont", "coast"):
    p = f"{D}/after/{name}/base.f32"
    if not os.path.exists(p):
        continue
    Bx = f32(p)
    m = (Bx > 0.9) & (Bx <= 1.1)
    lb, n = ndi.label(m, structure=np.ones((3, 3), bool))
    sizes = np.bincount(lb.ravel())[1:] if n else np.zeros(0, int)
    print(f"  {name}: B in (0.9, 1.1]: {m.sum()} cells in {n} patches, patches of 100+ cells {(sizes >= 100).sum()}; B in (0, 3]: {((Bx > 0) & (Bx <= 3)).sum()} cells")

# ---- distance to the sea
wide = f"{D}/alpine-wide/base.f32"
if os.path.exists(wide):
    txt = open(f"{D}/alpine-wide/window.txt").read()
    m = re.search(r"L window (\d+) x (\d+) origin \((\d+), (\d+)\)", txt)
    W, H, ox, oy = (int(v) for v in m.groups())
    Bw = np.fromfile(wide, dtype="<f4").reshape(H, W).astype(np.float64)
    sea0 = Bw <= 0
    lb, n = ndi.label(sea0, structure=np.ones((3, 3), bool))
    sizes = np.bincount(lb.ravel())[1:]
    edge = np.unique(np.concatenate([lb[0], lb[-1], lb[:, 0], lb[:, -1]]))
    big = [i + 1 for i, s in enumerate(sizes) if s >= 100000 or (i + 1) in edge]
    sea = np.isin(lb, big) & sea0
    print(f"\n## distance to the sea over the wide window {W} x {H} (origin {ox}, {oy}): B <= 0 cells {sea0.sum()}, sea (components touching the edge or of 100,000+ cells) {sea.sum()}")
    dist = ndi.distance_transform_edt(~sea) * DX
    x0, y0 = 66816 - ox, 5376 - oy
    dr = dist[y0:y0 + N, x0:x0 + N]
    print(f"  region cells: nearest sea min {dr.min():.1f} km, median {np.median(dr):.1f}, max {dr.max():.1f}")
    def hist(m, label):
        d = dr[m]
        if d.size == 0:
            print(f"  {label}: none"); return
        c = [(d < 5).sum(), ((d >= 5) & (d < 20)).sum(), ((d >= 20) & (d < 50)).sum(), (d >= 50).sum()]
        print(f"  {label}: {d.size} cells: < 5 km {c[0]} ({100*c[0]/d.size:.0f} %), 5-20 km {c[1]} ({100*c[1]/d.size:.0f} %), 20-50 km {c[2]} ({100*c[2]/d.size:.0f} %), > 50 km {c[3]} ({100*c[3]/d.size:.0f} %)")
    hist(land, "all land of the region")
    hist(vf, "valley floors (land, z < 50 m)")
    hist(vf & (z <= 0.25), "  of them at the floor (z <= 0.25 m)")
    hist(vf & (z > 0.25) & (z <= 5), "  of them 0.25 - 5 m")
    hist(vf & (z > 5), "  of them 5 - 50 m")
    hist(bowl, "lake bowls")
    print("  per lake (largest 15): nearest sea of the lake's lowest cell")
    for k, (i, a, lv, wt, b, zz, a5, a7, m) in enumerate(rows[:15]):
        print(f"    lake {k+1} (level {lv:.2f} m, {a} cells): {dr[m].min():.1f} km")
else:
    print("\n(the wide base window for the distance to the sea is not there yet)")
