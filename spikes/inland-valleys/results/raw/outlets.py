"""SPIKE-154 Q1/Q2: where do the alpine catchments of K5 drain to? K5 fixes every cell with B <= 0 as a sea outlet (`grid.outlets(&zb, 0.0)`). Classify the outlets as the true sea (components of B <= 0 that touch the window's edge or have 100,000+ regional cells) and
inland pockets (the rest: ocean pockets of the base inside the land), and tell for each valley-floor cell of the region which kind its flow path ends at, at what distance.
Usage: python -I outlets.py <tmp/s7-z0>   (reads alpine-wide/{base,final}.f32, after/alpine/{L,base}.f32)"""
import heapq, re, sys
import numpy as np
from scipy import ndimage as ndi
D = sys.argv[1]
txt = open(f"{D}/alpine-wide/window.txt").read()
W, H, ox, oy = (int(v) for v in re.search(r"L window (\d+) x (\d+) origin \((\d+), (\d+)\)", txt).groups())
R = 8
B = np.fromfile(f"{D}/alpine-wide/base.f32", dtype="<f4").reshape(H, W).astype(np.float64)
S0 = np.fromfile(f"{D}/alpine-wide/final.f32", dtype="<f4").reshape(H, W).astype(np.float64)
n = W // R
blk = lambda a: a[: n * R, : n * R].reshape(n, R, n, R).mean(axis=(1, 3))
b, s = blk(B), blk(S0)
DX = R * 0.101802   # km
# the base's ocean components at the regional grid
ocean = b <= 0
lab, nc = ndi.label(ocean, structure=np.ones((3, 3), bool))
sizes = np.bincount(lab.ravel(), minlength=nc + 1)
edge = set(np.unique(np.concatenate([lab[0], lab[-1], lab[:, 0], lab[:, -1]])).tolist()) - {0}
true_sea = {c for c in range(1, nc + 1) if c in edge or sizes[c] >= 100000}
print(f"regional grid {n} x {n} ({DX*1000:.0f} m cells); cells with B <= 0: {ocean.sum()} in {nc} components; true sea (edge-touching or >= 100,000 cells): {len(true_sea)} components, {sum(sizes[c] for c in true_sea)} cells; inland pockets: {nc - len(true_sea)} components, {sum(sizes[c] for c in range(1, nc+1) if c not in true_sea)} cells")
pk = sorted([(int(sizes[c]), c) for c in range(1, nc + 1) if c not in true_sea], reverse=True)
print("largest inland pockets (regional cells; min B m):", [(sz, round(float(b[lab == c].min()), 1)) for sz, c in pk[:10]])
# the region box in regional cells of the wide window: origin of the whole region (66816, 5376) L cells, 3072 L = 384 regional
rx0, ry0 = (66816 - ox) // R, (5376 - oy) // R
box = (slice(ry0, ry0 + 384), slice(rx0, rx0 + 384))
print("inland pocket cells inside the region box:", int(((lab[box] > 0) & ~np.isin(lab[box], list(true_sea))).sum()), "; true sea cells inside the box:", int(np.isin(lab[box], list(true_sea)).sum()))
# flood s0 (epsilon fill) from every B <= 0 cell and the window edge
filled = s.copy(); recv = -np.ones(n * n, dtype=np.int64); seen = np.zeros((n, n), bool); heap = []; root = -np.ones(n * n, dtype=np.int64)
for j in range(n):
    for i in range(n):
        if ocean[j, i] or i in (0, n - 1) or j in (0, n - 1):
            heapq.heappush(heap, (filled[j, i], j * n + i)); seen[j, i] = True; root[j * n + i] = j * n + i
nb = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)]
while heap:
    z, c = heapq.heappop(heap); i, j = c % n, c // n
    for di, dj in nb:
        a, bb = i + di, j + dj
        if 0 <= a < n and 0 <= bb < n and not seen[bb, a]:
            seen[bb, a] = True
            if filled[bb, a] < z + 1e-3: filled[bb, a] = z + 1e-3
            q = bb * n + a; recv[q] = c; root[q] = root[c]
            heapq.heappush(heap, (filled[bb, a], q))
rootc = np.where(root >= 0, lab.ravel()[np.maximum(root, 0)], 0)   # the ocean component of each cell's outlet (0 = the window edge, no ocean)
kind = np.zeros(n * n, dtype=np.int8)   # 1 true sea, 2 inland pocket, 3 window edge land
for c in range(n * n):
    r = rootc[c]
    kind[c] = 3 if r == 0 else (1 if r in true_sea else 2)
kind = kind.reshape(n, n)
land = b > 0
vf = land & (s < 50)
for name, m in [("all land of the region box", land), ("valley floors of the box (K5 surface s0 < 50 m)", vf), ("lake-bowl and floors at the floor (s0 < 2 m)", land & (s < 2))]:
    mm = np.zeros((n, n), bool); mm[box] = m[box]
    tot = mm.sum()
    print(f"{name}: {tot} regional cells drain to: true sea {100*(mm&(kind==1)).sum()/tot:.1f} %, inland ocean pockets {100*(mm&(kind==2)).sum()/tot:.1f} %, the window edge (land) {100*(mm&(kind==3)).sum()/tot:.1f} %")
# distance from the valley-floor cells to the pocket or sea they drain to (straight line, km), by kind
yy, xx = np.nonzero(vf & (np.arange(n)[:, None] >= ry0) & (np.arange(n)[:, None] < ry0 + 384) & (np.arange(n)[None, :] >= rx0) & (np.arange(n)[None, :] < rx0 + 384))
rr = root[yy * n + xx]; ry, rx = rr // n, rr % n
d = np.hypot(yy - ry, xx - rx) * DX
for k, nm in [(1, "true sea"), (2, "inland pocket"), (3, "window edge")]:
    m = kind[yy, xx] == k
    if m.sum():
        print(f"  valley floors draining to the {nm}: {m.sum()} cells; straight distance to their outlet p10/p50/p90 {np.percentile(d[m],10):.0f} / {np.percentile(d[m],50):.0f} / {np.percentile(d[m],90):.0f} km")
# the base's value at the pocket cells and around them: B <= 0 pockets, and the +1 m shelves around them
bp = np.isin(lab, [c for _, c in pk]); near = ndi.binary_dilation(bp, iterations=6) & ~bp
print("around the inland pockets (6 regional cells = 4.9 km ring): land cells", int(near.sum()), "; B in (0.9, 1.1] share", round(float(((B[:n*R:R,:n*R:R] > 0.9) & (B[:n*R:R,:n*R:R] <= 1.1))[near].mean()), 3), "; B <= 3 share", round(float((b[near] <= 3).mean()), 3), "; mean B", round(float(b[near].mean()), 1))

# cross-check: the straight distance to the nearest true-sea cell on this grid
seam = np.isin(lab, list(true_sea))
dist = ndi.distance_transform_edt(~seam) * DX
dvf = dist[yy, xx]
print("nearest true-sea cell of the valley floors (regional grid): p10/p50/p90", np.percentile(dvf, [10, 50, 90]).round(0), "km; share > 50 km", round(float((dvf > 50).mean()), 3))
dl = dist[box][land[box]]
print("nearest true-sea cell of all land cells of the box: p10/p50/p90", np.percentile(dl, [10, 50, 90]).round(0), "km")
