"""Build what people put on the mountain: cars, houses and the race gates.

    pip install bpy numpy pillow
    python3 games/downhill-rush/tools/bake_built.py [cars] [houses] [gates]

Cars are Donut Patrol's wagon and coupe (both CC0, by Innerscene, see
games/warp-theft-auto/assets/cars/CREDITS.md) joined to their wheels, without
the cabin, thinned out for a camera forty metres up; `-low` is for phones.
Houses and gates are modelled here. Metres, Y up; a car's nose and a house's
back point to -Z.
"""

import math
import os
import random
import sys

import bpy
import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from bake_props import clear, export, material, picture  # noqa: E402

CARS = os.path.join(HERE, "..", "..", "warp-theft-auto", "assets", "cars")


# ── Cars ──────────────────────────────────────────────────────────────────

def load(path):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=path)
    return [o for o in bpy.data.objects if o not in before and o.type == "MESH"]


def join(objs, name):
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    if len(objs) > 1:
        bpy.ops.object.join()
    o = bpy.context.view_layer.objects.active
    o.name = name
    return o


def triangles(o):
    return sum(len(p.vertices) - 2 for p in o.data.polygons)


def car(kind, paint, finish, budget, suffix=""):
    clear()
    body = load(os.path.join(CARS, f"{kind}-{paint}.gltf"))
    for side, x in (("left", -0.759), ("right", 0.759)):
        for z in (-1.262, 1.262):
            for o in load(os.path.join(CARS, f"{finish}-wheel-{side}.gltf")):
                # Blender is Z up: game (x, y, z) is (x, -z, y) here.
                o.matrix_world.translation = (x, -z, 0.0)
                body.append(o)
    # The axles sit 0.33 m above the road; stand the car on its origin.
    for o in body:
        o.matrix_world.translation.z += 0.33
    o = join(body, "car")
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    # Dark, closed glass: nobody sees a cabin from up there.
    drop = [i for i, m in enumerate(o.data.materials) if m and m.name.startswith("Body_Seat")]
    for m in o.data.materials:
        if m and "Glass" in m.name:
            b = m.node_tree.nodes["Principled BSDF"]
            b.inputs["Base Color"].default_value = (0.012, 0.018, 0.022, 1)
            b.inputs["Alpha"].default_value = 1.0
            m.surface_render_method = "DITHERED"
    gone = [p.index for p in o.data.polygons if p.material_index in drop]
    if gone:
        import bmesh
        bm = bmesh.new()
        bm.from_mesh(o.data)
        bm.faces.ensure_lookup_table()
        bmesh.ops.delete(bm, geom=[bm.faces[i] for i in gone], context="FACES")
        bm.to_mesh(o.data)
        bm.free()
    mod = o.modifiers.new("thin", "DECIMATE")
    mod.ratio = min(1.0, budget / triangles(o))
    bpy.ops.object.modifier_apply(modifier="thin")
    export(f"car-{kind}-{paint}{suffix}")


def cars():
    for kind, paint, finish in (("wagon", "teal", "wagon"), ("wagon", "ochre", "wagon"), ("wagon", "vermilion", "wagon"),
                                ("sport", "pearl", "silver"), ("sport", "vermilion", "silver")):
        car(kind, paint, finish, 9000)
        car(kind, paint, finish, 2200, "-low")


# ── Building blocks ───────────────────────────────────────────────────────

