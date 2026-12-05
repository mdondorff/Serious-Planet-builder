import re, sys
import numpy as np
A, B = sys.argv[1], sys.argv[2]
txt = open(f"{A}/window.txt").read()
w, h = [int(v) for v in re.search(r"size (\d+) x (\d+)", txt).groups()]
ox, oy = [int(v) for v in re.search(r"origin \((\d+), (\d+)\)", txt).groups()]
def ld(d):
    f = lambda n: np.fromfile(f"{d}/{n}.f32", dtype="<f4").reshape(h, w).astype(np.float64)
    u = lambda n: np.fromfile(f"{d}/{n}.u8", dtype="u1").reshape(h, w).astype(bool)
    return dict(L=f("L"), base=f("base"), level=f("level"), wet=u("wet"), bowl=u("bowl"))
a, b = ld(A), ld(B)
d = (a["base"] + a["L"]) - (b["base"] + b["L"])
bowl = a["bowl"]
# 1. is the bowl outline aligned to 8-cell blocks (H1 cells)?
edges_x = np.nonzero(bowl[:, 1:] != bowl[:, :-1])
edges_y = np.nonzero(bowl[1:, :] != bowl[:-1, :])
ex = (edges_x[1] + 1 + ox) % 8; ey = (edges_y[0] + 1 + oy) % 8
print(f"bowl outline: {len(ex)} vertical and {len(ey)} horizontal edge steps; on a multiple of 8 cells (an H1 cell edge): {100*(ex==0).mean():.1f} % and {100*(ey==0).mean():.1f} %")
# the wet outline
wet = a["wet"]
wx = np.nonzero(wet[:, 1:] != wet[:, :-1]); wy = np.nonzero(wet[1:, :] != wet[:-1, :])
print(f"wet outline: on 8-cell edges {100*(((wx[1]+1+ox)%8)==0).mean():.1f} % and {100*(((wy[0]+1+oy)%8)==0).mean():.1f} % (of {len(wx[0])} and {len(wy[0])} steps)")
lift = d > 0.25
inb = lift & bowl & ~wet
print(f"lift cells > 0.25 m: {lift.sum()} (in the dry bowl {inb.sum()}, wet {(lift & wet).sum()}, outside bowls {(lift & ~bowl).sum()})")
v = d[inb]
print("levee lift percentiles (m): " + ", ".join(f"p{p} {np.percentile(v,p):.2f}" for p in (50,90,99,100)) + f"; cells over 5 m {(v>5).sum()}, over 15 m {(v>15).sum()}, over 30 m {(v>30).sum()}")
iy, ix = np.unravel_index(np.argmax(np.where(inb, d, -1)), d.shape)
print(f"largest lift {d[iy,ix]:.1f} m at window cell ({ix},{iy}) = face cell ({ix+ox},{iy+oy}); level {a['level'][iy,ix]:.2f}, z after {a['base'][iy,ix]+a['L'][iy,ix]:.2f}, before {b['base'][iy,ix]+b['L'][iy,ix]:.2f}")
# thickness: distance (cells) from the dry-bowl lift cells to the nearest wet cell
from scipy.ndimage import distance_transform_edt as edt
dist = edt(~wet)
print("distance of lifted dry-bowl cells to the nearest wet cell (cells): " + ", ".join(f"p{p} {np.percentile(dist[inb],p):.0f}" for p in (50,90,99)) + f"; all dry bowl: p50 {np.percentile(dist[bowl & ~wet],50):.0f}, p90 {np.percentile(dist[bowl & ~wet],90):.0f}")
# lift by distance to the bowl's outer edge
bd = edt(bowl)
print("lifted dry-bowl cells within 2 cells of the bowl's outer edge: %.1f %%" % (100*(bd[inb] <= 2).mean()))
# the share of the lift on rows/cols that are the outer edge cells of the bowl (bowl cell with a non-bowl 4-neighbour)
edge = bowl & ~(np.roll(bowl,1,0)&np.roll(bowl,-1,0)&np.roll(bowl,1,1)&np.roll(bowl,-1,1))
print(f"bowl edge cells {edge.sum()}; lifted among them {(lift&edge).sum()} ({100*(lift&edge).sum()/edge.sum():.0f} %); lift p50 on edge cells {np.median(d[lift&edge]):.2f} m")
# flat-dry: dry bowl within 0.25 m of the level, by position
rel = (a["base"]+a["L"]) - a["level"]
flat = bowl & ~wet & (np.abs(rel) <= 0.25)
print(f"flat-dry cells {flat.sum()}; the floored band (level+0.25..0.5) {(bowl&~wet&(rel>0.25)&(rel<0.5)).sum()}")
