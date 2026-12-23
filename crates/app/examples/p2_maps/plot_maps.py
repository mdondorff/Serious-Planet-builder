"""P2 maps (SPIKE-168): python -I plot_maps.py DATA_DIR OUT_DIR HALF place [place...]. Reads <place>-instances/heights/cells.csv from
p2_cover_distribution; left neutral (X2 placement + footprint suppression B), right full distribution model. From x2_maps/plot_maps.py."""
import sys, csv
import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.patches import Circle
from matplotlib.collections import PatchCollection, LineCollection
from matplotlib.lines import Line2D
from scipy.ndimage import uniform_filter, gaussian_filter

HALF = float(sys.argv[3])
SIGMA = 20.0  # gaussian sigma in m (about 40 m radius)
KIND = {1: ("boulder", "#d62728"), 2: ("scree", "#ff7f0e")}

def rd(path):
    with open(path) as f:
        return list(csv.DictReader(f))

def grid(rows, key):
    xs = sorted({float(r["x"]) for r in rows}); ys = sorted({float(r["y"]) for r in rows})
    a = np.full((len(ys), len(xs)), np.nan)
    xi = {x: i for i, x in enumerate(xs)}; yi = {y: i for i, y in enumerate(ys)}
    for r in rows:
        a[yi[float(r["y"])], xi[float(r["x"])]] = float(r[key])
    return np.array(xs), np.array(ys), a

