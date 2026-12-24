"""Spruces of bough cards: python3 spruce.py [preview.png] (needs numpy and pillow).

Every bough is drawn needle by needle as solid twigs with open gaps between
them. The gaps are several times wider than a needle, so the smaller mips of
the alpha-tested texture keep the outline of a bough instead of closing into
a blob. Writes assets/trees/spruce.bin and one .gltf per tree form, for the
TV and (with fewer boughs) for phones.
"""
import io, json, math, os, sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../assets/trees")
SIZE, COLS, ROWS, SUPER = 2048, 2, 4, 3
FORMS = 4


def bough(rng, w, h):
    """One bough seen from above, stem at the left edge, tip at the right."""
    W, H = w * SUPER, h * SUPER
    img = Image.new("RGBA", (W, H))
    draw = ImageDraw.Draw(img)
    twigs = []  # (x0, y0, angle, length, depth)

    def twig(x, y, a, length, depth):
        twigs.append((x, y, a, length, depth))
        if depth == 2:
            return
        spacing = H * (0.115 if depth == 0 else 0.10)
        n = int(length / spacing)
        for i in range(1, n + 1):
            t = i / (n + 1)
            for side in (-1, 1):
                if rng.random() < (0.04 if depth == 0 else 0.25):
                    continue
                if depth == 0:
                    # Widest a third of the way out, tapering to the tip.
                    reach = H * 0.56 * min(1, 0.45 + t * 1.9) * (1 - t) ** 0.62
                else:
                    reach = length * 0.42 * (1 - t) + H * 0.02
                reach *= rng.uniform(0.78, 1.08)
                tt = t + rng.uniform(-0.25, 0.25) / (n + 1) + side * 0.22 / (n + 1)
                px, py = x + math.cos(a) * length * tt, y + math.sin(a) * length * tt
                twig(px, py, a + side * rng.uniform(0.72, 0.95), reach, depth + 1)

    twig(0, H / 2, 0, W * 0.93, 0)
    needle = H * 0.034
    for x, y, a, length, depth in sorted(twigs, key=lambda t: -t[4]):
        bend = rng.uniform(-0.10, 0.10) if depth else 0
        steps = max(3, int(length / (H * 0.0042)))
        pts = []
        px, py = x, y
        for i in range(steps):
            t = i / steps
            b = a + bend * t
            px += math.cos(b) * length / steps
            py += math.sin(b) * length / steps
            pts.append((px, py, b, t))
        wood = (74, 55, 38, 255)
        if len(pts) > 1:
            draw.line([(p[0], p[1]) for p in pts], fill=wood, width=max(3, int(H * (0.016 if depth == 0 else 0.007))))
        # Under needles dark first, then the lit ones on top.
        for layer in range(3):
            for px, py, b, t in pts:
                for side in (-1, 1):
                    if depth == 0 and t < 0.10:
                        continue
                    spread = (1.0, 0.75, 0.38)[layer] * rng.uniform(0.75, 1.2)
                    l = needle * (1.0, 0.95, 0.8)[layer] * rng.uniform(0.75, 1.1) * (1 - 0.35 * t ** 3)
                    out = min(1, px / W)          # shaded by the crown near the stem
                    young = max(0, t - 0.72) / 0.28 * (0.3 + 0.7 * out)
                    light = (0.50, 0.82, 1.12)[layer] * (0.42 + 0.58 * out ** 0.7) * rng.uniform(0.82, 1.15)
                    c = [(46 + 34 * young) * light, (74 + 36 * young) * light, (44 + 4 * young) * light]
                    ang = b + side * spread
                    draw.line([(px, py), (px + math.cos(ang) * l, py + math.sin(ang) * l)],
                              fill=(*[int(min(255, v)) for v in c], 255), width=SUPER + 1)
    # Premultiplied reduction, then colour carried into the clear texels.
    a = np.asarray(img, dtype=np.float32) / 255
    a[..., :3] *= a[..., 3:]
    a = a.reshape(h, SUPER, w, SUPER, 4).mean((1, 3))
    return a


