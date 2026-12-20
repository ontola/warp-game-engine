#!/usr/bin/env python3
"""Pocket Aces models: the 52 cards and the back, chips, the table, the lamp,
the room's floor, walls and paintings. Writes .glb files into ../assets.

    python3 games/pocket-aces/tools/make_assets.py

Everything is drawn here (PIL + numpy), nothing is downloaded. Rerun after a
change and commit the assets; the game only reads the .glb files.
"""
import io, json, math, os, struct, sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "assets")
SERIF = "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf"
SANS = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"

# ---------------------------------------------------------------- glb writer

class Mesh:
    def __init__(self):
        self.parts = []  # (positions, normals, uvs, indices, material)

    def add(self, pos, nor, uv, idx, mat):
        self.parts.append((np.asarray(pos, np.float32), np.asarray(nor, np.float32), np.asarray(uv, np.float32), np.asarray(idx, np.uint32), mat))


def png_bytes(img):
    b = io.BytesIO()
    img.save(b, "PNG")
    return b.getvalue()


def write_glb(path, mesh):
    """mesh.parts' materials: dict(color, rough, metal, texture(PIL), emissive)."""
    blob = bytearray()
    views, accessors, materials, textures, images = [], [], [], [], []
    mat_index = {}

    def view(data, target=None):
        while len(blob) % 4: blob.append(0)
        off = len(blob)
        blob.extend(data)
        v = {"buffer": 0, "byteOffset": off, "byteLength": len(data)}
        if target: v["target"] = target
        views.append(v)
        return len(views) - 1

    def accessor(arr, kind, comp, target):
        v = view(arr.tobytes(), target)
        a = {"bufferView": v, "componentType": comp, "count": int(arr.shape[0]), "type": kind}
        if kind == "VEC3":
            a["min"] = arr.min(0).tolist(); a["max"] = arr.max(0).tolist()
        accessors.append(a)
        return len(accessors) - 1

    prims = []
    for pos, nor, uv, idx, mat in mesh.parts:
        key = id(mat)
        if key not in mat_index:
            m = {"pbrMetallicRoughness": {"baseColorFactor": list(mat.get("color", (1, 1, 1))) + [1.0],
                                          "metallicFactor": mat.get("metal", 0.0), "roughnessFactor": mat.get("rough", 0.6)},
                 "name": mat.get("name", "m")}
            if "texture" in mat:
                images.append({"bufferView": view(png_bytes(mat["texture"])), "mimeType": "image/png"})
                textures.append({"source": len(images) - 1})
                m["pbrMetallicRoughness"]["baseColorTexture"] = {"index": len(textures) - 1}
            if "emissive" in mat:
                m["emissiveFactor"] = list(mat["emissive"])
            materials.append(m)
            mat_index[key] = len(materials) - 1
        prims.append({"attributes": {"POSITION": accessor(pos, "VEC3", 5126, 34962), "NORMAL": accessor(nor, "VEC3", 5126, 34962),
                                     "TEXCOORD_0": accessor(uv, "VEC2", 5126, 34962)},
                      "indices": accessor(idx, "SCALAR", 5125, 34963), "material": mat_index[key]})
    gltf = {"asset": {"version": "2.0", "generator": "pocket-aces make_assets.py"}, "scene": 0, "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0}], "meshes": [{"primitives": prims}], "materials": materials, "accessors": accessors,
            "bufferViews": views, "buffers": [{"byteLength": len(blob)}]}
    if images:
        gltf["images"] = images; gltf["textures"] = textures
        gltf["samplers"] = [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]
        for t in textures: t["sampler"] = 0
    js = json.dumps(gltf, separators=(",", ":")).encode()
    while len(js) % 4: js += b" "
    while len(blob) % 4: blob.append(0)
    out = struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(js) + 8 + len(blob))
    out += struct.pack("<II", len(js), 0x4E4F534A) + js + struct.pack("<II", len(blob), 0x004E4942) + bytes(blob)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f: f.write(out)
    return len(out)

# ------------------------------------------------------------- mesh helpers

def quad_grid(corner, du, dv, normal, uv0=(0, 0), uv1=(1, 1)):
    c = np.array(corner, float); du = np.array(du, float); dv = np.array(dv, float)
    pos = [c, c + du, c + du + dv, c + dv]
    uv = [(uv0[0], uv1[1]), (uv1[0], uv1[1]), (uv1[0], uv0[1]), (uv0[0], uv0[1])]
    return pos, [normal] * 4, uv, [0, 1, 2, 0, 2, 3]


