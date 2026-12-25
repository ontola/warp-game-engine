"""Set the title on a portrait capture: the store cover (360x480) and icon (128x128).

    python tools/make_cover.py CAPTURE.png [--face X,Y,SIZE]

CAPTURE is a 3:4 picture from capture_store_cut.py (assets/gamenight/README.md
has the command). --face is the icon's square, as parts of the capture's width.
"""
import argparse
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

GAME = Path(__file__).resolve().parents[1]
FONT = GAME.parents[1] / 'engine/assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf'
OUT = GAME / 'assets/gamenight'
SCALE = 3  # Drawn large, then reduced.
W, H = 360 * SCALE, 480 * SCALE

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument('capture', type=Path)
p.add_argument('--face', default='0.28,0.42,0.44')
args = p.parse_args()

art = Image.open(args.capture).convert('RGB').resize((W, H), Image.LANCZOS)
# A darker top, so the title reads against bright leaves.
shade = Image.new('L', (1, H))
for y in range(H): shade.putpixel((0, y), int(60 * max(0.0, 1 - y / (0.42 * H))))
cover = Image.composite(Image.new('RGB', (W, H), (24, 16, 12)), art, shade.resize((W, H)))

title = Image.new('RGBA', (W, H))
draw = ImageDraw.Draw(title)
def line(text, top, width, fill):
    size = 40
    while draw.textlength(text, ImageFont.truetype(FONT, size + 2)) < width: size += 2
    font = ImageFont.truetype(FONT, size)
    box = draw.textbbox((0, 0), text, font)
    at = ((W - box[2] - box[0]) / 2, top - box[1])
    draw.text(at, text, font=font, fill=fill, stroke_width=4 * SCALE, stroke_fill=(32, 20, 14))
    draw.text(at, text, font=font, fill=fill)
    return top + box[3] - box[1]
bottom = line('DOWNHILL', 26 * SCALE, 0.80 * W, (250, 242, 222))
line('RUSH', bottom + 9 * SCALE, 0.52 * W, (255, 117, 71))
title = title.rotate(5, Image.BICUBIC, center=(W / 2, 90 * SCALE))
shadow = Image.new('RGBA', (W, H), (0, 0, 0, 0))
shadow.putalpha(title.getchannel('A').filter(ImageFilter.GaussianBlur(5 * SCALE)).point(lambda a: a * 6 // 10))
cover.paste(shadow, (0, 3 * SCALE), shadow)
cover.paste(title, (0, 0), title)
OUT.mkdir(parents=True, exist_ok=True)
cover.resize((360, 480), Image.LANCZOS).save(OUT / 'cover.png')

x, y, s = (float(v) * W for v in args.face.split(','))
art.crop((round(x), round(y), round(x + s), round(y + s))).resize((128, 128), Image.LANCZOS).save(OUT / 'icon.png')