class Build:
    """Boxes and beams with pictures laid on in metres, one mesh a material."""

    def __init__(self):
        self.parts = {}
        self.mats = {}

    def mat(self, name, rgb, rough, metres=1.0):
        m = material(name, picture(name, rgb), rough)
        self.mats[name] = (m, metres)
        self.parts[name] = ([], [], [])

    def face(self, name, pts, uvs=None):
        v, f, u = self.parts[name]
        metres = self.mats[name][1]
        p = [np.array(q, dtype=float) for q in pts]
        if uvs is None:
            n = np.cross(p[1] - p[0], p[2] - p[0])
            n = n / max(np.linalg.norm(n), 1e-9)
            # Upright faces keep the picture upright; flat ones run along x.
            if abs(n[1]) > 0.95:
                a, b = np.array([1.0, 0, 0]), np.array([0, 0, 1.0])
            else:
                a = np.cross([0, 1.0, 0], n)
                a /= np.linalg.norm(a)
                b = np.cross(n, a)
            uvs = [(float(q @ a) / metres, float(q @ b) / metres) for q in p]
        j = len(v)
        v += [tuple(q) for q in p]
        u += [tuple(q) for q in uvs]
        f.append(tuple(range(j, j + len(p))))

    def box(self, name, at, size, ax=(1, 0, 0), ay=(0, 1, 0), az=(0, 0, 1)):
        at = np.array(at, dtype=float)
        x, y, z = (np.array(a, dtype=float) * s / 2 for a, s in zip((ax, ay, az), size))
        for o, a, b in ((x, z, y), (-x, y, z), (y, x, z), (-y, z, x), (z, y, x), (-z, x, y)):
            self.face(name, [at + o - a - b, at + o - a + b, at + o + a + b, at + o + a - b])

    def beam(self, name, a, b, w, h=None):
        a, b = np.array(a, dtype=float), np.array(b, dtype=float)
        d = b - a
        ln = np.linalg.norm(d)
        d /= ln
        side = np.cross([0, 1.0, 0] if abs(d[1]) < 0.95 else [1.0, 0, 0], d)
        side /= np.linalg.norm(side)
        self.box(name, (a + b) / 2, (w, h or w, ln), side, np.cross(d, side), d)

    def done(self, name):
        for key, (v, f, u) in self.parts.items():
            if not f:
                continue
            me = bpy.data.meshes.new(key)
            me.from_pydata([(x, -z, y) for x, y, z in v], [], f)
            layer = me.uv_layers.new(name="UVMap")
            for poly in me.polygons:
                for li, vi in zip(poly.loop_indices, poly.vertices):
                    layer.data[li].uv = u[vi]
            me.materials.append(self.mats[key][0])
            bpy.context.scene.collection.objects.link(bpy.data.objects.new(key, me))
        export(name)


# ── Houses ────────────────────────────────────────────────────────────────