def atlas(rng):
    w, h = SIZE // COLS, SIZE // ROWS
    full = np.zeros((SIZE, SIZE, 4), np.float32)
    for i in range(COLS * ROWS):
        x, y = i % COLS * w, i // COLS * h
        full[y + 4:y + h - 4, x:x + w] = bough(rng, w, h)[4:h - 4]
    alpha = full[..., 3]
    rgb = full[..., :3] / np.maximum(alpha, 1e-4)[..., None]
    fill = np.array([34, 54, 33], np.float32) / 255
    rgb = np.where(alpha[..., None] > 0.02, rgb, fill)
    out = np.concatenate([rgb, alpha[..., None]], -1)
    return Image.fromarray((np.clip(out, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-6)


def tree(rng, whorls, per, segments):
    height = rng.uniform(11, 13.5)
    pos, nor, uv, idx = [], [], [], []
    lean = rng.uniform(-0.15, 0.15, 2)

    def stem(y):
        return np.array([lean[0] * (y / height) ** 2, y, lean[1] * (y / height) ** 2])

    def card(base, yaw, length, rise, droop, fold, roll, cell):
        out = np.array([math.cos(yaw), 0, math.sin(yaw)])
        side = np.array([-math.sin(yaw), 0, math.cos(yaw)])
        up = np.array([0, 1.0, 0])
        side, lift = side * math.cos(roll) + up * math.sin(roll), up * math.cos(roll) - side * math.sin(roll)
        width = length * 0.27
        start = sum(len(p) for p in pos)
        cx, cy = cell % COLS, cell // COLS
        P, T = [], []
        for i in range(segments + 1):
            t = i / segments
            # Up from the stem, over, and the tip lifts again.
            y = rise * t - droop * t * t + 0.30 * droop * t ** 4
            mid = base + out * length * t + up * length * y
            for k in (-1, 0, 1):
                drop = width * abs(k) * math.sin(fold)
                P.append(mid + side * k * width * math.cos(fold) - lift * drop)
                T.append(((cx + 0.002 + t * 0.996) / COLS, (cy + 0.5 + k * 0.492) / ROWS))
        P = np.array(P)
        # Soft normals: the crown is lit as one body, the fold only hints.
        crown = np.array([0, base[1] - 0.3 * length, 0])
        soft = unit(P - crown)
        fold_n = unit(np.array([lift + side * k * 0.9 for _ in range(segments + 1) for k in (-1, 0, 1)]))
        pos.append(P); nor.append(unit(soft * 0.75 + fold_n * 0.6)); uv.append(np.array(T))
        for i in range(segments):
            for k in range(2):
                a = start + i * 3 + k
                idx.extend([a, a + 1, a + 3, a + 1, a + 4, a + 3])

    spin = rng.uniform(0, 6.28)
    for w in range(whorls):
        t = w / (whorls - 1)
        y = height * (0.07 + 0.90 * (1 - (1 - t) ** 1.45))
        reach = 2.75 * (1 - t) ** 0.95 + 0.42
        n = max(3, round(per * (1 - 0.35 * t)))
        for k in range(n):
            spin += 2.399963 + rng.uniform(-0.2, 0.2)
            card(stem(y + rng.uniform(-0.18, 0.18)), spin, reach * rng.uniform(0.78, 1.12),
                 -0.22 + 0.75 * t + rng.uniform(-0.06, 0.06), 0.42 * (1 - 0.6 * t),
                 rng.uniform(0.55, 0.85), rng.uniform(-0.25, 0.25), int(rng.integers(COLS * ROWS)))
    # The leader: two upright sprigs crossed.
    top = stem(height * 0.93)
    for k in range(2):
        yaw = spin + k * math.pi / 2
        s = np.array([math.cos(yaw), 0, math.sin(yaw)])
        start = sum(len(p) for p in pos)
        c = int(rng.integers(COLS * ROWS)); cx, cy = c % COLS, c // COLS
        P = np.array([top + np.array([0, 1.25 * t, 0]) + s * d * 0.30 for t in (0, 1) for d in (-1, 1)])
        pos.append(P); nor.append(unit((P - top) * [1, 0.4, 1] + [0, 0.4, 0]))
        uv.append(np.array([((cx + 0.15 + 0.845 * t) / COLS, (cy + 0.5 + d * 0.49) / ROWS) for t in (0, 1) for d in (-1, 1)]))
        idx.extend([start, start + 1, start + 2, start + 1, start + 3, start + 2])
    leaves = [np.concatenate(pos), np.concatenate(nor), np.concatenate(uv), np.array(idx)]
    # Trunk.
    P, N, I = [], [], []
    sides, rings = 7, 5
    for r in range(rings):
        t = r / (rings - 1)
        c, rad = stem(height * t), 0.20 * (1 - t) ** 0.9 + 0.012 + (0.07 if r == 0 else 0)
        for s in range(sides):
            a = s / sides * math.tau
            d = np.array([math.cos(a), 0, math.sin(a)])
            P.append(c + d * rad); N.append(d)
    for r in range(rings - 1):
        for s in range(sides):
            a, b = r * sides + s, r * sides + (s + 1) % sides
            I.extend([a, a + sides, b, b, a + sides, b + sides])
    return leaves, [np.array(P), np.array(N), np.array(I)]


def main():
    rng = np.random.default_rng(41)
    tex = atlas(rng)
    if len(sys.argv) > 1:
        back = Image.new("RGBA", tex.size, (150, 170, 200, 255))
        back.alpha_composite(tex); back.convert("RGB").resize((1024, 1024)).save(sys.argv[1])
    png = io.BytesIO(); tex.save(png, "PNG")
    blob, views = bytearray(), []

    def view(data, target=None):
        while len(blob) % 4: blob.append(0)
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data), **({"target": target} if target else {})})
        blob.extend(data)
        return len(views) - 1

    image = view(png.getvalue())
    files = {}
    for suffix, shape in (("", (22, 7, 3)), ("-low", (16, 6, 2))):
        for form in range(FORMS):
            r = np.random.default_rng(100 + form)
            leaves, trunk = tree(r, *shape)
            acc, prims = [], []

            def accessor(a, kind, target):
                a = a.astype(np.uint16 if kind == "SCALAR" else np.float32)
                e = {"bufferView": view(a.tobytes(), target), "componentType": 5123 if kind == "SCALAR" else 5126, "count": len(a), "type": kind}
                if kind == "VEC3": e["min"], e["max"] = a.min(0).tolist(), a.max(0).tolist()
                acc.append(e)
                return len(acc) - 1

            for m, part in enumerate((trunk, leaves)):
                at = {"POSITION": accessor(part[0], "VEC3", 34962), "NORMAL": accessor(part[1], "VEC3", 34962)}
                if len(part) == 4: at["TEXCOORD_0"] = accessor(part[2], "VEC2", 34962)
                prims.append({"attributes": at, "indices": accessor(part[-1], "SCALAR", 34963), "material": m})
            files[f"spruce{suffix}-{form}.gltf"] = (acc, prims, len(leaves[3]) // 3)
    open(f"{OUT}/spruce.bin", "wb").write(blob)
    for name, (acc, prims, tris) in files.items():
        used = sorted({image, *(a["bufferView"] for a in acc)})
        remap = {v: i for i, v in enumerate(used)}
        doc = {"asset": {"version": "2.0", "generator": "hidden-armies/tools/sculpt/spruce.py"}, "scene": 0, "scenes": [{"nodes": [0]}],
               "nodes": [{"mesh": 0}], "meshes": [{"primitives": prims}],
               "materials": [
                   {"name": "spruce bark", "pbrMetallicRoughness": {"baseColorFactor": [0.10, 0.068, 0.048, 1], "roughnessFactor": 0.96, "metallicFactor": 0}, "extras": {"warpBark": 0.1}},
                   {"name": "spruce boughs", "doubleSided": True, "alphaMode": "MASK", "alphaCutoff": 0.5, "extras": {"warpThinFoliage": True},
                    "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "roughnessFactor": 0.85, "metallicFactor": 0}}],
               "textures": [{"source": 0}], "images": [{"bufferView": remap[image], "mimeType": "image/png"}],
               "buffers": [{"uri": "spruce.bin", "byteLength": len(blob)}],
               "bufferViews": [views[v] for v in used],
               "accessors": [{**a, "bufferView": remap[a["bufferView"]]} for a in acc]}
        json.dump(doc, open(f"{OUT}/{name}", "w"), separators=(",", ":"))
        print(name, tris, "leaf triangles")
    print("spruce.bin", len(blob) // 1024, "KB")


main()