def box(mesh, center, size, mat, uv_scale=None):
    cx, cy, cz = center; sx, sy, sz = (s / 2 for s in size)
    faces = [((1, 0, 0), (cx + sx, cy - sy, cz + sz), (0, 0, -2 * sz), (0, 2 * sy, 0)),
             ((-1, 0, 0), (cx - sx, cy - sy, cz - sz), (0, 0, 2 * sz), (0, 2 * sy, 0)),
             ((0, 1, 0), (cx - sx, cy + sy, cz + sz), (2 * sx, 0, 0), (0, 0, -2 * sz)),
             ((0, -1, 0), (cx - sx, cy - sy, cz - sz), (2 * sx, 0, 0), (0, 0, 2 * sz)),
             ((0, 0, 1), (cx - sx, cy - sy, cz + sz), (2 * sx, 0, 0), (0, 2 * sy, 0)),
             ((0, 0, -1), (cx + sx, cy - sy, cz - sz), (-2 * sx, 0, 0), (0, 2 * sy, 0))]
    for n, c, du, dv in faces:
        u1 = (np.linalg.norm(du) / uv_scale) if uv_scale else 1
        v1 = (np.linalg.norm(dv) / uv_scale) if uv_scale else 1
        p, nn, uv, idx = quad_grid(c, du, dv, n, (0, 0), (u1, v1))
        mesh.add(p, nn, uv, idx, mat)


def rounded_rect(w, h, r, seg=6):
    pts = []
    for cx, cy, a0 in [(w / 2 - r, h / 2 - r, 0), (-w / 2 + r, h / 2 - r, 90), (-w / 2 + r, -h / 2 + r, 180), (w / 2 - r, -h / 2 + r, 270)]:
        for k in range(seg + 1):
            a = math.radians(a0 + 90 * k / seg)
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def slab(mesh, outline, y0, y1, top_mat, bottom_mat, side_mat, uv_fn):
    """An extruded convex outline (x, z points, counter-clockwise seen from +Y)."""
    n = len(outline)
    cx = sum(p[0] for p in outline) / n; cz = sum(p[1] for p in outline) / n
    for y, mat, up in [(y1, top_mat, 1), (y0, bottom_mat, -1)]:
        pos = [(cx, y, cz)] + [(x, y, z) for x, z in outline]
        uv = [uv_fn(cx, cz, up)] + [uv_fn(x, z, up) for x, z in outline]
        idx = []
        for i in range(n):
            a, b = 1 + i, 1 + (i + 1) % n
            idx += [0, b, a] if up > 0 else [0, a, b]
        mesh.add(pos, [(0, up, 0)] * (n + 1), uv, idx, mat)
    pos, nor, uv, idx = [], [], [], []
    for i in range(n):
        (x0, z0), (x1, z1) = outline[i], outline[(i + 1) % n]
        dx, dz = x1 - x0, z1 - z0; l = math.hypot(dx, dz) or 1
        nn = (dz / l, 0, -dx / l)
        k = len(pos)
        pos += [(x0, y0, z0), (x1, y0, z1), (x1, y1, z1), (x0, y1, z0)]
        nor += [nn] * 4
        uv += [(0.02, 0.02)] * 4
        idx += [k, k + 2, k + 1, k, k + 3, k + 2]
    mesh.add(pos, nor, uv, idx, side_mat)

# ------------------------------------------------------------------ textures

RED = (182, 22, 40); INK = (24, 24, 34); PAPER = (250, 247, 238)


def suit_shape(d, suit, cx, cy, s, color):
    """Draw a suit symbol of height s centred at cx, cy."""
    if suit == 1:  # diamond
        d.polygon([(cx, cy - s / 2), (cx + s * 0.36, cy), (cx, cy + s / 2), (cx - s * 0.36, cy)], fill=color)
    elif suit == 2:  # heart
        r = s * 0.27
        d.ellipse([cx - 2 * r, cy - s * 0.42, cx, cy - s * 0.42 + 2 * r], fill=color)
        d.ellipse([cx, cy - s * 0.42, cx + 2 * r, cy - s * 0.42 + 2 * r], fill=color)
        d.polygon([(cx - 2 * r + r * 0.12, cy - s * 0.42 + r * 1.35), (cx + 2 * r - r * 0.12, cy - s * 0.42 + r * 1.35), (cx, cy + s / 2)], fill=color)
    elif suit == 3:  # spade
        r = s * 0.25
        d.polygon([(cx, cy - s / 2), (cx + 2 * r, cy + s * 0.08), (cx - 2 * r, cy + s * 0.08)], fill=color)
        d.ellipse([cx - 2 * r, cy - s * 0.12, cx, cy - s * 0.12 + 2 * r], fill=color)
        d.ellipse([cx, cy - s * 0.12, cx + 2 * r, cy - s * 0.12 + 2 * r], fill=color)
        d.polygon([(cx, cy + s * 0.1), (cx + s * 0.16, cy + s / 2), (cx - s * 0.16, cy + s / 2)], fill=color)
    else:  # club
        r = s * 0.2
        for ox, oy in [(0, -s * 0.24), (-s * 0.22, s * 0.04), (s * 0.22, s * 0.04)]:
            d.ellipse([cx + ox - r, cy + oy - r, cx + ox + r, cy + oy + r], fill=color)
        d.rectangle([cx - r * 0.4, cy - s * 0.1, cx + r * 0.4, cy + s * 0.16], fill=color)
        d.polygon([(cx, cy + s * 0.05), (cx + s * 0.16, cy + s / 2), (cx - s * 0.16, cy + s / 2)], fill=color)


