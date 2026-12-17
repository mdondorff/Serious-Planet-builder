# SPIKE-166 round 2: the sheet a pose, five columns: main | r1 noise | r1 stamps | r2 noise | r2 stamps.
# Round 1's columns come from round 1's stills (binary 025537e1f, same poses), round 2's and main from the round-2 look-compare runs.
# Writes C:/DEV/SeriousPlanetData/tmp/sgt8-e3/sheet-r2/sheet-<place>-<pose>.png, index.md (with main r1 against main r2: pixel-equal or not),
# and the record's JPGs (3 x 2 grid, 960 a panel) into results/images/r2-<place>-<pose>.jpg.
import os, sys
from PIL import Image, ImageChops, ImageDraw
R1 = 'C:/DEV/SeriousPlanetData/tmp/sgt8-e3/sheet'
R2 = 'C:/DEV/Serious-Planet-Builder/.claude/worktrees/agent-a95d2b42a84d41efa/target/review/look-compare'
OUT = 'C:/DEV/SeriousPlanetData/tmp/sgt8-e3/sheet-r2'
IMG = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'images')
os.makedirs(OUT, exist_ok=True)
places = sys.argv[1:] or ['alpine-f47911', 'alpine-f35510', 'hills', 'piedmont', 'coast']
lines = ['# SPIKE-166 round 2 sheet', '', 'Columns: main | r1 noise | r1 stamps | r2 noise | r2 stamps. main re-drawn with the round-2 binary and compared with round 1\'s main.', '', '| place | pose | main r1 = main r2 (pixels differing) |', '|---|---|---|']
for place in places:
    for pose in ['eye', 'm30', 'm300']:
        f1 = lambda v: f'{R1}/sgt8-e3-{place}/stills/{v}/{place}-{pose}.png'
        f2 = lambda v: f'{R2}/sgt8-e3r2-{place}/stills/{v}/{place}-{pose}.png'
        if not os.path.exists(f2('r2stamps')):
            continue
        paths = [f2('main'), f1('noise'), f1('stamps'), f2('r2noise'), f2('r2stamps')]
        labels = ['MAIN', 'R1 NOISE', 'R1 STAMPS', 'R2 NOISE', 'R2 STAMPS']
        ims = [Image.open(p).convert('RGB') for p in paths]
        diff = ImageChops.difference(Image.open(f1('main')).convert('RGB'), ims[0])
        ndiff = sum(1 for px in diff.getdata() if max(px) > 0)
        lines.append(f'| {place} | {pose} | {ndiff} |')
        w, h = ims[0].size
        sheet = Image.new('RGB', (w * 5, h + 24), (20, 20, 20))
        d = ImageDraw.Draw(sheet)
        for k, (im, lab) in enumerate(zip(ims, labels)):
            sheet.paste(im, (k * w, 24))
            d.text((k * w + 6, 6), lab, fill=(230, 230, 230))
        sheet.save(f'{OUT}/sheet-{place}-{pose}.png')
        pw, ph = 960, int(h * 960 / w)
        g = Image.new('RGB', (3 * pw, 2 * ph + 40), (20, 20, 20))
        d = ImageDraw.Draw(g)
        order = [(0, 0, 0), (1, 1, 0), (2, 2, 0), (3, 1, 1), (4, 2, 1)]
        for k, cx, cy in order:
            g.paste(ims[k].resize((pw, ph)), (cx * pw, cy * (ph + 20) + 20))
            d.text((cx * pw + 6, cy * (ph + 20) + 4), labels[k], fill=(230, 230, 230))
        q = 85
        while True:
            jp = f'{IMG}/r2-{place}-{pose}.jpg'
            g.save(jp, quality=q)
            if os.path.getsize(jp) < 900_000 or q < 50:
                break
            q -= 8
        print(place, pose, ndiff, os.path.getsize(jp))
open(f'{OUT}/index.md', 'w').write('\n'.join(lines) + '\n')
