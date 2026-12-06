"""SPIKE-154 Q1: the main stem from the sea to alpine lake 1: B, K5's surface s0 and the carve law's steady-state slope S = (U/K) / sqrt(A) (the implicit step of carve.rs: z - z_rec = (U/K) dist / sqrt(A) at its fixed point).
Usage: python -I stem_profile.py <tmp/s7-z0>
Reads alpine-wide/{base,final}.f32 (bl_dump --margin 120 --base --no-k7: final = s0 = B + K5's regional change), the whole-region lake masks after/alpine/{bowl.u8,level.f32}."""
import heapq, re, sys
import numpy as np
D = sys.argv[1]
txt = open(f"{D}/alpine-wide/window.txt").read()
W, H, ox, oy = (int(v) for v in re.search(r"L window (\d+) x (\d+) origin \((\d+), (\d+)\)", txt).groups())
B = np.fromfile(f"{D}/alpine-wide/base.f32", dtype="<f4").reshape(H, W).astype(np.float64)
S0 = np.fromfile(f"{D}/alpine-wide/final.f32", dtype="<f4").reshape(H, W).astype(np.float64)
R = 8   # L cells per regional (K5) cell
n = W // R
def block(a):
    return a[: n * R, : n * R].reshape(n, R, n, R).mean(axis=(1, 3))
b, s = block(B), block(S0)
print(f"wide window {W} x {H} L cells; regional grid {n} x {n} cells of {R*101.802:.0f} m; B {b.min():.1f}..{b.max():.1f}; s0 {s.min():.1f}..{s.max():.1f}")
DX = R * 101.802            # m
# priority flood (epsilon fill) of s0 toward the sea (b <= 0 cells and the window edge)
sea = b <= 0
filled = s.copy(); recv = -np.ones(n * n, dtype=np.int64)
flat = lambda i, j: j * n + i
heap = []; seen = np.zeros((n, n), bool)
for j in range(n):
    for i in range(n):
        if sea[j, i] or i in (0, n - 1) or j in (0, n - 1):
            heapq.heappush(heap, (filled[j, i], flat(i, j))); seen[j, i] = True
nb = [(-1, 0, 1.0), (1, 0, 1.0), (0, -1, 1.0), (0, 1, 1.0), (-1, -1, 2**0.5), (1, -1, 2**0.5), (-1, 1, 2**0.5), (1, 1, 2**0.5)]
order = []
while heap:
    z, c = heapq.heappop(heap); order.append(c); i, j = c % n, c // n
    for di, dj, _ in nb:
        a, bb = i + di, j + dj
        if 0 <= a < n and 0 <= bb < n and not seen[bb, a]:
            seen[bb, a] = True
            if filled[bb, a] < z + 1e-3: filled[bb, a] = z + 1e-3
            recv[flat(a, bb)] = c
            heapq.heappush(heap, (filled[bb, a], flat(a, bb)))
area = np.ones(n * n)
for c in reversed(order):
    r = recv[c]
    if r >= 0: area[r] += area[c]
area_m2 = area * DX * DX
# lake 1: the bowl component with the most cells (whole-region arrays, origin (66816, 5376) L cells)
from scipy import ndimage as ndi
N = 3072
bowl = np.fromfile(f"{D}/after/alpine/bowl.u8", dtype=np.uint8).reshape(N, N) > 0
lab, nl = ndi.label(bowl, structure=np.ones((3, 3), bool))
sizes = np.bincount(lab.ravel())[1:]
order_l = np.argsort(sizes)[::-1]
Z = np.fromfile(f"{D}/after/alpine/L.f32", dtype="<f4").reshape(N, N).astype(np.float64) + np.fromfile(f"{D}/after/alpine/base.f32", dtype="<f4").reshape(N, N).astype(np.float64)
def regional_of_region_cell(x, y):   # whole-region L cell -> regional cell of the wide window
    return (66816 + x - ox) // R, (5376 + y - oy) // R
print("lakes (bowl components) by size:", [int(sizes[k]) for k in order_l[:5]])
out = []
for rank in range(4):
    k = order_l[rank] + 1
    m = lab == k
    yy, xx = np.nonzero(m & (Z == Z[m].min()))
    ci, cj = regional_of_region_cell(int(xx[0]), int(yy[0]))
    c = flat(int(ci), int(cj)); path = [c]
    while recv[path[-1]] >= 0 and len(path) < 20000:
        path.append(int(recv[path[-1]]))
        if sea[path[-1] // n, path[-1] % n]: break
    idx = np.array(path); pj, pi = idx // n, idx % n
    dist = np.concatenate([[0], np.cumsum(np.hypot(np.diff(pi), np.diff(pj)) * DX)]) / 1000.0
    out.append((rank + 1, int(sizes[k - 1]), path, dist))
    print(f"\nlake {rank+1} ({sizes[k-1]} bowl cells): lowest cell at regional ({ci}, {cj}); stem to the sea or the window edge: {len(path)} cells, {dist[-1]:.0f} km; ends at B {b[pj[-1], pi[-1]]:.1f} m, s0 {s[pj[-1], pi[-1]]:.1f} m")
    if len(path) < 5: continue
    bz, sz, fz, az = b[pj, pi], s[pj, pi], filled[pj, pi], area_m2[idx]
    # sample every ~10 km from the sea end (reverse the path: sea first)
    print("  km from the sea | B m | s0 m | filled s0 m | drained area km2 | measured slope of s0 (m/km, over 10 km) | law S = 24/sqrt(A) (m/km) | law 20/sqrt(A)")
    L = dist[-1]
    for km in np.arange(0, L, 10.0):
        t = L - km    # position along the path from the lake
        a = int(np.argmin(np.abs(dist - t)))
        a0 = int(np.argmin(np.abs(dist - (t + 5)))); a1 = int(np.argmin(np.abs(dist - (t - 5))))
        if a1 == a0: continue
        sl = (sz[a0] - sz[a1]) / max(abs(dist[a0] - dist[a1]), 1e-9) if False else (sz[a0] - sz[a1]) / abs(dist[a0] - dist[a1])
        law = 24.0 / np.sqrt(az[a]) * 1000.0
        print(f"  {km:5.0f} | {bz[a]:7.1f} | {sz[a]:7.1f} | {fz[a]:7.1f} | {az[a]/1e6:9.0f} | {sl:7.3f} | {law:7.3f} | {20.0/np.sqrt(az[a])*1000:7.3f}")
np.save(f"{D}/stem_paths.npy", np.array([np.array(o[2]) for o in out], dtype=object), allow_pickle=True)