PIPS = {  # (x, y) in a 3 x 7 grid, as on printed cards
    0: [(1, 0), (1, 6)], 1: [(1, 0), (1, 3), (1, 6)], 2: [(0, 0), (2, 0), (0, 6), (2, 6)],
    3: [(0, 0), (2, 0), (1, 3), (0, 6), (2, 6)], 4: [(0, 0), (2, 0), (0, 3), (2, 3), (0, 6), (2, 6)],
    5: [(0, 0), (2, 0), (1, 1.5), (0, 3), (2, 3), (0, 6), (2, 6)],
    6: [(0, 0), (2, 0), (1, 1.5), (0, 3), (2, 3), (1, 4.5), (0, 6), (2, 6)],
    7: [(0, 0), (2, 0), (0, 2), (2, 2), (1, 1), (0, 4), (2, 4), (0, 6), (2, 6)],
    8: [(0, 0), (2, 0), (0, 2), (2, 2), (1, 1), (0, 4), (2, 4), (1, 5), (0, 6), (2, 6)],
}
RANKS = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A"]
CW, CH = 320, 448


def card_face(card):
    rank, suit = card % 13, card // 13
    color = RED if suit in (1, 2) else INK
    img = Image.new("RGB", (CW, CH), PAPER)
    d = ImageDraw.Draw(img)
    # Paper grain, very light.
    noise = (np.random.default_rng(card).normal(0, 2.2, (CH, CW, 1))).astype(np.int16)
    arr = np.clip(np.asarray(img, np.int16) + noise, 0, 255).astype(np.uint8)
    img = Image.fromarray(arr); d = ImageDraw.Draw(img)
    font = ImageFont.truetype(SERIF, 60 if rank != 8 else 48)
    label = RANKS[rank]
    for flip in (False, True):
        layer = Image.new("RGBA", (CW, CH), (0, 0, 0, 0)); ld = ImageDraw.Draw(layer)
        w = ld.textlength(label, font=font)
        ld.text((38 - w / 2, 14), label, font=font, fill=color + (255,))
        suit_shape(ld, suit, 38, 104, 40, color + (255,))
        if flip: layer = layer.rotate(180)
        img.paste(layer, (0, 0), layer)
    d = ImageDraw.Draw(img)
    if rank <= 8:
        x0, x1, y0, y1 = 112, 208, 76, 372
        for gx, gy in PIPS[rank]:
            x = x0 + (x1 - x0) * gx / 2; y = y0 + (y1 - y0) * gy / 6
            layer = Image.new("RGBA", (CW, CH), (0, 0, 0, 0))
            suit_shape(ImageDraw.Draw(layer), suit, x, y, 56, color + (255,))
            if gy > 3: layer = layer.rotate(180, center=(x, y))
            img.paste(layer, (0, 0), layer)
    elif rank == 12:
        suit_shape(d, suit, CW / 2, CH / 2, 150, color)
    else:  # court: a framed panel with the letter and the suit
        gold = (196, 150, 64)
        d.rounded_rectangle([86, 64, CW - 86, CH - 64], 14, outline=color, width=4)
        d.rounded_rectangle([96, 74, CW - 96, CH - 74], 10, fill=(244, 232, 205), outline=gold, width=3)
        big = ImageFont.truetype(SERIF, 150)
        w = d.textlength(label, font=big)
        d.text((CW / 2 - w / 2, CH / 2 - 120), label, font=big, fill=color)
        suit_shape(d, suit, CW / 2, CH / 2 + 92, 70, color)
        crown = [(CW / 2 - 46, 120), (CW / 2 - 30, 92), (CW / 2 - 12, 112), (CW / 2, 84), (CW / 2 + 12, 112), (CW / 2 + 30, 92), (CW / 2 + 46, 120)]
        if rank == 11: d.polygon(crown, fill=gold)
    return img


