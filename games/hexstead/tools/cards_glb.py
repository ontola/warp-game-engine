#!/usr/bin/env python3
"""The 3D cards (assets/cards/*.glb, 1 m tall, lying face up) and the phone's
WebP pictures from the faces that make_cards.js drew. The card model and the
glb writer are those of Pocket Aces.

    python3 games/hexstead/tools/cards_glb.py FACES
"""
import glob, os, sys
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "pocket-aces", "tools"))
import make_assets as aces

faces = sys.argv[1]
aces.CARD_W, aces.CARD_H, aces.CARD_T = 512 / 716, 1.0, 0.018
RADIUS = 42 / 716
rounded = aces.rounded_rect
aces.rounded_rect = lambda w, h, r, seg=6: rounded(w, h, RADIUS, seg)

back = Image.open(os.path.join(faces, "back.png")).convert("RGB")
for good in ["timber", "clay", "wool", "grain", "ore"]:
    face = Image.open(os.path.join(faces, f"{good}.png")).convert("RGB")
    # Matte, darker and with more contrast than on the phone: these hang in
    # full sun with the whole sky on them.
    face, sunlit = [img.point([round(255 * (v / 255) ** 1.55) for v in range(256)] * 3) for img in (face, back)]
    mesh = aces.card_mesh(face, sunlit)
    for part in mesh.parts: part[4].update(rough=0.95, color=(0.72, 0.72, 0.72))
    size = aces.write_glb(os.path.join(HERE, "..", "assets", "cards", f"{good}.glb"), mesh)
    print(good, size // 1024, "KB")
for path in glob.glob(os.path.join(faces, "phone-*.png")):
    img = Image.open(path)
    if img.width == 512: img = img.resize((300, 420), Image.LANCZOS)
    name = os.path.basename(path)[len("phone-"):-4]
    img.save(os.path.join(HERE, "..", "phone", "art", f"{name}.webp"), quality=84, method=6)
