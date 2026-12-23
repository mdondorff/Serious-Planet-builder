# SPIKE-169 (from SPIKE-167's variety sheet): columns = variants given by COLS env 'dir:label,dir:label', one row per pose (or crop).
# usage: r1-variety-sheet.py <stills dir> <out.jpg> <row>... ; row = pose[@x0,x1,y0,y1]=label|label|... (one per column)
import sys
from PIL import Image, ImageDraw

stills, out, rows = sys.argv[1], sys.argv[2], sys.argv[3:]
import os
cols = [tuple(c.split(':', 1)) for c in os.environ['COLS'].split(',')]
W = 853
panels = []
for r in rows:
    spec, label = r.split('=', 1)
    pose, reg = spec.split('@') if '@' in spec else (spec, None)
    line = []
    for v, name in cols:
        im = Image.open(f'{stills}/{v}/{pose}.png').convert('RGB')
        if reg:
            x0, x1, y0, y1 = map(int, reg.split(','))
            im = im.crop((x0, y0, x1, y1))
        im = im.resize((W, round(im.height * W / im.width)), Image.LANCZOS)
        d = ImageDraw.Draw(im)
        d.rectangle((0, 0, W, 18), fill=(0, 0, 0))
        d.text((6, 3), f'{name} | {pose}{" crop-3" if reg else ""} | {label.split("|")[[c[0] for c in cols].index(v)]}', fill=(255, 255, 0))
        line.append(im)
    panels.append(line)
H = sum(l[0].height for l in panels) + 6 * (len(panels) - 1)
sheet = Image.new('RGB', (len(cols) * (W + 6) - 6, H), (255, 255, 255))
y = 0
for line in panels:
    for i, im in enumerate(line):
        sheet.paste(im, (i * (W + 6), y))
    y += line[0].height + 6
sheet.save(out, quality=86)
print(out, sheet.size)