def card_back():
    img = Image.new("RGB", (CW, CH), PAPER)
    d = ImageDraw.Draw(img)
    gold = (214, 168, 80)
    lattice = Image.new("RGB", (CW, CH), (110, 18, 32))
    ld = ImageDraw.Draw(lattice)
    for k in range(-CH, CW + CH, 22):
        ld.line([(k, 0), (k + CH, CH)], fill=(132, 30, 44), width=3)
        ld.line([(k, CH), (k + CH, 0)], fill=(132, 30, 44), width=3)
    mask = Image.new("L", (CW, CH), 0)
    ImageDraw.Draw(mask).rounded_rectangle([14, 14, CW - 14, CH - 14], 16, fill=255)
    img.paste(lattice, (0, 0), mask)
    d.rounded_rectangle([14, 14, CW - 14, CH - 14], 16, outline=gold, width=4)
    d.rounded_rectangle([28, 28, CW - 28, CH - 28], 10, outline=gold, width=2)
    d.ellipse([CW / 2 - 52, CH / 2 - 52, CW / 2 + 52, CH / 2 + 52], fill=(110, 18, 32), outline=gold, width=4)
    suit_shape(d, 3, CW / 2, CH / 2, 60, gold)
    # Keep the paper rim where the card's rounded edge is.
    return img


def chip_top(color, accent):
    s = 256
    img = Image.new("RGB", (s, s), color)
    d = ImageDraw.Draw(img)
    for k in range(6):
        a = math.radians(k * 60)
        cx, cy = s / 2 + math.cos(a) * 112, s / 2 + math.sin(a) * 112
        d.pieslice([s / 2 - 128, s / 2 - 128, s / 2 + 128, s / 2 + 128], k * 60 - 9, k * 60 + 9, fill=accent)
    d.ellipse([s / 2 - 92, s / 2 - 92, s / 2 + 92, s / 2 + 92], fill=color)
    d.ellipse([s / 2 - 84, s / 2 - 84, s / 2 + 84, s / 2 + 84], outline=accent, width=4)
    d.ellipse([s / 2 - 60, s / 2 - 60, s / 2 + 60, s / 2 + 60], fill=tuple(int(c * 0.86) for c in color))
    suit_shape(d, 3, s / 2, s / 2, 54, accent)
    return img


def chip_side(color, accent):
    img = Image.new("RGB", (256, 16), color)
    d = ImageDraw.Draw(img)
    for k in range(6):
        x = k * 256 / 6
        d.rectangle([x, 0, x + 14, 16], fill=accent)
    return img


