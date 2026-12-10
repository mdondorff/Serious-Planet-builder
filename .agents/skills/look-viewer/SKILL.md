---
name: look-viewer
description: Build a self-contained remote/mobile-friendly Antigravity HTML artifact for same-spot comparison of look-compare sheets, pose/levels pairs, crops, and review notes (Flip/Blink, Wipe A|B, live Diff ×4, Synced Tile Grid, per-group/per-image notes, and trailing Review Summary). Use whenever the user asks for a comparison viewer, sheet viewer, or remote look review of Serious Planet Builder digest images.
---

# Look Comparison Viewer (`look-viewer`)

Packs `look-compare` horizontal strip sheets (`sheet-*.png`), 2D overview contact sheets, `poses/` paired frames (e.g. `<pose>.png` + `<pose>-levels.png`), `crop-*.png` stills, and markdown review context (`index.md`, `index-*.md`, `look-review.md`, `poses/bench.txt`) from `C:/DEV/SeriousPlanetData/lanes/digest/` (read-only) into a single, self-contained `UserFacing: true` Antigravity HTML artifact that works directly in the Antigravity mobile/remote/desktop app.

## Assets in This Skill
- `resources/viewer-template.html` — Antigravity `generative_ui`-compliant interactive HTML template (Tailwind CDN, semantic CSS tokens only, touch pinch-zoom + drag pan, Flip/Blink + Auto-blink, Wipe A|B slider, client-side `Diff ×4` (`×2/×4/×8`), Synced Tile Grid, per-group & per-panel collapsible Notes drawer with one-tap `Focus box` zoom/highlight and cross-view jump chips, trailing `Review Summary` tab, `+ Open PNGs`).
- `scripts/pack_viewer.py` — Zero-dependency (+ Pillow) Python packer that:
  - Auto-detects `2 px` dark gutters on horizontal `look-compare` strips (`w / h >= 2.0`), while preserving 2D contact sheets (e.g. `sheet-material-bench.png`) intact as crisp overview panels.
  - Auto-groups `poses/<pose>.png` + `poses/<pose>-*.png` (e.g. `-levels.png`) in `poses/bench.txt` order, and groups root `crop-*.png` stills into a `Findings Crops` view.
  - Parses `look-review.md`, `index.md`, `index-*.md`, and `poses/bench.txt` to attach per-group findings/readings/telemetry notes and per-panel crop notes (with pixel `focusBox` coordinates and cross-view links).
  - Appends a **Review Summary** view as the **last item** in the viewer (highlights, quick-jump pills, interactive Findings table, and full safely rendered markdown context docs) whenever context markdown is present (disable with `--no-summary`).

## Workflow (5 Seconds per Compare)

1. **Locate inputs (read-only):**
   - Look folders live under `C:/DEV/SeriousPlanetData/lanes/digest/look-*/` or `C:/DEV/SeriousPlanetData/lanes/digest/sprints/<sprint>/look/`.
   - Never write anything into read-only `C:/DEV/SeriousPlanetData/` zones or `c:/dev/serious-planet-builder/`.
2. **Choose output artifact path:**
   - `<appDataDir>/brain/<conversation-id>/<topic>_look_viewer.html` (e.g. `s_groundtex_1_look_viewer.html`).
3. **Register the HTML artifact first via `write_file`:**
   - Create a placeholder file at `<artifact-path>` with `ArtifactMetadata: { UserFacing: true, RequestFeedback: false, Summary: "<concise description of compared datasets>" }`.
4. **Run `pack_viewer.py` in the sandbox:**
   - Auto-discover one or more look directories (sheets, `poses/`, crops, `index*.md`, `look-review.md`, `poses/bench.txt`):
     ```powershell
     python .agents/skills/look-viewer/scripts/pack_viewer.py `
       --title "S-GroundTex-1 · Material Bench Look Viewer" `
       --look-dir "C:/DEV/SeriousPlanetData/lanes/digest/sprints/S-GroundTex-1/look" `
       --out "<artifact-path>"
     ```
   - Optional flags:
     - `--recursive` — also scan nested subdirectories for `sheet-*.png` (e.g. multi-region `look-S-Erosion-9-E3/` trees).
     - `--context-md <path>` — attach extra markdown context file(s) to parse for per-group notes and the trailing Summary tab.
     - `--note "match|Note text"` — attach an explicit note to matching dataset(s) (`*` for all).
     - `--no-summary` — omit the trailing Review Summary tab.
     - `--sheet "Title|Subtitle|path.png[|L1,L2,...]"` / `--pair "Title|Subtitle|Before=a.png|After=b.png"` — explicit custom views.
   - Keep final HTML compact for mobile loading (~0.5–2.0 MB): default `--max-width 960 --quality 90`; bump to `--max-width 1280` when inspecting fine pixel aliasing if total HTML stays under ~2 MB, or lower `--quality 82` / `--max-width 853` for 15+ dense panels.
5. **Finalize artifact indexing via 1-line `edit_file`:**
   - Replace `  <!-- build: packed -->` with `  <!-- build: ready -->` on `<artifact-path>` with the same `ArtifactMetadata` so any artifact sync hook captures the packed HTML on disk.
6. **Respond concisely:**
   - Link the artifact with `[<filename>](file:///...)` and list the preloaded datasets; do not re-explain the UI controls at length.
