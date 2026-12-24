import sys, json, os, subprocess
import numpy as np
from PIL import Image, ImageDraw, ImageFont
src, crop, out = sys.argv[1], tuple(map(int, sys.argv[2].split(','))), sys.argv[3]
names = json.load(open(os.path.join(src, 'order.json')))
show = [('taau', 'Today: TAAU (2/3 res)'), ('w_kpn3', 'Learned filter (same input)'), ('native_taa', 'Native TAA (full res)'), ('reference', 'Reference (64 samples)')]
x0, y0, cw, ch = crop
n = len([f for f in os.listdir(src) if f.startswith('strip_')])
try: font = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', 22)
except Exception: font = ImageFont.load_default()
tmp = out + '_frames'; os.makedirs(tmp, exist_ok=True)
for t in range(n):
    im = Image.open(os.path.join(src, 'strip_%03d.png' % t))
    tiles = []
    for key, label in show:
        i = names.index(key)
        tile = im.crop((i * 640 + x0, y0, i * 640 + x0 + cw, y0 + ch)).resize((cw * 2, ch * 2), Image.NEAREST)
        d = ImageDraw.Draw(tile); d.rectangle((0, 0, cw * 2, 30), fill=(0, 0, 0)); d.text((8, 3), label, fill=(255, 255, 255), font=font)
        tiles.append(tile)
    W, H = cw * 2, ch * 2
    g = Image.new('RGB', (W * 2 + 4, H * 2 + 4), (255, 255, 255))
    for k, tile in enumerate(tiles): g.paste(tile, ((k % 2) * (W + 4), (k // 2) * (H + 4)))
    g.save(os.path.join(tmp, '%03d.png' % t))
    if t == n // 2: g.convert('RGB').save(out + '.jpg', quality=90)
subprocess.run(['ffmpeg', '-y', '-loglevel', 'error', '-stream_loop', '2', '-framerate', '20', '-i', os.path.join(tmp, '%03d.png'),
                '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-crf', '18', out + '.mp4'], check=True)