def felt(w=2048, h=1100):
    rng = np.random.default_rng(3)
    base = np.array([18, 92, 66], np.float32)
    n = rng.normal(0, 1, (h // 4, w // 4)).astype(np.float32)
    n = np.asarray(Image.fromarray(((n * 20 + 128).clip(0, 255)).astype(np.uint8)).resize((w, h), Image.BILINEAR), np.float32) / 255 - 0.5
    fine = rng.normal(0, 1, (h, w)).astype(np.float32) * 0.035
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    vig = 1 - 0.28 * (((xx / w - 0.5) * 1.6) ** 2 + ((yy / h - 0.5) * 1.8) ** 2)
    img = base[None, None, :] * (vig * (1 + n * 0.18 + fine))[..., None]
    img = Image.fromarray(img.clip(0, 255).astype(np.uint8))
    d = ImageDraw.Draw(img)
    # The betting line: a thin gold stadium, and the name printed in the felt.
    gold = (178, 146, 74)
    m = 150
    d.rounded_rectangle([m, m, w - m, h - m], (h - 2 * m) // 2, outline=gold, width=6)
    d.rounded_rectangle([m + 18, m + 18, w - m - 18, h - m - 18], (h - 2 * m) // 2 - 18, outline=(26, 104, 76), width=3)
    font = ImageFont.truetype(SERIF, 92)
    text = "POCKET  ACES"
    tw = d.textlength(text, font=font)
    d.text((w / 2 - tw / 2, h / 2 + 150), text, font=font, fill=(24, 108, 78))
    suit_shape(d, 3, w / 2, h / 2 + 330, 70, (24, 108, 78))
    # Printed to read from the players' side (+z), not the dealer's.
    return img.rotate(180)


def herringbone(s=1024):
    rng = np.random.default_rng(9)
    img = Image.new("RGB", (s, s), (60, 36, 22))
    d = ImageDraw.Draw(img)
    pw, pl = 48, 192
    for row in range(-8, s // pw + 8):
        for col in range(-8, s // pl + 8):
            for k in range(2):
                tone = rng.uniform(0.75, 1.15)
                c = tuple(int(v * tone) for v in (122, 76, 44))
                ox = col * pl + row * pw; oy = row * pw * 2 - col * pl + k * pw
                if k == 0:
                    poly = [(ox, oy), (ox + pl, oy - pl + pl), (ox + pl, oy + pw), (ox, oy + pw)]
                    poly = [(ox, oy), (ox + pl, oy), (ox + pl, oy + pw), (ox, oy + pw)]
                else:
                    poly = [(ox, oy), (ox + pw, oy), (ox + pw, oy + pl), (ox, oy + pl)]
                d.polygon([(x % (2 * s) - s * 0 , y) for x, y in poly], fill=c, outline=(40, 24, 14))
    arr = np.asarray(img, np.float32)
    grain = np.asarray(Image.fromarray((rng.normal(128, 30, (s // 2, s * 2))).clip(0, 255).astype(np.uint8)).resize((s, s), Image.BILINEAR), np.float32) / 255 - 0.5
    arr = arr * (1 + grain[..., None] * 0.25)
    return Image.fromarray(arr.clip(0, 255).astype(np.uint8))


def planks(s=1024):
    """Straight oak planks, tiling (1 m of floor per texture)."""
    rng = np.random.default_rng(11)
    arr = np.zeros((s, s, 3), np.float32)
    rows = 8
    ph = s // rows
    for r in range(rows):
        x = int(rng.uniform(0, s))
        cuts = sorted([x % s, (x + s // 2 + int(rng.uniform(-80, 80))) % s])
        for seg in range(2):
            tone = rng.uniform(0.78, 1.12)
            base = np.array([118, 74, 42], np.float32) * tone
            a, b = cuts[seg], cuts[(seg + 1) % 2]
            cols = np.arange(s)
            mask = (cols >= a) & (cols < b) if a < b else (cols >= a) | (cols < b)
            arr[r * ph:(r + 1) * ph, mask] = base
        arr[r * ph:r * ph + 2] *= 0.45
    grain = rng.normal(0, 1, (s // 8, s)).astype(np.float32)
    grain = np.asarray(Image.fromarray(((grain * 25 + 128).clip(0, 255)).astype(np.uint8)).resize((s, s), Image.BILINEAR), np.float32) / 255 - 0.5
    arr *= (1 + grain[..., None] * 0.35)
    return Image.fromarray(arr.clip(0, 255).astype(np.uint8))


def wallpaper(s=512):
    """Deep teal damask, tiling."""
    img = Image.new("RGB", (s, s), (22, 48, 52))
    d = ImageDraw.Draw(img)
    c = (30, 62, 66)
    for ox, oy in [(0, 0), (s // 2, s // 2), (s, 0), (0, s), (s, s)]:
        d.ellipse([ox - 70, oy - 110, ox + 70, oy + 110], outline=c, width=10)
        d.ellipse([ox - 26, oy - 40, ox + 26, oy + 40], fill=c)
        for k in (-1, 1):
            d.arc([ox - 150 * k - 60, oy - 60, ox - 150 * k + 60, oy + 60], 0, 360, fill=c, width=6)
    for x in range(0, s, 64):
        d.line([(x, 0), (x, s)], fill=(26, 54, 58), width=2)
    return img.filter(ImageFilter.GaussianBlur(1.2))


def painting(seed, w=512, h=384):
    """A moody landscape in oils: sky, hills, a lake at dusk."""
    rng = np.random.default_rng(seed)
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32) / h
    top = np.array(rng.choice([[38, 46, 86], [70, 40, 60], [30, 60, 80]]), np.float32)
    glow = np.array(rng.choice([[236, 150, 80], [240, 190, 120], [220, 110, 90]]), np.float32)
    t = np.clip(yy / 0.62, 0, 1)[..., None]
    img = top * (1 - t) + glow * t
    for k in range(3):
        base = 0.45 + 0.1 * k + 0.05 * rng.normal()
        ridge = base + 0.06 * np.sin(xx * (3 + k * 2) + rng.uniform(0, 6)) + 0.03 * np.sin(xx * 11 + k)
        m = yy > ridge
        img[m] = img[m] * 0.25 + np.array([20 + 10 * k, 28 + 8 * k, 26], np.float32) * 0.75
    lake = yy > 0.8
    img[lake] = img[lake] * 0.5 + glow * 0.25
    img += rng.normal(0, 6, img.shape)
    pic = Image.fromarray(img.clip(0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(1.5))
    frame = Image.new("RGB", (w + 64, h + 64), (150, 110, 46))
    d = ImageDraw.Draw(frame)
    d.rectangle([10, 10, w + 53, h + 53], outline=(206, 160, 76), width=6)
    d.rectangle([24, 24, w + 39, h + 39], fill=(60, 40, 18))
    frame.paste(pic, (32, 32))
    return frame

# ------------------------------------------------------------------- models

CARD_W, CARD_H, CARD_T = 0.08, 0.112, 0.0009


def card_mesh(face_img, back_img):
    mesh = Mesh()
    face = {"name": "face", "texture": face_img, "rough": 0.42}
    back = {"name": "back", "texture": back_img, "rough": 0.42}
    edge = {"name": "edge", "color": (0.94, 0.92, 0.86), "rough": 0.6}
    outline = [(x, z) for x, z in rounded_rect(CARD_W, CARD_H, 0.0065)]
    # Face up (+Y): u along x, v along -z so the card reads from +z.
    def uv(x, z, up):
        u = x / CARD_W + 0.5
        v = 0.5 - z / CARD_H if up > 0 else 0.5 - z / CARD_H
        return (u if up > 0 else 1 - u, 1 - v)
    slab(mesh, outline, -CARD_T / 2, CARD_T / 2, face, back, edge, uv)
    return mesh


def chip_mesh(color, accent, r=0.021, h=0.0036, seg=32):
    mesh = Mesh()
    top = {"name": "top", "texture": chip_top(color, accent), "rough": 0.35}
    side = {"name": "side", "texture": chip_side(color, accent), "rough": 0.4}
    ring = [(r * math.cos(2 * math.pi * k / seg), r * math.sin(2 * math.pi * k / seg)) for k in range(seg)]
    for y, up in [(h / 2, 1), (-h / 2, -1)]:
        pos = [(0, y, 0)] + [(x, y, z) for x, z in ring]
        uv = [(0.5, 0.5)] + [(0.5 + x / (2 * r), 0.5 + z / (2 * r)) for x, z in ring]
        idx = []
        for i in range(seg):
            a, b = 1 + i, 1 + (i + 1) % seg
            idx += [0, b, a] if up > 0 else [0, a, b]
        mesh.add(pos, [(0, up, 0)] * (seg + 1), uv, idx, top)
    pos, nor, uv, idx = [], [], [], []
    for i in range(seg + 1):
        a = 2 * math.pi * i / seg
        x, z = r * math.cos(a), r * math.sin(a)
        pos += [(x, -h / 2, z), (x, h / 2, z)]
        nor += [(math.cos(a), 0, math.sin(a))] * 2
        uv += [(i / seg, 1), (i / seg, 0)]
    for i in range(seg):
        k = 2 * i
        idx += [k, k + 1, k + 3, k, k + 3, k + 2]
    mesh.add(pos, nor, uv, idx, side)
    return mesh


# The table: a stadium (two half circles joined by straight sides).
TABLE_HALF = 0.62  # half the straight length, metres
TABLE_R = 0.70     # radius of the ends
FELT_Y = 0.76


def stadium(offset, n=96):
    """Points (x, z) and outward normals around the stadium grown by `offset`."""
    r = TABLE_R + offset
    pts, nors = [], []
    per = 2 * math.pi * r + 4 * TABLE_HALF
    for k in range(n):
        s = per * k / n
        if s < 2 * TABLE_HALF:  # near side, z = +r, x from -half to +half
            pts.append((-TABLE_HALF + s, r)); nors.append((0, 1))
        elif s < 2 * TABLE_HALF + math.pi * r:
            a = math.pi / 2 - (s - 2 * TABLE_HALF) / r
            pts.append((TABLE_HALF + r * math.cos(a), r * math.sin(a))); nors.append((math.cos(a), math.sin(a)))
        elif s < 4 * TABLE_HALF + math.pi * r:
            t = s - 2 * TABLE_HALF - math.pi * r
            pts.append((TABLE_HALF - t, -r)); nors.append((0, -1))
        else:
            a = -math.pi / 2 - (s - 4 * TABLE_HALF - math.pi * r) / r
            pts.append((-TABLE_HALF + r * math.cos(a), r * math.sin(a))); nors.append((math.cos(a), math.sin(a)))
    return pts, nors


def table_mesh():
    mesh = Mesh()
    felt_mat = {"name": "felt", "texture": felt(), "rough": 0.96}
    leather = {"name": "rail", "color": (0.20, 0.07, 0.06), "rough": 0.38}
    wood = {"name": "wood", "color": (0.28, 0.14, 0.07), "rough": 0.32}
    brass = {"name": "brass", "color": (0.62, 0.46, 0.24), "rough": 0.45, "metal": 0.6}
    dark = {"name": "base", "color": (0.06, 0.04, 0.03), "rough": 0.5}
    # Felt: a fan from the centre over the stadium.
    pts, nors = stadium(0.0, 128)
    L = 2 * (TABLE_HALF + TABLE_R); W = 2 * TABLE_R
    pos = [(0, FELT_Y, 0)] + [(x, FELT_Y, z) for x, z in pts]
    uv = [(0.5, 0.5)] + [(0.5 + x / L, 0.5 - z / W) for x, z in pts]
    idx = []
    for i in range(len(pts)):
        idx += [0, 1 + (i + 1) % len(pts), 1 + i]
    mesh.add(pos, [(0, 1, 0)] * len(pos), uv, idx, felt_mat)
    # Rail: a tube of a padded profile swept round the edge.
    prof = []
    rr = 0.075
    for k in range(17):
        a = math.pi * (-0.15 + 1.3 * k / 16)
        prof.append((0.06 + rr * math.cos(math.pi - a) * -1, FELT_Y + 0.03 + rr * 0.75 * math.sin(a), math.cos(math.pi - a) * -1, math.sin(a)))
    pts, nors = stadium(0.0, 128)
    pos, nor, uv, idx = [], [], [], []
    m = len(prof)
    for i, ((x, z), (nx, nz)) in enumerate(zip(pts, nors)):
        for j, (off, y, pn, py) in enumerate(prof):
            pos.append((x + nx * off, y, z + nz * off))
            l = math.hypot(pn, py) or 1
            nor.append((nx * pn / l, py / l, nz * pn / l))
            uv.append((i / 16, j / m))
    n = len(pts)
    for i in range(n):
        for j in range(m - 1):
            a = i * m + j; b = ((i + 1) % n) * m + j
            idx += [a, b, b + 1, a, b + 1, a + 1]
    mesh.add(pos, nor, uv, idx, leather)
    # Inner lip between felt and rail, brass beading under the rail, wood apron.
    def band(off0, y0, off1, y1, mat):
        pos, nor, uv, idx = [], [], [], []
        for i, ((x, z), (nx, nz)) in enumerate(zip(pts, nors)):
            pos += [(x + nx * off0, y0, z + nz * off0), (x + nx * off1, y1, z + nz * off1)]
            dy, do = y1 - y0, off1 - off0
            l = math.hypot(dy, do) or 1
            nor += [(nx * dy / l, -do / l, nz * dy / l)] * 2
            uv += [(i / 8, 0), (i / 8, 1)]
        for i in range(n):
            a, b = 2 * i, 2 * ((i + 1) % n)
            idx += [a, b, b + 1, a, b + 1, a + 1]
        mesh.add(pos, nor, uv, idx, mat)
    band(0.0, FELT_Y - 0.002, 0.0, FELT_Y + 0.02, leather)
    band(0.14, FELT_Y - 0.005, 0.135, FELT_Y - 0.018, brass)
    band(0.135, FELT_Y - 0.018, 0.135, FELT_Y - 0.03, wood)
    band(0.135, FELT_Y - 0.03, 0.12, FELT_Y - 0.13, wood)
    band(0.12, FELT_Y - 0.13, 0.0, FELT_Y - 0.15, wood)
    # Two pedestals on a dark plinth.
    for x in (-TABLE_HALF, TABLE_HALF):
        box(mesh, (x, 0.33, 0), (0.22, 0.6, 0.22), wood)
        box(mesh, (x, 0.04, 0), (0.6, 0.08, 0.6), dark)
        box(mesh, (x, 0.63, 0), (0.3, 0.04, 0.3), brass)
    return mesh


def lamp_mesh():
    """A long billiard lamp: three green glass shades on a brass bar."""
    mesh = Mesh()
    shade = {"name": "shade", "color": (0.05, 0.22, 0.12), "rough": 0.25, "metal": 0.3}
    inner = {"name": "inner", "color": (1.0, 0.86, 0.62), "rough": 0.6, "emissive": (1.0, 0.82, 0.55)}
    brass = {"name": "brass", "color": (0.78, 0.58, 0.28), "rough": 0.28, "metal": 1.0}
    box(mesh, (0, 0.22, 0), (1.7, 0.03, 0.03), brass)
    for x in (-0.6, 0.6):
        box(mesh, (x, 0.9, 0), (0.012, 1.3, 0.012), brass)
    seg = 24
    for cx in (-0.62, 0, 0.62):
        top_r, bot_r, top_y, bot_y = 0.05, 0.17, 0.2, 0.05
        pos, nor, uv, idx = [], [], [], []
        for i in range(seg + 1):
            a = 2 * math.pi * i / seg
            c, s = math.cos(a), math.sin(a)
            pos += [(cx + top_r * c, top_y, top_r * s), (cx + bot_r * c, bot_y, bot_r * s)]
            nn = np.array([c * 0.18, 0.98, s * 0.18])
            nor += [tuple(nn)] * 2
            uv += [(i / seg, 0), (i / seg, 1)]
        for i in range(seg):
            k = 2 * i
            idx += [k, k + 3, k + 1, k, k + 2, k + 3]
        mesh.add(pos, nor, uv, idx, shade)
        # The glowing inside, seen from below.
        pos2 = [(cx, top_y - 0.01, 0)] + [(cx + bot_r * 0.97 * math.cos(2 * math.pi * i / seg), bot_y + 0.004, bot_r * 0.97 * math.sin(2 * math.pi * i / seg)) for i in range(seg)]
        idx2 = []
        for i in range(seg):
            idx2 += [0, 1 + i, 1 + (i + 1) % seg]
        mesh.add(pos2, [(0, -1, 0)] * len(pos2), [(0.5, 0.5)] * len(pos2), idx2, inner)
    return mesh


def flat(img, w, h, rough=0.7, name="flat", emissive=None):
    """A picture on a thin plate facing +z, w x h metres, centred."""
    mesh = Mesh()
    mat = {"name": name, "texture": img, "rough": rough}
    if emissive: mat["emissive"] = emissive
    p, n, uv, idx = quad_grid((-w / 2, -h / 2, 0.005), (w, 0, 0), (0, h, 0), (0, 0, 1))
    mesh.add(p, n, uv, idx, mat)
    box(mesh, (0, 0, 0), (w, h, 0.008), {"name": "edge", "color": (0.2, 0.14, 0.06), "rough": 0.5})
    return mesh


def tiled(img, w, d, scale, rough, name, metal=0.0):
    """A floor or wall plate w x d metres facing +y whose texture repeats every `scale` metres."""
    mesh = Mesh()
    mat = {"name": name, "texture": img, "rough": rough, "metal": metal}
    p, n, uv, idx = quad_grid((-w / 2, 0, d / 2), (w, 0, 0), (0, 0, -d), (0, 1, 0), (0, 0), (w / scale, d / scale))
    mesh.add(p, n, uv, idx, mat)
    return mesh


def wall(img, w, h, scale, rough, name):
    """A wall plate w x h metres facing +z, bottom centre at the origin; the texture repeats every `scale` metres."""
    mesh = Mesh()
    mat = {"name": name, "texture": img, "rough": rough}
    p, n, uv, idx = quad_grid((-w / 2, 0, 0), (w, 0, 0), (0, h, 0), (0, 0, 1), (0, 0), (w / scale, h / scale))
    mesh.add(p, n, uv, idx, mat)
    return mesh


def main():
    total = 0
    back = card_back()
    for c in range(52):
        total += write_glb(os.path.join(OUT, "cards", f"card_{c:02d}.glb"), card_mesh(card_face(c), back))
    total += write_glb(os.path.join(OUT, "cards", "card_back.glb"), card_mesh(back, back))
    chips = {"white": ((232, 228, 216), (40, 90, 170)), "red": ((170, 28, 36), (240, 236, 224)), "blue": ((30, 70, 150), (240, 236, 224)),
             "green": ((26, 118, 70), (240, 236, 224)), "black": ((24, 24, 28), (214, 170, 78))}
    for name, (col, acc) in chips.items():
        total += write_glb(os.path.join(OUT, "chips", f"chip_{name}.glb"), chip_mesh(col, acc))
    total += write_glb(os.path.join(OUT, "table.glb"), table_mesh())
    total += write_glb(os.path.join(OUT, "lamp.glb"), lamp_mesh())
    total += write_glb(os.path.join(OUT, "floor.glb"), tiled(planks(), 12, 10, 1.0, 0.45, "floor"))
    total += write_glb(os.path.join(OUT, "wallpaper.glb"), wall(wallpaper(), 12, 2.4, 0.9, 0.85, "wallpaper"))
    for k in range(3):
        total += write_glb(os.path.join(OUT, f"painting_{k}.glb"), flat(painting(20 + k), 1.15, 0.86, 0.6, "painting"))
    print(f"wrote {total / 1e6:.1f} MB of models to {os.path.normpath(OUT)}")


if __name__ == "__main__":
    main()