def main(data, out, places):
    for place in places:
        inst = rd(f"{data}/{place}-instances.csv")
        hrows = rd(f"{data}/{place}-heights.csv")
        cells = rd(f"{data}/{place}-cells.csv")
        xs, ys, H = grid(hrows, "h"); _, _, S = grid(hrows, "slope_deg")
        ext = [xs[0]-.5, xs[-1]+.5, ys[0]-.5, ys[-1]+.5]
        inpatch = (np.abs(xs) <= HALF)[None, :] & (np.abs(ys) <= HALF)[:, None]
        # ---- placement ----
        fig, axs = plt.subplots(1, 2, figsize=(17, 9), dpi=110)
        info = {}
        for ax, opt, name in zip(axs, "NF", ["neutral (X2, suppression B)", "full model (retuned values, 2026-12-23)"]):
            rows = [r for r in inst if r["option"] == opt]
            rocks = [r for r in rows if r["class"].lower().startswith("rock")]
            grass = [r for r in rows if not r["class"].lower().startswith("rock")]
            im = ax.imshow(S, origin="lower", extent=ext, cmap="Greys", vmin=0, vmax=max(45, 1), interpolation="nearest")
            segs = []
            for c in cells:
                p = [(float(c[f"x{i}"]), float(c[f"y{i}"])) for i in range(4)]
                segs += [(p[i], p[(i+1) % 4]) for i in range(4)]
            ax.add_collection(LineCollection(segs, colors="#1f77b4", linewidths=0.4, alpha=0.35))
            rpos = [(float(r["x"]), float(r["y"]), float(r["r"]), int(r["kind"])) for r in rocks]
            for k, (kn, col) in KIND.items():
                ax.add_collection(PatchCollection([Circle((x, y), rr) for x, y, rr, kk in rpos if kk == k],
                                  facecolor=col, edgecolor="k", linewidth=0.3, alpha=0.75))
            gx = np.array([float(r["x"]) for r in grass]); gy = np.array([float(r["y"]) for r in grass])
            inrock = np.zeros(len(gx), bool)
            for x, y, rr, _ in rpos:
                inrock |= (gx-x)**2 + (gy-y)**2 <= rr*rr
            # rocks from outside the patch are not in the CSV; count is inside-patch rocks only
            gs = np.array([float(r.get("scale", 1.0)) for r in grass])
            ax.scatter(gx[~inrock], gy[~inrock], s=1.2 * gs[~inrock] ** 2, c="#2ca02c", linewidths=0)
            ax.scatter(gx[inrock], gy[inrock], s=6, c="#9467bd", marker="x", linewidths=0.6)
            ax.set_xlim(-HALF, HALF); ax.set_ylim(-HALF, HALF); ax.set_aspect("equal")
            ax.set_xlabel("east (m)"); ax.set_ylabel("north (m)")
            nk = {kn: sum(1 for *_, kk in rpos if kk == k) for k, (kn, _) in KIND.items()}
            ax.set_title(f"{name}\nrocks {len(rpos)} ({', '.join(f'{v} {k}' for k, v in nk.items())}), grass {len(gx)}, "
                         f"grass in rock footprint {int(inrock.sum())}", fontsize=10)
            info[opt] = im
        h = [Line2D([], [], marker="o", ls="", color="#ff7f0e", mec="k", ms=9, label="scree rock (footprint radius)"),
             Line2D([], [], marker="o", ls="", color="#d62728", mec="k", ms=9, label="boulder (footprint radius)"),
             Line2D([], [], marker="o", ls="", color="#2ca02c", ms=3, label="grass clump"),
             Line2D([], [], marker="x", ls="", color="#9467bd", ms=5, label="grass clump inside a rock footprint"),
             Line2D([], [], color="#1f77b4", alpha=.5, lw=1, label="cell borders (rock L16, grass L18)")]
        fig.legend(handles=h, loc="lower center", ncol=5, fontsize=9)
        fig.colorbar(info["F"], ax=axs, fraction=0.02, pad=0.01, label="slope (deg), mesh-normal baseline")
        fig.suptitle(f"P2 {place}: placement, {int(2*HALF)} x {int(2*HALF)} m patch, top down (north up)", fontsize=13)
        fig.subplots_adjust(bottom=0.1, top=0.9)
        fig.savefig(f"{out}/{place}-placement-neutral-full.png"); plt.close(fig)
        # ---- densities (gaussian sigma 2 m grass, 6 m rock), same colour scale per class ----
        fig, axs = plt.subplots(2, 2, figsize=(14, 13), dpi=100)
        bins = int(2 * HALF)
        for col, opt in enumerate("NF"):
            rows = [r for r in inst if r["option"] == opt]
            for row, (cls, sig) in enumerate([("rock", 6.0), ("grass", 2.0)]):
                pts = [(float(r["x"]), float(r["y"])) for r in rows if r["class"].lower().startswith("rock") == (cls == "rock")]
                Hh, _, _ = np.histogram2d([p[1] for p in pts], [p[0] for p in pts], bins=bins, range=[[-HALF, HALF], [-HALF, HALF]])
                D = gaussian_filter(Hh, sig, mode="constant")
                axs[row, col].set_title(f"{'neutral' if opt == 'N' else 'full'}: {cls} density (gauss {sig:.0f} m), n={len(pts)}, CV {np.std(D)/max(np.mean(D),1e-9):.2f}")
                vmax = None
                if col == 1:
                    vmax = axs[row, 0].images[0].get_clim()[1]
                im = axs[row, col].imshow(D, origin="lower", extent=[-HALF, HALF, -HALF, HALF], cmap="viridis", vmin=0, vmax=vmax)
                fig.colorbar(im, ax=axs[row, col], fraction=0.046)
        fig.suptitle(f"P2 {place}: instance density, neutral (left) vs full model (right)")
        fig.savefig(f"{out}/{place}-density-neutral-full.png"); plt.close(fig)
        # ---- heights ----
        fig, ax = plt.subplots(figsize=(8.5, 7.5), dpi=110)
        Hp = np.where(inpatch, H, np.nan)
        im = ax.imshow(Hp, origin="lower", extent=ext, cmap="viridis", interpolation="nearest")
        ax.set_xlim(-HALF, HALF); ax.set_ylim(-HALF, HALF)
        fig.colorbar(im, label="height above sea level (m)")
        ax.set_title(f"{place}: final CPU height (relief included), {int(2*HALF)} m patch, 1 m samples\nrange {np.nanmin(Hp):.1f} to {np.nanmax(Hp):.1f} m")
        ax.set_xlabel("east (m)"); ax.set_ylabel("north (m)")
        fig.savefig(f"{out}/{place}-height-real.png"); plt.close(fig)
        # normalized
        Hs = gaussian_filter(H, SIGMA, mode="nearest")
        D = (H - Hs)[inpatch.nonzero()[0].min():inpatch.nonzero()[0].max()+1, inpatch.nonzero()[1].min():inpatch.nonzero()[1].max()+1]
        pe = [-HALF, HALF, -HALF, HALF]
        v = float(np.nanpercentile(np.abs(D), 99.5))
        sd = float(np.nanstd(D)); v2 = float(np.nanpercentile(np.abs(D), 90))
        fig, axs = plt.subplots(1, 2, figsize=(17, 7.5), dpi=110)
        for ax, vv, t in [(axs[0], v, f"full scale (99.5th pct of |d|) = {v:.2f} m"), (axs[1], v2, f"contrast-stretched (90th pct) = {v2:.2f} m")]:
            im = ax.imshow(D, origin="lower", extent=pe, cmap="RdBu_r", vmin=-vv, vmax=vv, interpolation="nearest")
            fig.colorbar(im, ax=ax, fraction=0.046, label="height minus gaussian-smoothed height (m)")
            ax.set_title(t); ax.set_xlabel("east (m)"); ax.set_ylabel("north (m)")
        fig.suptitle(f"{place}: relief vs gaussian smooth (sigma {SIGMA:.0f} m, about 40 m radius); std {sd:.2f} m")
        fig.savefig(f"{out}/{place}-height-normalized.png"); plt.close(fig)
        # slope source
        fig, ax = plt.subplots(figsize=(8.5, 7.5), dpi=110)
        im = ax.imshow(np.where(inpatch, S, np.nan), origin="lower", extent=ext, cmap="magma", interpolation="nearest")
        ax.set_xlim(-HALF, HALF); ax.set_ylim(-HALF, HALF)
        fig.colorbar(im, label="slope (deg)")
        ax.set_title(f"{place}: slope used for material (deg)", fontsize=11)
        fig.savefig(f"{out}/{place}-slope.png"); plt.close(fig)
        print(place, "ok", sd, v)

main(sys.argv[1], sys.argv[2], sys.argv[4:])
