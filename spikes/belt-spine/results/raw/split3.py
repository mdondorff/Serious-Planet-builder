import re, sys
import numpy as np
T = "C:/DEV/SeriousPlanetData/tmp/s7-e4/f1675"
def ld(d):
    txt = open(f"{d}/window.txt").read()
    w, h = [int(v) for v in re.search(r"size (\d+) x (\d+)", txt).groups()]
    f = lambda n: np.fromfile(f"{d}/{n}.f32", dtype="<f4").reshape(h, w).astype(np.float64)
    u = lambda n: np.fromfile(f"{d}/{n}.u8", dtype="u1").reshape(h, w).astype(bool)
    return dict(L=f("L"), base=f("base"), level=f("level"), wet=u("wet"), bowl=u("bowl"))
names = sys.argv[1:4]
a, n, b = (ld(f"{T}/{x}") for x in names)
za, zn, zb = (x["base"] + x["L"] for x in (a, n, b))
def stat(name, d, mask=None):
    m = np.abs(d) > 0.25
    if mask is not None: m &= mask
    v = d[m]
    print(f"{name}: {m.sum()} cells changed by more than 0.25 m; up {(d[m]>0).sum()}, down {(d[m]<0).sum()}; max up {d[m].max() if m.any() else 0:.2f}, max down {d[m].min() if m.any() else 0:.2f}; p50 |dz| {np.median(np.abs(v)) if v.size else 0:.2f} m")
stat("after - nofloor (the rim floors of GEN-206 on E4 code)", za - zn)
stat("nofloor - before (everything else between 02ac58568 and E4 code: GEN-167 mask, other PRs)", zn - zb)
stat("after - before (total)", za - zb)
d = za - zn
big = d > 5
print(f"after - nofloor > 5 m: {big.sum()} cells; max {d.max():.1f} m; of the cells with floor lift > 5 m, share with the pre-floor ground already above level+1 m: {(((zn - a['level'])>1)&big).sum()/max(1,big.sum()):.2f}")
iy, ix = np.unravel_index(np.argmax(d), d.shape)
print(f"largest floors lift {d[iy,ix]:.1f} m at window cell ({ix},{iy}); level {a['level'][iy,ix]:.2f}, z nofloor {zn[iy,ix]:.2f}, after {za[iy,ix]:.2f}, before {zb[iy,ix]:.2f}")
print(f"wet cells: after {a['wet'].sum()}, nofloor {n['wet'].sum()}, before {b['wet'].sum()}; bowl: after {a['bowl'].sum()}, nofloor {n['bowl'].sum()}, before {b['bowl'].sum()}")
for nm, x in (("after", a), ("nofloor", n), ("before", b)):
    zz = x["base"] + x["L"]; dry = x["bowl"] & ~x["wet"]; rel = zz - x["level"]
    print(f"{nm}: dry bowl {dry.sum()}, flat-dry |z-level|<=0.25: {(dry&(np.abs(rel)<=0.25)).sum()}, dry bowl under level {(dry&(rel<-0.01)).sum()}, wet above level+0.01 {(x['wet']&(rel>0.01)).sum()}")
