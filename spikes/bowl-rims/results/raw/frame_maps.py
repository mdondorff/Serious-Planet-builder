"""S-Erosion-7 E4 attribution: maps over a frame_map dump (after E4), optionally against the before dump.
Usage: python -I frame_maps.py AFTER_DIR OUT_PNG_PREFIX [BEFORE_DIR]"""
import re, sys
import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.colors import ListedColormap

A, out = sys.argv[1], sys.argv[2]
B = sys.argv[3] if len(sys.argv) > 3 else None
txt = open(f"{A}/window.txt").read()
w, h = [int(v) for v in re.search(r"size (\d+) x (\d+)", txt).groups()]
dx = float(re.search(r"dx ([\d.]+)", txt).group(1))


def ld(d):
    f = lambda n: np.fromfile(f"{d}/{n}.f32", dtype="<f4").reshape(h, w).astype(np.float64)
    u = lambda n: np.fromfile(f"{d}/{n}.u8", dtype="u1").reshape(h, w).astype(bool)
    return dict(L=f("L"), base=f("base"), level=f("level"), wet=u("wet"), bowl=u("bowl"))


a = ld(A)
za = a["base"] + a["L"]
rel = za - a["level"]
dry_bowl = a["bowl"] & ~a["wet"]
flat = dry_bowl & (np.abs(rel) <= 0.25)
shore = dry_bowl & (rel > 0.25) & (rel < 0.5)
print(f"after: wet {a['wet'].sum()} cells, bowl {a['bowl'].sum()}, dry bowl {dry_bowl.sum()}, flat-dry (|z-level|<=0.25) {flat.sum()}, floored-shore band (0.25<z-level<0.5) {shore.sum()}, wet above level+0.01: {(a['wet'] & (rel > 0.01)).sum()}, dry bowl under level: {(dry_bowl & (rel < -0.01)).sum()}")

def hill(z, az=315, el=35):
    gy, gx = np.gradient(z, dx)
    slope = np.arctan(np.hypot(gx, gy)); asp = np.arctan2(-gx, gy)
    azr, elr = np.radians(az), np.radians(el)
    return np.sin(elr) * np.cos(slope) + np.cos(elr) * np.sin(slope) * np.cos(azr - asp)

def overlay(ax, z, masks, title, extent=None):
    ax.imshow(hill(z), cmap="gray", vmin=0.2, vmax=1.0, origin="lower")
    for m, c in masks:
        rgba = np.zeros(m.shape + (4,)); rgba[m] = c
        ax.imshow(rgba, origin="lower")
    ax.set_title(title, fontsize=9); ax.set_xticks([]); ax.set_yticks([])

# crop to the frame's lake: the wet cells' bounding box with a margin
ys, xs = np.nonzero(a["wet"])
cx, cy = int(np.median(xs)), int(np.median(ys))
R = 130  # cells: about 13 km a side
x0, x1, y0, y1 = max(0, cx - R), min(w, cx + R), max(0, cy - R), min(h, cy + R)
sl = (slice(y0, y1), slice(x0, x1))
fig, axs = plt.subplots(1, 2, figsize=(16, 8))
overlay(axs[0], za[sl], [(a["wet"][sl], (0.1, 0.3, 1, 0.55)), (flat[sl], (1, 0, 1, 0.9)), (shore[sl], (1, 0.6, 0, 0.9))],
        f"after E4: hillshade of B+L; blue wet, magenta flat-dry (|z-level|<=0.25 m), orange dry bowl 0.25-0.5 m above level\ncrop {x1-x0} x {y1-y0} cells of {dx:.0f} m, centre ({cx},{cy})")
overlay(axs[1], za[sl], [(a["bowl"][sl] & ~a["wet"][sl], (0, 1, 1, 0.45)), (a["wet"][sl], (0.1, 0.3, 1, 0.45))], "bowl (cyan, dry) and wet (blue)")
fig.tight_layout(); fig.savefig(f"{out}-after.png", dpi=110); plt.close(fig)

if B:
    b = ld(B)
    zb = b["base"] + b["L"]
    d = (za - zb)
    tile_ok = np.isfinite(d)
    print(f"L(after)-L(before) over the crop: min {np.nanmin(d[sl]):.2f} max {np.nanmax(d[sl]):.2f}; cells changed by more than 0.25 m: {(np.abs(d[sl])>0.25).sum()} ({100*(np.abs(d[sl])>0.25).mean():.1f} %), of them up {(d[sl]>0.25).sum()}, down {(d[sl]<-0.25).sum()}")
    wet_b = b["wet"]
    print(f"wet cells: before {wet_b[sl].sum()}, after {a['wet'][sl].sum()}; gained {(a['wet'] & ~wet_b)[sl].sum()}, lost {(wet_b & ~a['wet'])[sl].sum()}")
    lift_nonwet = (d > 0.25) & ~a["wet"]
    cls = {
        "levee (dry bowl, lifted > 0.25 m)": lift_nonwet & a["bowl"] & ~a["wet"],
        "lifted outside every bowl": lift_nonwet & ~a["bowl"],
        "lowered > 0.25 m": d < -0.25,
        "wet gained": a["wet"] & ~wet_b,
        "wet lost": wet_b & ~a["wet"],
    }
    for k, m in cls.items():
        print(f"  {k}: {m[sl].sum()} cells in the crop; max |dz| {np.nanmax(np.abs(d[sl][m[sl]])) if m[sl].any() else 0:.2f} m")
    fig, axs = plt.subplots(1, 3, figsize=(24, 8))
    im = axs[0].imshow(np.clip(d[sl], -5, 5), cmap="RdBu_r", vmin=-5, vmax=5, origin="lower"); axs[0].set_title("L(after) - L(before), clipped to +-5 m (red: after higher)", fontsize=9); axs[0].set_xticks([]); axs[0].set_yticks([])
    plt.colorbar(im, ax=axs[0], fraction=0.046)
    overlay(axs[1], za[sl], [(cls["levee (dry bowl, lifted > 0.25 m)"][sl], (1, 0, 0, 0.9)), (cls["lifted outside every bowl"][sl], (1, 0.6, 0, 0.9)), (cls["lowered > 0.25 m"][sl], (0, 0.6, 1, 0.8)), (a["wet"][sl], (0.1, 0.3, 1, 0.3))],
            "red: levee (dry bowl cells lifted), orange: lifted outside bowls, light blue: lowered, blue: wet after")
    overlay(axs[2], za[sl], [(cls["wet gained"][sl], (0, 1, 0, 0.8)), (cls["wet lost"][sl], (1, 0, 0, 0.8)), (a["wet"][sl] & wet_b[sl], (0.1, 0.3, 1, 0.4))], "wet: green gained, red lost, blue both")
    fig.tight_layout(); fig.savefig(f"{out}-diff.png", dpi=100); plt.close(fig)
