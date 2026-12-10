#!/usr/bin/env python3
"""Pack look-compare sheets, pose pairs, crops, and markdown review context into a self-contained HTML artifact."""

import argparse
import base64
import html
import io
import json
import re
from pathlib import Path
from PIL import Image


# ---------------------------------------------------------------------------
# Image encoding & horizontal strip sheet detection
# ---------------------------------------------------------------------------

def encode_webp_uri(img: Image.Image, max_width: int, quality: int) -> tuple[str, int, int, int]:
    rgb = img.convert("RGB")
    w, h = rgb.size
    if max_width > 0 and w > max_width:
        nh = max(1, round(h * (max_width / w)))
        rgb = rgb.resize((max_width, nh), Image.Resampling.LANCZOS)
        w, h = rgb.size
    buf = io.BytesIO()
    rgb.save(buf, format="WEBP", quality=quality)
    raw = buf.getvalue()
    uri = "data:image/webp;base64," + base64.b64encode(raw).decode("ascii")
    return uri, w, h, len(raw)


def detect_horizontal_spans(im: Image.Image, min_panel_w: int = 200) -> list[tuple[int, int]]:
    """Detect uniform-color vertical gutters (e.g. 2 px solid #181818 bars in look-compare sheets)."""
    rgb = im.convert("RGB")
    w, h = rgb.size
    px = rgb.load()
    sample_ys = list(range(0, h, max(1, h // 96)))
    if (h - 1) not in sample_ys:
        sample_ys.append(h - 1)

    const_cols = [False] * w
    for x in range(w):
        r0, g0, b0 = px[x, 0]
        if max(r0, g0, b0) > 64:
            continue
        is_const = True
        for y in sample_ys:
            r, g, b = px[x, y]
            if abs(r - r0) > 2 or abs(g - g0) > 2 or abs(b - b0) > 2:
                is_const = False
                break
        if is_const:
            const_cols[x] = True

    gutters: list[tuple[int, int]] = []
    x = 0
    while x < w:
        if const_cols[x]:
            x0 = x
            while x < w and const_cols[x]:
                x += 1
            if 0 < x0 and x < w and 1 <= (x - x0) <= 16:
                gutters.append((x0, x))
        else:
            x += 1

    spans: list[tuple[int, int]] = []
    cur = 0
    for gx0, gx1 in gutters:
        if gx0 - cur >= min_panel_w:
            spans.append((cur, gx0))
        cur = gx1
    if w - cur >= min_panel_w:
        spans.append((cur, w))
    return spans


def slugify(text: str, fallback: str = "view") -> str:
    s = re.sub(r"[^a-zA-Z0-9_-]+", "-", text.lower()).strip("-")
    return s or fallback


def ensure_unique_id(base_id: str, used: set[str]) -> str:
    candidate = base_id
    n = 2
    while candidate in used:
        candidate = f"{base_id}-{n}"
        n += 1
    used.add(candidate)
    return candidate


# ---------------------------------------------------------------------------
# Safe zero-dependency Markdown -> semantic HTML renderer
# ---------------------------------------------------------------------------

def render_inline_md(text: str) -> str:
    escaped = html.escape(text)
    # Protect inline code first
    code_tokens: list[str] = []

    def _stash_code(m: re.Match) -> str:
        code_tokens.append(f"<code>{m.group(1)}</code>")
        return f"\x00CODE{len(code_tokens) - 1}\x00"

    escaped = re.sub(r"`([^`]+)`", _stash_code, escaped)
    escaped = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", escaped)
    escaped = re.sub(r"(?<!\*)\*([^*]+)\*(?!\*)", r"<em>\1</em>", escaped)
    for idx, tok in enumerate(code_tokens):
        escaped = escaped.replace(f"\x00CODE{idx}\x00", tok)
    return escaped


def split_md_table_row(line: str) -> list[str]:
    s = line.strip()
    if s.startswith("|"):
        s = s[1:]
    if s.endswith("|"):
        s = s[:-1]
    return [c.strip() for c in s.split("|")]


def is_table_separator(line: str) -> bool:
    s = line.strip()
    if "|" not in s:
        return False
    cells = split_md_table_row(s)
    return bool(cells) and all(re.fullmatch(r":?-{2,}:?", c) for c in cells if c)


def markdown_to_html(md_text: str) -> str:
    lines = md_text.splitlines()
    out: list[str] = []
    i = 0
    n = len(lines)

    while i < n:
        line = lines[i]
        stripped = line.strip()

        if not stripped:
            i += 1
            continue

        # Fenced code block
        if stripped.startswith("```"):
            i += 1
            block_lines: list[str] = []
            while i < n and not lines[i].strip().startswith("```"):
                block_lines.append(lines[i])
                i += 1
            if i < n:
                i += 1
            code_html = f"<pre><code>{html.escape(chr(10).join(block_lines))}</code></pre>"
            if len(block_lines) > 14:
                out.append(
                    f"<details><summary>Show block ({len(block_lines)} lines)</summary>{code_html}</details>"
                )
            else:
                out.append(code_html)
            continue

        # Heading
        m_head = re.match(r"^(#{1,4})\s+(.+)$", stripped)
        if m_head:
            lvl = len(m_head.group(1))
            out.append(f"<h{lvl}>{render_inline_md(m_head.group(2).strip())}</h{lvl}>")
            i += 1
            continue

        # GFM Table
        if "|" in stripped and i + 1 < n and is_table_separator(lines[i + 1]):
            headers = split_md_table_row(stripped)
            i += 2
            rows: list[list[str]] = []
            while i < n and lines[i].strip().startswith("|") and "|" in lines[i].strip()[1:]:
                rows.append(split_md_table_row(lines[i]))
                i += 1
            th_html = "".join(f"<th>{render_inline_md(h)}</th>" for h in headers)
            tr_html_list = []
            for r in rows:
                padded = r + [""] * max(0, len(headers) - len(r))
                tds = "".join(f"<td>{render_inline_md(c)}</td>" for c in padded[: len(headers)])
                tr_html_list.append(f"<tr>{tds}</tr>")
            out.append(
                f'<div class="md-table-wrap"><table><thead><tr>{th_html}</tr></thead>'
                f'<tbody>{"".join(tr_html_list)}</tbody></table></div>'
            )
            continue

        # Unordered list
        if re.match(r"^[-*]\s+", stripped):
            items: list[str] = []
            while i < n and re.match(r"^[-*]\s+", lines[i].strip()):
                item_text = re.sub(r"^[-*]\s+", "", lines[i].strip())
                items.append(f"<li>{render_inline_md(item_text)}</li>")
                i += 1
            out.append(f"<ul>{''.join(items)}</ul>")
            continue

        # Ordered list
        if re.match(r"^\d+\.\s+", stripped):
            items = []
            while i < n and re.match(r"^\d+\.\s+", lines[i].strip()):
                item_text = re.sub(r"^\d+\.\s+", "", lines[i].strip())
                items.append(f"<li>{render_inline_md(item_text)}</li>")
                i += 1
            out.append(f"<ol>{''.join(items)}</ol>")
            continue

        # Paragraph
        para_lines: list[str] = []
        while i < n:
            cur = lines[i].strip()
            if (
                not cur
                or cur.startswith("```")
                or re.match(r"^#{1,4}\s+", cur)
                or re.match(r"^[-*]\s+", cur)
                or re.match(r"^\d+\.\s+", cur)
                or ("|" in cur and i + 1 < n and is_table_separator(lines[i + 1]))
            ):
                break
            para_lines.append(cur)
            i += 1
        out.append(f"<p>{render_inline_md(' '.join(para_lines))}</p>")

    return "\n".join(out)


# ---------------------------------------------------------------------------
# Context parsing: index*.md, look-review.md, poses/bench.txt
# ---------------------------------------------------------------------------

def parse_focus_box(box_text: str, default_w: int = 1920, default_h: int = 1080) -> dict | None:
    if not box_text:
        return None
    # Pattern 1: "700-1180 x 520-790"
    m = re.search(r"(\d+)\s*-\s*(\d+)\s*[x×]\s*(\d+)\s*-\s*(\d+)", box_text)
    if m:
        x0, x1, y0, y1 = (int(m.group(1)), int(m.group(2)), int(m.group(3)), int(m.group(4)))
        if x1 > x0 and y1 > y0:
            return {"x0": x0, "y0": y0, "x1": x1, "y1": y1, "refW": default_w, "refH": default_h}
    # Pattern 2: "2120,340-2400,620"
    m2 = re.search(r"(\d+)\s*,\s*(\d+)\s*-\s*(\d+)\s*,\s*(\d+)", box_text)
    if m2:
        x0, y0, x1, y1 = (int(m2.group(1)), int(m2.group(2)), int(m2.group(3)), int(m2.group(4)))
        if x1 > x0 and y1 > y0:
            return {"x0": x0, "y0": y0, "x1": x1, "y1": y1, "refW": default_w, "refH": default_h}
    return None


def parse_index_md(index_path: Path, sheet_name: str = "") -> tuple[list[str], str]:
    """Extract variant names and matching sheet summary (or first sheet summary) from index*.md."""
    variants: list[str] = []
    first_summary = ""
    matched_summary = ""
    if not index_path.is_file():
        return variants, ""
    text = index_path.read_text(encoding="utf-8", errors="replace")
    in_variants = False
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("## Variants"):
            in_variants = True
            continue
        if s.startswith("## "):
            in_variants = False
        if in_variants and s.startswith("|") and not s.startswith("| Variant") and not s.startswith("|---"):
            cols = split_md_table_row(s)
            if cols and cols[0]:
                variants.append(cols[0].upper())
        if s.startswith("|") and "sheet-" in s:
            cols = split_md_table_row(s)
            if len(cols) >= 3:
                if not first_summary:
                    first_summary = cols[2]
                if sheet_name and sheet_name in s:
                    matched_summary = cols[2]
    return variants, (matched_summary or first_summary)


def parse_context_markdown(md_path: Path, display_name: str) -> dict:
    """Parse look-review.md or index*.md into structured findings, per-sheet readings, variants, and rendered HTML."""
    text = md_path.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()

    title = display_name
    for line in lines:
        m = re.match(r"^#\s+(.+)$", line.strip())
        if m:
            title = m.group(1).strip()
            break

    # Detect nominal image resolution mentioned in doc (e.g. "1920 x 1080" or "2560 x 1440")
    ref_w, ref_h = 1920, 1080
    m_res = re.search(r"\b(\d{3,4})\s*[x×]\s*(\d{3,4})\b", text)
    if m_res:
        rw, rh = int(m_res.group(1)), int(m_res.group(2))
        if rw >= 640 and rh >= 360:
            ref_w, ref_h = rw, rh

    variants: list[str] = []
    findings: list[dict] = []
    sheet_stats: dict[str, str] = {}
    sheet_readings: dict[str, str] = {}
    clean_poses: list[tuple[str, str]] = []  # (pose_token, sentence)

    # Parse markdown tables
    i = 0
    in_section = ""
    while i < len(lines):
        s = lines[i].strip()
        if s.startswith("## "):
            in_section = s[3:].strip().lower()
            i += 1
            continue

        # Code block sheet readings: "path/sheet-foo.png | description"
        if s.startswith("```"):
            i += 1
            while i < len(lines) and not lines[i].strip().startswith("```"):
                raw = lines[i].strip()
                if "|" in raw and ".png" in raw.lower():
                    left, right = raw.split("|", 1)
                    key = left.strip().strip("`")
                    val = right.strip()
                    if key and val:
                        sheet_readings[key] = val
                i += 1
            i += 1
            continue

        # Clean-pose sentence: "No canon finding on the other poses (a, b, c)."
        m_clean = re.search(r"No canon finding on [^\(]*\(([^)]+)\)", s, flags=re.IGNORECASE)
        if m_clean:
            for tok in re.split(r"[,;]+", m_clean.group(1)):
                t = tok.strip().strip("`")
                if t:
                    clean_poses.append((t, s))

        # GFM tables
        if "|" in s and i + 1 < len(lines) and is_table_separator(lines[i + 1]):
            headers = [h.lower() for h in split_md_table_row(s)]
            i += 2
            rows: list[list[str]] = []
            while i < len(lines) and lines[i].strip().startswith("|") and "|" in lines[i].strip()[1:]:
                rows.append(split_md_table_row(lines[i]))
                i += 1

            # Findings table?
            has_pose = any("pose" in h for h in headers)
            has_canon_or_mech = any(("canon" in h or "mechanism" in h) for h in headers)
            if has_pose and has_canon_or_mech:
                def _col_idx(pred) -> int:
                    for idx_h, h_txt in enumerate(headers):
                        if pred(h_txt):
                            return idx_h
                    return -1

                c_num = _col_idx(lambda h: h == "#" or "num" in h)
                c_pose = _col_idx(lambda h: "pose" in h)
                c_box = _col_idx(lambda h: "box" in h)
                c_canon = _col_idx(lambda h: "canon" in h)
                c_mech = _col_idx(lambda h: "mechanism" in h)
                c_ref = _col_idx(lambda h: "ref" in h)
                c_crop = _col_idx(lambda h: "crop" in h)

                for r in rows:
                    def _cell(ci: int) -> str:
                        return r[ci].strip() if 0 <= ci < len(r) else ""

                    box_val = _cell(c_box)
                    findings.append({
                        "num": _cell(c_num),
                        "pose": _cell(c_pose),
                        "box": box_val,
                        "canon": _cell(c_canon),
                        "mechanism": _cell(c_mech),
                        "ref": _cell(c_ref),
                        "crop": _cell(c_crop).replace("`", ""),
                        "focusBox": parse_focus_box(box_val, ref_w, ref_h),
                        "source": display_name,
                    })
                continue

            # Variants table?
            if in_section.startswith("variants") or (headers and headers[0] == "variant"):
                for r in rows:
                    if r and r[0]:
                        variants.append(r[0].strip().upper())
                continue

            # Sheets stats table?
            if has_pose and any("sheet" in h for h in headers):
                c_pose = next(idx_h for idx_h, h in enumerate(headers) if "pose" in h)
                c_sheet = next(idx_h for idx_h, h in enumerate(headers) if "sheet" in h)
                c_stat = 2 if len(headers) >= 3 else -1
                for r in rows:
                    if c_stat >= 0 and c_stat < len(r):
                        stat_val = r[c_stat].strip()
                        if c_sheet < len(r) and r[c_sheet].strip():
                            sheet_name = r[c_sheet].strip().split()[0].strip("`")
                            sheet_stats[sheet_name] = stat_val
                        if c_pose < len(r) and r[c_pose].strip():
                            sheet_stats[r[c_pose].strip().strip("`")] = stat_val
                continue
            continue

        i += 1

    return {
        "filename": display_name,
        "title": title,
        "text": text,
        "html": markdown_to_html(text),
        "variants": variants,
        "findings": findings,
        "sheet_stats": sheet_stats,
        "sheet_readings": sheet_readings,
        "clean_poses": clean_poses,
    }


def parse_bench_txt(bench_path: Path) -> tuple[list[dict], dict | None]:
    """Parse poses/bench.txt whitespace telemetry table."""
    if not bench_path.is_file():
        return [], None
    lines = [ln.strip() for ln in bench_path.read_text(encoding="utf-8", errors="replace").splitlines() if ln.strip()]
    if not lines or not lines[0].startswith("#"):
        return [], None
    cols = lines[0].lstrip("#").strip().split()
    rows: list[dict] = []
    for ln in lines[1:]:
        if ln.startswith("#"):
            continue
        vals = ln.split()
        if len(vals) == len(cols):
            rows.append(dict(zip(cols, vals)))
    if not rows:
        return [], None

    # Build a clean markdown doc for the Summary tab
    md_lines = [
        "| Pose | Feature | Res | Eye Height (m) | Pitch | Sun (h) | Nodes | LOD Levels | Steps |",
        "|---|---|---|---|---|---|---|---|---|",
    ]
    for r in rows:
        md_lines.append(
            f"| `{r.get('pose', '')}` | {r.get('feature', '')} | {r.get('width', '')}×{r.get('height', '')} "
            f"| {r.get('eye_height_m', '')} | {r.get('pitch_deg', '')}° | {r.get('sun_local_hours', '')} "
            f"| {r.get('nodes', '')} | L{r.get('level_min', '')}–L{r.get('level_max', '')} | {r.get('level_steps', '')} |"
        )
    doc = {
        "filename": "poses/bench.txt",
        "title": "Pose telemetry (bench.txt)",
        "text": "\n".join(md_lines),
        "html": markdown_to_html("\n".join(md_lines)),
        "variants": [],
        "findings": [],
        "sheet_stats": {},
        "sheet_readings": {},
        "clean_poses": [],
    }
    return rows, doc


def bench_row_subtitle(row: dict) -> str:
    parts = []
    if row.get("feature"):
        parts.append(row["feature"])
    if row.get("eye_height_m"):
        parts.append(f"eye {row['eye_height_m']} m")
    if row.get("pitch_deg"):
        parts.append(f"pitch {row['pitch_deg']}°")
    if row.get("level_min") and row.get("level_max"):
        parts.append(f"L{row['level_min']}–L{row['level_max']}")
    if row.get("nodes"):
        parts.append(f"{row['nodes']} nodes")
    return " · ".join(parts)


def bench_row_note(row: dict) -> dict:
    return {
        "severity": "meta",
        "badge": "Pose telemetry",
        "body": (
            f"feature `{row.get('feature', '—')}` · {row.get('width', '?')}×{row.get('height', '?')} px · "
            f"lat {row.get('eye_lat_deg', '?')}°, lon {row.get('eye_lon_deg', '?')}° · "
            f"eye height {row.get('eye_height_m', '?')} m · heading {row.get('heading_deg', '?')}°, pitch {row.get('pitch_deg', '?')}° · "
            f"sun {row.get('sun_local_hours', '?')} h"
        ),
        "meta": (
            f"nodes: {row.get('nodes', '?')} · levels: L{row.get('level_min', '?')}..L{row.get('level_max', '?')} · "
            f"level_steps: {row.get('level_steps', '?')}"
        ),
    }


# ---------------------------------------------------------------------------
# Packing helpers
# ---------------------------------------------------------------------------

def build_labels(panel_count: int, variants: list[str], explicit_labels: list[str] | None = None) -> list[str]:
    if explicit_labels and len(explicit_labels) == panel_count:
        return explicit_labels
    if variants:
        if len(variants) == panel_count:
            return variants
        if len(variants) * 2 - 1 == panel_count:
            diffs = [f"DIFF {v}" for v in variants[1:]]
            return variants + diffs
    return [f"PANEL {i + 1}" for i in range(panel_count)]


def pack_sheet(
    sheet_path: Path,
    title: str,
    subtitle: str,
    max_width: int,
    quality: int,
    explicit_labels: list[str] | None = None,
    variants: list[str] | None = None,
    rel_key: str = "",
) -> tuple[dict, int]:
    im = Image.open(sheet_path)
    w, h = im.size
    is_strip = (w / max(1, h)) >= 2.0
    spans = detect_horizontal_spans(im) if is_strip else []
    if len(spans) < 2:
        spans = [(0, w)]

    labels = (
        build_labels(len(spans), variants or [], explicit_labels)
        if len(spans) >= 2
        else [explicit_labels[0] if explicit_labels else sheet_path.stem.replace("sheet-", "").upper()]
    )

    # Keep 2D contact/overview sheets crisp so small embedded pose captions stay readable
    eff_max_w = max_width
    if len(spans) == 1 and not is_strip:
        eff_max_w = max(max_width, min(w, 1624))

    panels = []
    total_bytes = 0
    for (x0, x1), lbl in zip(spans, labels):
        crop = im.crop((x0, 0, x1, h))
        uri, pw, ph, sz = encode_webp_uri(crop, eff_max_w, quality)
        total_bytes += sz
        panels.append({"label": lbl, "w": pw, "h": ph, "src": uri, "_source_file": sheet_path.name})

    pose_clean = re.sub(r"^sheet-", "", sheet_path.stem, flags=re.IGNORECASE)
    ds = {
        "id": slugify(title, "sheet"),
        "kind": "images",
        "title": title,
        "subtitle": subtitle or (f"{sheet_path.name} ({w}×{h} overview)" if len(panels) == 1 else f"{sheet_path.name} ({len(panels)} panels)"),
        "panels": panels,
        "notes": [],
        "_source_keys": [k for k in [sheet_path.name, sheet_path.stem, pose_clean, rel_key, title] if k],
    }
    return ds, total_bytes


def pack_stills(
    title: str,
    subtitle: str,
    items: list[tuple[str, Path]],
    max_width: int,
    quality: int,
    source_keys: list[str] | None = None,
) -> tuple[dict, int]:
    panels = []
    total_bytes = 0
    for lbl, path in items:
        im = Image.open(path)
        uri, pw, ph, sz = encode_webp_uri(im, max_width, quality)
        total_bytes += sz
        panels.append({"label": lbl, "w": pw, "h": ph, "src": uri, "_source_file": path.name})
    ds = {
        "id": slugify(title, "stills"),
        "kind": "images",
        "title": title,
        "subtitle": subtitle or f"{len(panels)} stills",
        "panels": panels,
        "notes": [],
        "_source_keys": list(source_keys or [title]),
    }
    return ds, total_bytes


def pretty_title_from_sheet(dir_name: str, sheet_stem: str) -> str:
    prefix = re.sub(r"^look-", "", dir_name, flags=re.IGNORECASE)
    pose = re.sub(r"^sheet-", "", sheet_stem, flags=re.IGNORECASE)
    if prefix.lower() == "look":
        return f"Overview · {pose}" if len(pose) > 0 else "Overview Sheet"
    return f"{prefix} · {pose}" if pose else prefix


def discover_pose_groups(poses_dir: Path, bench_order: list[str]) -> list[tuple[str, list[tuple[str, Path]]]]:
    """Group <pose>.png with sibling <pose>-<variant>.png files (e.g. -levels.png)."""
    pngs = sorted(poses_dir.glob("*.png"))
    if not pngs:
        return []

    by_stem = {p.stem: p for p in pngs}
    assigned: set[str] = set()
    groups: list[tuple[str, list[tuple[str, Path]]]] = []

    # Candidate base stems: bench.txt order first, then any stem without a known parent stem
    ordered_bases: list[str] = []
    for b in bench_order:
        if b in by_stem and b not in ordered_bases:
            ordered_bases.append(b)
    for stem in sorted(by_stem.keys()):
        if stem in ordered_bases:
            continue
        # If stem is "<existing_base>-<suffix>", skip it as a base
        is_child = any(stem.startswith(base + "-") for base in by_stem.keys() if base != stem)
        if not is_child:
            ordered_bases.append(stem)

    for base in ordered_bases:
        items: list[tuple[str, Path]] = []
        if base in by_stem:
            items.append(("RENDER", by_stem[base]))
            assigned.add(base)
        children = sorted(
            [s for s in by_stem.keys() if s.startswith(base + "-") and s not in assigned]
        )
        for ch in children:
            suffix = ch[len(base) + 1 :]
            lbl = "LOD LEVELS" if suffix == "levels" else suffix.replace("-", " ").replace("_", " ").upper()
            items.append((lbl, by_stem[ch]))
            assigned.add(ch)
        if items:
            groups.append((base, items))

    # Any unassigned leftovers
    for stem in sorted(by_stem.keys()):
        if stem not in assigned:
            groups.append((stem, [(stem.upper(), by_stem[stem])]))

    return groups


def discover_context_files(look_dir: Path) -> list[tuple[Path, str]]:
    """Collect look-review.md, index.md, index-*.md in deterministic priority order."""
    found: list[tuple[Path, str]] = []
    seen: set[Path] = set()

    def _add(p: Path) -> None:
        rp = p.resolve()
        if p.is_file() and rp not in seen:
            seen.add(rp)
            try:
                rel = p.relative_to(look_dir).as_posix()
            except ValueError:
                rel = p.name
            found.append((p, rel))

    _add(look_dir / "look-review.md")
    _add(look_dir / "index.md")
    for p in sorted(look_dir.glob("index-*.md")):
        _add(p)
    return found


def scan_look_dir(
    look_dir: Path,
    max_width: int,
    quality: int,
    recursive: bool = False,
) -> tuple[list[dict], list[dict], int]:
    """Scan a look directory for sheets, pose pairs, crops, and markdown context docs."""
    datasets: list[dict] = []
    context_docs: list[dict] = []
    total_bytes = 0

    for md_path, rel_label in discover_context_files(look_dir):
        context_docs.append(parse_context_markdown(md_path, rel_label))

    bench_rows, bench_doc = parse_bench_txt(look_dir / "poses" / "bench.txt")
    bench_by_pose = {r["pose"]: r for r in bench_rows if r.get("pose")}
    bench_order = [r["pose"] for r in bench_rows if r.get("pose")]
    if bench_doc:
        context_docs.append(bench_doc)

    # 1. Top-level sheet-*.png
    sheets = sorted(look_dir.glob("sheet-*.png"))
    overview_datasets: list[dict] = []
    strip_datasets: list[dict] = []
    for sheet in sheets:
        pose_key = re.sub(r"^sheet-", "", sheet.stem).split("-")[0]
        index_md = look_dir / f"index-{pose_key}.md"
        if not index_md.is_file():
            candidates = sorted(look_dir.glob("index*.md"))
            index_md = candidates[0] if candidates else index_md
        variants, summary = parse_index_md(index_md, sheet.name)

        im = Image.open(sheet)
        w, h = im.size
        is_strip = (w / max(1, h)) >= 2.0
        if not is_strip:
            title = "Overview Sheet" if len(sheets) == 1 else pretty_title_from_sheet(look_dir.name, sheet.stem)
            ds, sz = pack_sheet(sheet, title, summary, max_width, quality, variants=variants, rel_key=sheet.name)
            overview_datasets.append(ds)
        else:
            title = pretty_title_from_sheet(look_dir.name, sheet.stem)
            ds, sz = pack_sheet(sheet, title, summary, max_width, quality, variants=variants, rel_key=sheet.name)
            strip_datasets.append(ds)
        total_bytes += sz

    datasets.extend(overview_datasets)
    datasets.extend(strip_datasets)

    # 2. poses/ paired views (<pose>.png + <pose>-levels.png, etc.)
    poses_dir = look_dir / "poses"
    if poses_dir.is_dir():
        for pose_name, items in discover_pose_groups(poses_dir, bench_order):
            row = bench_by_pose.get(pose_name)
            sub = bench_row_subtitle(row) if row else f"{len(items)} views from poses/"
            ds, sz = pack_stills(
                pose_name,
                sub,
                items,
                max_width,
                quality,
                source_keys=[pose_name, f"poses/{pose_name}.png"],
            )
            if row:
                ds["notes"].append(bench_row_note(row))
            datasets.append(ds)
            total_bytes += sz

    # 3. Standalone crops & non-sheet PNGs in root
    root_pngs = sorted([p for p in look_dir.glob("*.png") if not p.name.startswith("sheet-")])
    crop_pngs = [p for p in root_pngs if p.name.lower().startswith("crop")]
    other_pngs = [p for p in root_pngs if not p.name.lower().startswith("crop")]

    if crop_pngs:
        items = [(p.stem.replace("-", " ").replace("_", " ").upper(), p) for p in crop_pngs]
        ds, sz = pack_stills(
            "Findings Crops",
            f"{len(crop_pngs)} close-up crop(s)",
            items,
            max_width,
            quality,
            source_keys=["crops"] + [p.name for p in crop_pngs],
        )
        ds["id"] = "crops"
        datasets.append(ds)
        total_bytes += sz

    if other_pngs:
        items = [(p.stem.replace("-", " ").replace("_", " ").upper(), p) for p in other_pngs]
        title = re.sub(r"^look-", "", look_dir.name, flags=re.IGNORECASE)
        ds, sz = pack_stills(title, f"{len(items)} frames from {look_dir.name}", items, max_width, quality)
        datasets.append(ds)
        total_bytes += sz
    elif not datasets and (look_dir / "fix").is_dir():
        fix_pngs = sorted((look_dir / "fix").glob("*.png"))
        if fix_pngs:
            items = [(p.stem.replace("-", " ").replace("_", " ").upper(), p) for p in fix_pngs]
            title = re.sub(r"^look-", "", look_dir.name, flags=re.IGNORECASE)
            ds, sz = pack_stills(title, f"{len(items)} frames from {look_dir.name}/fix", items, max_width, quality)
            datasets.append(ds)
            total_bytes += sz

    # 4. Nested subdirectories (when --recursive or no top-level images found)
    if recursive or not datasets:
        sub_sheets = sorted(look_dir.rglob("sheet-*.png"))
        for sheet in sub_sheets:
            if sheet.parent == look_dir:
                continue
            rel_dir = sheet.parent.relative_to(look_dir).as_posix()
            rel_file = sheet.relative_to(look_dir).as_posix()
            local_index = sheet.parent / "index.md"
            if not local_index.is_file():
                cands = sorted(sheet.parent.glob("index*.md"))
                local_index = cands[0] if cands else local_index
            variants, summary = parse_index_md(local_index)
            pose_part = re.sub(r"^sheet-", "", sheet.stem, flags=re.IGNORECASE)
            title = f"{rel_dir} · {pose_part}"
            ds, sz = pack_sheet(sheet, title, summary, max_width, quality, variants=variants, rel_key=rel_file)
            datasets.append(ds)
            total_bytes += sz

    return datasets, context_docs, total_bytes


# ---------------------------------------------------------------------------
# Cross-linking context notes -> image datasets & building trailing Summary
# ---------------------------------------------------------------------------

def token_matches_text(token: str, text: str) -> bool:
    if not token or not text:
        return False
    pattern = r"(?<![a-zA-Z0-9_-])" + re.escape(token.lower()) + r"(?![a-zA-Z0-9_-])"
    return re.search(pattern, text.lower()) is not None


def attach_context_and_summary(
    datasets: list[dict],
    context_docs: list[dict],
    explicit_notes: list[str],
    include_summary: bool,
) -> list[dict]:
    used_ids: set[str] = set()
    for ds in datasets:
        ds["id"] = ensure_unique_id(ds.get("id") or slugify(ds["title"]), used_ids)
        ds.setdefault("notes", [])

    # Index crop / file panels by filename (lowercase)
    file_to_panel: dict[str, tuple[dict, int, dict]] = {}
    for ds in datasets:
        for p_idx, p in enumerate(ds.get("panels", [])):
            sf = (p.get("_source_file") or "").lower()
            if sf and sf not in file_to_panel:
                file_to_panel[sf] = (ds, p_idx, p)

    all_findings: list[dict] = []
    all_variants: list[str] = []

    for doc in context_docs:
        for v in doc.get("variants", []):
            if v not in all_variants:
                all_variants.append(v)

        # 1. Findings rows -> attach to matching pose datasets & crop panels
        for f in doc.get("findings", []):
            pose_str = f.get("pose", "")
            crop_str = f.get("crop", "")

            # Match crops referenced by this finding
            crop_links: list[dict] = []
            matched_crop_panels: list[tuple[dict, int, dict]] = []
            for fname, (cds, p_idx, panel) in file_to_panel.items():
                if fname in crop_str.lower():
                    crop_links.append({"label": fname, "datasetId": cds["id"], "panelIdx": p_idx})
                    matched_crop_panels.append((cds, p_idx, panel))

            # Match pose datasets referenced by this finding
            pose_links: list[dict] = []
            matched_pose_ds: list[dict] = []
            for ds in datasets:
                if ds["id"] == "crops":
                    continue
                keys = ds.get("_source_keys") or [ds["title"]]
                if any(token_matches_text(k, pose_str) for k in keys) or token_matches_text(ds["id"], pose_str):
                    matched_pose_ds.append(ds)
                    pose_links.append({"label": ds["title"], "datasetId": ds["id"], "panelIdx": 0})

            badge_parts = []
            if f.get("num"):
                badge_parts.append(f"Finding #{f['num']}")
            if f.get("canon"):
                badge_parts.append(f["canon"])
            badge = " · ".join(badge_parts) or "Finding"

            meta_parts = []
            if f.get("box"):
                meta_parts.append(f"Box: {f['box']}")
            if f.get("ref"):
                meta_parts.append(f"Ref: {f['ref']}")
            meta = " · ".join(meta_parts)

            # Attach finding note to each matched pose dataset (insert findings before telemetry meta notes)
            for ds in matched_pose_ds:
                ds["hasFindings"] = True
                note_obj = {
                    "severity": "finding",
                    "badge": badge,
                    "body": f.get("mechanism") or pose_str,
                    "meta": meta,
                }
                if f.get("focusBox"):
                    note_obj["focusBox"] = f["focusBox"]
                if crop_links:
                    note_obj["links"] = crop_links
                # Insert findings ahead of pose telemetry meta notes
                insert_pos = next((idx for idx, n in enumerate(ds["notes"]) if n.get("severity") == "meta"), len(ds["notes"]))
                ds["notes"].insert(insert_pos, note_obj)

                # Enrich pose render panel label if finding names a view e.g. "(lighting view)"
                m_view = re.search(r"\(([^)]+view)\)", pose_str, flags=re.IGNORECASE)
                if m_view and ds["panels"] and ds["panels"][0]["label"] == "RENDER":
                    ds["panels"][0]["label"] = m_view.group(1).strip().upper()

            # Attach finding note onto matched crop panels (per-image note!)
            for cds, p_idx, panel in matched_crop_panels:
                cds["hasFindings"] = True
                line = f"{badge}: {f.get('mechanism', '')}"
                if panel.get("note"):
                    panel["note"] = panel["note"] + " | " + line
                else:
                    panel["note"] = line
                if meta and not panel.get("meta"):
                    panel["meta"] = f"Pose: {pose_str} · {meta}"
                if pose_links and not panel.get("linkDatasetId"):
                    panel["linkDatasetId"] = pose_links[0]["datasetId"]
                    panel["linkPanelIdx"] = pose_links[0]["panelIdx"]
                    panel["linkLabel"] = pose_links[0]["label"]
                # Refine generic crop label e.g. "CROP 1" -> "CROP 1 · rough-near"
                if pose_links and "·" not in panel["label"]:
                    panel["label"] = f"{panel['label']} · {pose_links[0]['label']}"

            f_entry = dict(f)
            f_entry["poseLinks"] = pose_links
            f_entry["cropLinks"] = crop_links
            all_findings.append(f_entry)

        # 2. Clean-pose sentences -> attach clean status badge
        for pose_tok, sentence in doc.get("clean_poses", []):
            for ds in datasets:
                if ds.get("hasFindings"):
                    continue
                if ds["id"].lower() == pose_tok.lower() or ds["title"].lower() == pose_tok.lower():
                    if not any(n.get("severity") == "clean" for n in ds["notes"]):
                        ds["notes"].insert(0, {
                            "severity": "clean",
                            "badge": "Review status · No canon finding",
                            "body": sentence,
                        })

        # 3. Sheet readings (e.g., index.md code blocks)
        for sheet_key, reading in doc.get("sheet_readings", {}).items():
            sk_low = sheet_key.lower()
            for ds in datasets:
                keys = [k.lower() for k in ds.get("_source_keys", [])]
                if sk_low in keys or any(k and sk_low.endswith("/" + k) for k in keys):
                    ds["notes"].append({
                        "severity": "reading",
                        "badge": f"Sheet reading ({doc['filename']})",
                        "body": reading,
                    })

        # 4. Sheet diff stats (e.g., index.md ## Sheets table)
        for stat_key, stat_val in doc.get("sheet_stats", {}).items():
            sk_low = stat_key.lower()
            for ds in datasets:
                keys = [k.lower() for k in ds.get("_source_keys", [])]
                if sk_low in keys or ds["title"].lower().endswith("· " + sk_low):
                    if not any(n.get("body") == stat_val for n in ds["notes"]):
                        ds["notes"].append({
                            "severity": "meta",
                            "badge": "Diff metrics",
                            "body": stat_val,
                        })

    # Attach overview summary note to Overview Sheet if present and we have findings
    for ds in datasets:
        if ds["title"].startswith("Overview") and all_findings and not ds["notes"]:
            affected = sorted({lk["label"] for f in all_findings for lk in f.get("poseLinks", [])})
            ds["notes"].append({
                "severity": "reading",
                "badge": f"Bench overview · {len(all_findings)} finding(s)",
                "body": (
                    f"Affected poses: {', '.join(affected)}." if affected else f"{len(all_findings)} finding(s) recorded in review notes."
                ) + " Select individual poses in the tabs above to flip/wipe against LOD levels, or open Review Summary for full notes.",
            })

    # Explicit CLI --note "target|note text"
    for spec in explicit_notes:
        if "|" not in spec:
            continue
        target, body = spec.split("|", 1)
        t_low = target.strip().lower()
        for ds in datasets:
            if t_low in ds["id"].lower() or t_low in ds["title"].lower() or t_low == "*":
                ds["notes"].append({
                    "severity": "reading",
                    "badge": "Note",
                    "body": body.strip(),
                })

    # Strip internal keys from image datasets/panels
    for ds in datasets:
        ds.pop("_source_keys", None)
        for p in ds.get("panels", []):
            p.pop("_source_file", None)

    # Append trailing Summary & Context tab when context docs exist
    if include_summary and context_docs:
        total_panels = sum(len(d.get("panels", [])) for d in datasets)
        flagged_views = sum(1 for d in datasets if d.get("hasFindings"))
        highlights = [
            {"label": "Image Views", "value": f"{len(datasets)} views · {total_panels} panels"},
            {
                "label": "Findings",
                "value": f"{len(all_findings)} ({flagged_views} flagged)" if all_findings else "None listed",
            },
            {
                "label": "Context Docs",
                "value": ", ".join(d["filename"] for d in context_docs[:3]) + ("…" if len(context_docs) > 3 else ""),
            },
        ]
        if all_variants:
            highlights.append({"label": "Variants", "value": " · ".join(all_variants[:5])})

        summary_ds = {
            "id": ensure_unique_id("review-summary", used_ids),
            "kind": "summary",
            "title": "Review Summary",
            "subtitle": "Context from " + " · ".join(d["filename"] for d in context_docs),
            "panels": [],
            "summary": {
                "highlights": highlights,
                "findings": all_findings,
                "docs": [
                    {
                        "filename": d["filename"],
                        "title": d["title"],
                        "html": d["html"],
                    }
                    for d in context_docs
                ],
            },
        }
        datasets.append(summary_ds)

    return datasets


# ---------------------------------------------------------------------------
# Main CLI
# ---------------------------------------------------------------------------

def main() -> None:
    ap = argparse.ArgumentParser(
        description="Pack look-compare sheets, pose pairs, crops, and markdown context into a single interactive HTML viewer."
    )
    ap.add_argument("--title", default="Look Comparison Viewer", help="Viewer header & HTML page title")
    ap.add_argument("--look-dir", action="append", default=[], help="Look directory to auto-discover sheets/poses/crops/context")
    ap.add_argument("--sheet", action="append", default=[], help="Explicit sheet: 'Title|Subtitle|path.png[|L1,L2,...]'")
    ap.add_argument("--pair", action="append", default=[], help="Explicit still set: 'Title|Subtitle|L1=p1|L2=p2[|...]'")
    ap.add_argument("--context-md", action="append", default=[], help="Additional markdown context file(s) to parse & summarize")
    ap.add_argument("--note", action="append", default=[], help="Explicit per-group note: 'dataset_match|Note text'")
    ap.add_argument("--recursive", action="store_true", help="Recursively discover sheet-*.png in nested subdirectories")
    ap.add_argument("--no-summary", action="store_true", help="Do not append the trailing Review Summary tab")
    ap.add_argument("--max-width", type=int, default=960, help="Max width per panel in px (default: 960)")
    ap.add_argument("--quality", type=int, default=90, help="WebP quality 1..100 (default: 90)")
    ap.add_argument("--template", default="", help="Optional custom template HTML path")
    ap.add_argument("--out", required=True, help="Output HTML file path")
    args = ap.parse_args()

    script_dir = Path(__file__).resolve().parent
    template_path = Path(args.template) if args.template else (script_dir.parent / "resources" / "viewer-template.html")
    template_html = template_path.read_text(encoding="utf-8")

    datasets: list[dict] = []
    context_docs: list[dict] = []
    seen_doc_paths: set[Path] = set()
    total_raw_bytes = 0

    for d in args.look_dir:
        look_path = Path(d)
        ds_list, docs, sz = scan_look_dir(look_path, args.max_width, args.quality, recursive=args.recursive)
        datasets.extend(ds_list)
        context_docs.extend(docs)
        total_raw_bytes += sz

    for md_str in args.context_md:
        p = Path(md_str)
        rp = p.resolve()
        if p.is_file() and rp not in seen_doc_paths:
            seen_doc_paths.add(rp)
            context_docs.append(parse_context_markdown(p, p.name))

    for spec in args.sheet:
        parts = spec.split("|")
        if len(parts) < 3:
            raise SystemExit(f"Invalid --sheet spec (need Title|Subtitle|path[|labels]): {spec}")
        title, subtitle, path_str = parts[0], parts[1], parts[2]
        explicit_labels = [x.strip() for x in parts[3].split(",") if x.strip()] if len(parts) >= 4 else None
        ds, sz = pack_sheet(Path(path_str), title, subtitle, args.max_width, args.quality, explicit_labels=explicit_labels)
        datasets.append(ds)
        total_raw_bytes += sz

    for spec in args.pair:
        parts = spec.split("|")
        if len(parts) < 4:
            raise SystemExit(f"Invalid --pair spec (need Title|Subtitle|L1=p1|L2=p2...): {spec}")
        title, subtitle = parts[0], parts[1]
        items: list[tuple[str, Path]] = []
        for entry in parts[2:]:
            if "=" not in entry:
                raise SystemExit(f"Invalid pair entry (expected Label=path): {entry}")
            lbl, path_str = entry.split("=", 1)
            items.append((lbl.strip(), Path(path_str.strip())))
        ds, sz = pack_stills(title, subtitle, items, args.max_width, args.quality)
        datasets.append(ds)
        total_raw_bytes += sz

    if not datasets:
        raise SystemExit("No datasets found. Pass at least one --look-dir, --sheet, or --pair.")

    datasets = attach_context_and_summary(
        datasets,
        context_docs,
        explicit_notes=args.note,
        include_summary=not args.no_summary,
    )

    payload_json = json.dumps(datasets, ensure_ascii=False).replace("</", "<\\/")
    out_html = template_html.replace("__PAGE_TITLE__", html.escape(args.title))
    if "/*__PAYLOAD__*/[]" not in out_html:
        raise SystemExit("Template missing /*__PAYLOAD__*/[] placeholder.")
    out_html = out_html.replace("/*__PAYLOAD__*/[]", payload_json, 1)

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(out_html, encoding="utf-8")

    img_datasets = [d for d in datasets if d.get("kind") != "summary"]
    summary_datasets = [d for d in datasets if d.get("kind") == "summary"]
    panel_count = sum(len(d["panels"]) for d in img_datasets)
    print(
        f"Packed {len(img_datasets)} image view(s) ({panel_count} panels) + "
        f"{len(summary_datasets)} summary tab ({len(context_docs)} doc(s)) -> {out_path}"
    )
    for d in img_datasets:
        p0 = d["panels"][0]
        n_notes = len(d.get("notes", []))
        flag = " [!]" if d.get("hasFindings") else ""
        print(f"  - {d['title']}: {len(d['panels'])} panels ({p0['w']}x{p0['h']} px), {n_notes} note(s){flag}")
    for d in summary_datasets:
        s = d.get("summary", {})
        print(f"  - {d['title']} [last tab]: {len(s.get('findings', []))} finding(s), {len(s.get('docs', []))} doc(s)")
    print(f"Raw WebP: {total_raw_bytes / 1024:.1f} KB | Final HTML: {len(out_html.encode('utf-8')) / 1024:.1f} KB")


if __name__ == "__main__":
    main()