def boards(seed, base, across=8, n=256):
    """Weathered boards, lying, `across` of them to the picture."""
    rng = np.random.default_rng(seed)
    img = np.ones((n, n, 3)) * np.array(base)
    step = n // across
    for k in range(across):
        y = k * step
        img[y:y + step] *= rng.uniform(0.75, 1.15)
        grain = np.repeat(rng.uniform(0.85, 1.1, (step, n // 32)), 32, axis=1)
        img[y:y + step] *= grain[:, :, None]
        img[y:y + 2] *= 0.35
        img[y + 2:y + 4] *= 0.75
    return img


def stones(seed, base, n=256):
    rng = np.random.default_rng(seed)
    pts = rng.random((46, 2)) * n
    yy, xx = np.mgrid[0:n, 0:n]
    best = np.full((n, n), 1e9)
    second = best.copy()
    who = np.zeros((n, n), int)
    for i, (px, py) in enumerate(pts):
        dx = np.abs(xx - px)
        dy = np.abs(yy - py) * 1.5
        d = np.hypot(np.minimum(dx, n - dx), np.minimum(dy, n * 1.5 - dy))
        near = d < best
        second = np.where(near, best, np.minimum(second, d))
        who = np.where(near, i, who)
        best = np.where(near, d, best)
    tone = rng.uniform(0.7, 1.2, len(pts))[who]
    joint = np.clip((second - best) / 5.0, 0.35, 1.0)
    return np.array(base) * (tone * joint)[:, :, None] * rng.uniform(0.93, 1.07, (n, n, 1))


def shingles(seed, base, n=256):
    rng = np.random.default_rng(seed)
    img = np.ones((n, n, 3)) * np.array(base)
    for r in range(8):
        y, h = r * 32, 32
        x = -rng.integers(0, 20)
        while x < n:
            w = int(rng.integers(16, 34))
            a, b = max(x, 0), min(x + w, n)
            if b > a:
                img[y:y + h, a:b] *= rng.uniform(0.65, 1.2)
                img[y:y + h, a:a + 1] *= 0.4
            x += w
        img[y:y + 4] *= 0.45
    return img


def plain(rgb, seed=0, n=32):
    return np.array(rgb) * np.random.default_rng(seed).uniform(0.92, 1.06, (n, n, 1))


def window(b, at, right, out, w, h, shutters=True):
    at, right, out = (np.array(q, dtype=float) for q in (at, right, out))
    up = np.array([0, 1.0, 0])

    def put(mat, x, y, z, sx, sy, sz):
        b.box(mat, at + right * x + up * y + out * z, (sx, sy, sz), right, up, out)

    put("glass", 0, 0, 0.0, w, h, 0.04)
    for x in (-w / 2, w / 2):
        put("trim", x, 0, 0.03, 0.07, h + 0.12, 0.09)
    for y in (-h / 2, h / 2):
        put("trim", 0, y, 0.03, w + 0.12, 0.07, 0.09)
    put("trim", 0, 0, 0.03, 0.035, h, 0.05)
    put("trim", 0, h * 0.12, 0.03, w, 0.035, 0.05)
    if shutters:
        for s in (-1, 1):
            put("paint", s * (w * 0.75 + 0.07), 0, 0.03, w * 0.46, h + 0.1, 0.05)


def chalet(i, snow):
    clear()
    rng = random.Random(500 + i)
    b = Build()
    wood = ((0.42, 0.27, 0.16), (0.34, 0.22, 0.14), (0.5, 0.35, 0.22))[i]
    paint = ((0.2, 0.36, 0.24), (0.55, 0.14, 0.1), (0.2, 0.33, 0.45))[i]
    b.mat("wood", boards(i, wood), 0.85, 1.4)
    b.mat("dark", boards(10 + i, np.array(wood) * 0.6), 0.85, 1.4)
    b.mat("stone", stones(20 + i, (0.52, 0.5, 0.47)), 0.95, 1.6)
    b.mat("roof", plain((0.88, 0.91, 0.95), i) if snow else shingles(30 + i, ((0.3, 0.27, 0.25), (0.38, 0.24, 0.18), (0.27, 0.29, 0.31))[i]), 0.9, 1.6)
    b.mat("trim", plain((0.82, 0.79, 0.72), 1), 0.7)
    b.mat("paint", boards(40 + i, paint, 4, 64), 0.7, 0.6)
    b.mat("glass", plain((0.1, 0.14, 0.17), 2), 0.12)
    b.mat("bloom", plain((0.78, 0.12, 0.14), 3), 0.8)
    b.mat("leaf", plain((0.17, 0.3, 0.1), 4), 0.85)
    w, l, top, rise = 2.1, 2.3, 2.6, 1.5
    b.box("stone", (0, -0.55, 0), (2 * w + 0.12, 2.5, 2 * l + 0.12))
    b.box("wood", (0, (0.7 + top) / 2, 0), (2 * w, top - 0.7, 2 * l))
    for s in (-1, 1):
        z = s * l
        tri = [(-w, top, z), (w, top, z), (0, top + rise, z)]
        b.face("wood", tri if s > 0 else tri[::-1])
        # Log ends crossing at the corners.
        for x in (-w, w):
            for k in range(6):
                b.box("dark", (x, 0.86 + k * 0.3, z), (0.34, 0.2, 0.34))
    # The roof: courses of shingles, each lying over the one below it.
    eave, deep = 0.65, 0.75
    slope = np.array([w + eave, -rise * (w + eave) / w, 0.0])
    length = np.linalg.norm(slope)
    for s in (-1, 1):
        down = np.array([slope[0] * s, slope[1], 0]) / length
        up = np.cross(down, [0, 0, 1.0]) * -s
        up = up if up[1] > 0 else -up
        rows = 7
        for k in range(rows):
            mid = np.array([0, top + rise + 0.1, 0]) + down * length * (k + 0.5) / rows + up * 0.02
            lift = down * math.cos(0.09) + up * math.sin(0.09)
            b.box("roof", mid, (length / rows * 1.18, 0.11 if snow else 0.06, 2 * (l + deep)), lift, np.cross([0, 0, 1.0], lift), (0, 0, 1))
        if snow:
            b.box("roof", np.array([0, top + rise + 0.22, 0]) + down * length * 0.48, (length * 0.97, 0.22, 2 * (l + deep) - 0.08), down, np.cross([0, 0, 1.0], down), (0, 0, 1))
        for z in (-1, 1):
            a = np.array([0, top + rise + 0.05, z * (l + deep)])
            b.beam("dark", a, a + down * (length + 0.05), 0.07, 0.24)
        # Rafter tails under the eaves.
        for k in range(6):
            z = -l + 0.3 + k * (2 * l - 0.6) / 5
            a = np.array([s * w, top - 0.02, z])
            b.beam("dark", a, a + down * 0.72, 0.09, 0.13)
    b.box("roof", (0, top + rise + (0.36 if snow else 0.17), 0), (0.3, 0.12, 2 * (l + deep)))
    # The chimney.
    b.box("stone", (0.95, top + 1.35, -0.7), (0.55, 2.0, 0.55))
    b.box("trim", (0.95, top + 2.38, -0.7), (0.68, 0.08, 0.68))
    # Street side: a door under a balcony, a window beside it.
    b.box("paint", (-0.75, 0.98, l + 0.02), (0.85, 1.9, 0.08))
    for x in (-1.22, -0.28):
        b.box("trim", (x, 1.0, l + 0.05), (0.09, 2.0, 0.12))
    b.box("trim", (-0.75, 1.98, l + 0.05), (1.03, 0.1, 0.12))
    b.box("stone", (-0.75, -0.02, l + 0.35), (1.2, 0.16, 0.7))
    window(b, (0.95, 1.4, l + 0.02), (1, 0, 0), (0, 0, 1), 0.72, 0.8)
    b.box("dark", (0, 2.32, l + 0.42), (2 * w, 0.09, 0.85))
    for k in range(17):
        b.box("dark", (-w + 0.06 + k * (2 * w - 0.12) / 16, 2.68, l + 0.8), (0.12, 0.62, 0.035))
    b.box("wood", (0, 3.02, l + 0.8), (2 * w + 0.06, 0.08, 0.1))
    for x in (-w + 0.05, w - 0.05):
        b.beam("dark", (x, 1.75, l), (x, 2.3, l + 0.75), 0.1)
    window(b, (0, 2.98, l + 0.02), (1, 0, 0), (0, 0, 1), 0.8, 0.85, False)
    # Geraniums on the rail and on the sills, but not in the snow.
    if not snow:
        for k in range(26):
            x, z = rng.uniform(-w + 0.3, w - 0.3), l + 0.93
            r = rng.uniform(0.07, 0.13)
            b.box("bloom" if rng.random() < 0.6 else "leaf", (x, 3.02 + rng.uniform(-0.12, 0.1), z + rng.uniform(-0.04, 0.06)), (r, r, r),
                  *np.linalg.qr(np.random.default_rng(k).normal(size=(3, 3)))[0])
        b.box("dark", (0, 2.9, l + 0.93), (2 * w - 0.5, 0.16, 0.16))
    for s in (-1, 1):
        for z in (-0.95, 0.95):
            window(b, (s * (w + 0.02), 1.55, z), (0, 0, -s), (s, 0, 0), 0.7, 0.8)
    window(b, (0, 1.6, -l - 0.02), (-1, 0, 0), (0, 0, -1), 0.8, 0.8)
    # Firewood stacked along the wall.
    for k in range(26):
        y, z = 0.1 + (k // 9) * 0.2 - 0.05, -1.0 + (k % 9) * 0.21 + (k // 9 % 2) * 0.1
        b.box("wood", (w + 0.33, y + 0.1, z), (0.5, 0.17, 0.18))
    b.done(f"chalet-{'snow-' if snow else ''}{i}")


def adobe(i):
    clear()
    rng = random.Random(600 + i)
    b = Build()
    n = np.random.default_rng(60 + i)
    rough = np.kron(n.uniform(0.93, 1.05, (32, 32)), np.ones((8, 8)))[:, :, None] * n.uniform(0.97, 1.03, (256, 256, 1))
    b.mat("mud", np.array(((0.74, 0.53, 0.37), (0.8, 0.64, 0.48))[i]) * rough, 0.95, 2.0)
    b.mat("dark", boards(70 + i, (0.33, 0.22, 0.15)), 0.85, 1.4)
    b.mat("trim", plain((0.42, 0.29, 0.2), 1), 0.8)
    b.mat("paint", boards(80 + i, ((0.12, 0.42, 0.46), (0.62, 0.25, 0.14))[i], 4, 64), 0.7, 0.6)
    b.mat("glass", plain((0.07, 0.08, 0.09), 2), 0.15)
    w, l, top = 2.1, 2.3, 2.7
    b.box("mud", (0, top / 2 - 0.8, 0), (2 * w, top + 1.6, 2 * l))
    b.box("mud", (0.6, top + 0.5, -0.8), (2.6, 1.4, 2.6))
    # Parapets round both roofs.
    for cx, cz, hw, hl, y in ((0, 0, w, l, top), (0.6, -0.8, 1.3, 1.3, top + 1.2)):
        for s in (-1, 1):
            b.box("mud", (cx + s * (hw - 0.08), y + 0.14, cz), (0.24, 0.36, 2 * hl + 0.08))
            b.box("mud", (cx, y + 0.14, cz + s * (hl - 0.08)), (2 * hw + 0.08, 0.36, 0.24))
    # Roof poles sticking out of the walls.
    for k in range(7):
        x = -w + 0.35 + k * (2 * w - 0.7) / 6
        b.beam("dark", (x, top - 0.28, l - 0.1), (x, top - 0.28, l + rng.uniform(0.32, 0.45)), 0.13)
    b.box("paint", (-0.75, 0.95, l + 0.01), (0.85, 1.9, 0.08))
    b.box("dark", (-0.75, 1.98, l + 0.04), (1.25, 0.16, 0.14))
    window(b, (0.95, 1.45, l + 0.01), (1, 0, 0), (0, 0, 1), 0.65, 0.7)
    for s in (-1, 1):
        window(b, (s * (w + 0.01), 1.5, 0.5), (0, 0, -s), (s, 0, 0), 0.6, 0.65, False)
    # A shade of poles and slats over the door.
    for x in (-1.75, 0.2):
        b.beam("dark", (x, -1.2, l + 1.35), (x, 2.2, l + 1.35), 0.12)
    b.beam("dark", (-1.95, 2.24, l + 1.35), (0.4, 2.24, l + 1.35), 0.12)
    for k in range(12):
        x = -1.85 + k * 0.19
        b.beam("dark", (x, 2.34, l), (x, 2.34, l + 1.6), 0.07)
    b.done(f"adobe-{i}")


def houses():
    for i in range(3):
        chalet(i, False)
        chalet(i, True)
    for i in range(2):
        adobe(i)


# ── Gates ─────────────────────────────────────────────────────────────────

HALF = 4.6  # TRACK_HALF + 1.2 in lib/mountain.module.luau


def truss(b, a, c, size=0.4):
    """A lattice mast between two points: four tubes and the zigzag."""
    a, c = np.array(a, dtype=float), np.array(c, dtype=float)
    d = c - a
    ln = np.linalg.norm(d)
    d /= ln
    u = np.cross(d, [0, 0, 1.0])
    v = np.cross(d, u)
    corners = [(u * i + v * j) * size / 2 for i, j in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    for q in corners:
        b.beam("steel", a + q, c + q, 0.055)
    bays = max(1, round(ln / size))
    for k in range(bays):
        p0, p1 = a + d * ln * k / bays, a + d * ln * (k + 1) / bays
        for j in range(4):
            q, r = corners[j], corners[(j + 1) % 4]
            b.beam("steel", p0 + (q if k % 2 else r), p1 + (r if k % 2 else q), 0.028)


def banner(text, finish):
    w, h = 1024, 160
    im = Image.new("RGB", (w, h), (232, 92, 38) if not finish else (22, 24, 30))
    d = ImageDraw.Draw(im)
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 118)
    tw = d.textlength(text, font=font)
    if finish:
        sq = 40
        for i in range(w // sq + 1):
            for j in range(4):
                x = i * sq
                if (i + j) % 2 == 0:
                    d.rectangle((x, j * sq, x + sq - 1, j * sq + sq - 1), fill=(240, 240, 236))
        d.rectangle((w / 2 - tw / 2 - 40, 0, w / 2 + tw / 2 + 40, h), fill=(22, 24, 30))
    else:
        for x in list(range(-60, 230, 70)) + list(range(w - 230, w + 60, 70)):
            d.polygon([(x, h), (x + 36, h), (x + 86, 0), (x + 50, 0)], fill=(250, 200, 70))
    d.text((w / 2 - tw / 2, 8), text, font=font, fill=(250, 246, 236))
    # Images from arrays start at the bottom row.
    return np.asarray(im)[::-1].astype(np.float32) / 255.0


def gate(name, text, finish):
    clear()
    b = Build()
    b.mat("steel", plain((0.62, 0.64, 0.67), 5), 0.4)
    b.mat("cloth", banner(text, finish), 0.75)
    b.mat("flag", plain((0.9, 0.35, 0.16) if not finish else (0.13, 0.14, 0.17), 6), 0.8)
    # The origin is the middle of the crossbar; the masts run on into the hill.
    for s in (-1, 1):
        truss(b, (s * HALF, -8.0, 0), (s * HALF, 0.3, 0))
    truss(b, (-HALF, 0.0, 0), (HALF, 0.0, 0))
    # The cloth hangs a little slack, printed on both sides.
    n, half, tall = 16, HALF - 0.35, 1.25
    for side in (1, -1):
        for k in range(n):
            for j in range(3):
                def at(i, m):
                    x = -half + 2 * half * i / n
                    drop = m / 3
                    belly = 0.1 * math.sin(math.pi * i / n) * math.sin(math.pi * drop) + 0.03 * math.sin(i * 1.9) * drop
                    return (x, -0.22 - tall * drop - 0.06 * math.sin(math.pi * i / n), belly + side * 0.012)

                q = [(k, j + 1), (k + 1, j + 1), (k + 1, j), (k, j)]
                pts = [at(*c) for c in q]
                uv = [((c[0] / n) if side > 0 else 1 - c[0] / n, 1 - c[1] / 3) for c in q]
                if side < 0:
                    pts, uv = pts[::-1], uv[::-1]
                b.face("cloth", pts, uv)
    # Feather flags on top of the masts.
    for s in (-1, 1):
        b.beam("steel", (s * HALF, 0.2, 0), (s * HALF, 3.0, 0), 0.05)
        for k in range(6):
            y0, y1 = 0.9 + k * 0.34, 0.9 + (k + 1) * 0.34
            w0, w1 = (0.62 * math.sin(math.pi * min(1, (t * 0.75 + 0.25))) for t in (k / 6, (k + 1) / 6))
            pts = [(s * HALF, y0, 0), (s * (HALF + w0), y0 + 0.05, 0.06 * math.sin(k)), (s * (HALF + w1), y1 + 0.05, 0.06 * math.sin(k + 1)), (s * HALF, y1, 0)]
            b.face("flag", pts)
            b.face("flag", [(x, y, z - 0.01) for x, y, z in pts[::-1]])
    b.done(name)


def main():
    todo = sys.argv[1:] or ["cars", "houses", "gates"]
    if "cars" in todo:
        cars()
    if "houses" in todo:
        houses()
    if "gates" in todo:
        gate("gate-start", "START", False)
        gate("gate-finish", "FINISH", True)


if __name__ == "__main__":
    main()
