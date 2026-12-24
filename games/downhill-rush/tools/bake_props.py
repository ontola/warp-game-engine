"""Grow Downhill Rush's desert plants and its sheep as small smooth models
with their own pictures, in place of the low-poly ones built in Luau.

    pip install bpy numpy
    python3 games/downhill-rush/tools/bake_props.py

Writes assets/props/saguaro-N.glb (a ribbed column with arms), barrel-N.glb
(a squat ribbed barrel cactus with a ring of flowers) and sheep.glb (a woolly
body, dark face and legs). Sizes are real metres; +Z is the sheep's tail, so
its nose points -Z like the game's other animals.
"""

import math
import os
import random
import sys

import bpy
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.dirname(HERE), "assets", "props")
TMP = "/tmp/dr-bake"


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def picture(name, rgb):
    """An image from a float array (h, w, 3) in 0..1 sRGB, packed."""
    h, w, _ = rgb.shape
    img = bpy.data.images.new(name, w, h, alpha=False)
    px = np.ones((h, w, 4), dtype=np.float32)
    px[:, :, :3] = np.clip(rgb, 0, 1)
    img.pixels.foreach_set(px.reshape(-1))
    os.makedirs(TMP, exist_ok=True)
    img.filepath_raw = os.path.join(TMP, f"{name}.png")
    img.file_format = "PNG"
    img.save()
    return img


def material(name, img, rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    tex = m.node_tree.nodes.new("ShaderNodeTexImage")
    tex.image = img
    m.node_tree.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Metallic"].default_value = 0.0
    return m


def mesh(name, verts, faces, uvs, mat):
    """verts in game space (Y up); Blender is Z up, so swap on the way in."""
    me = bpy.data.meshes.new(name)
    me.from_pydata([(x, -z, y) for x, y, z in verts], [], faces)
    me.update()
    layer = me.uv_layers.new(name="UVMap")
    for poly in me.polygons:
        for li, vi in zip(poly.loop_indices, poly.vertices):
            layer.data[li].uv = uvs[vi]
    for p in me.polygons:
        p.use_smooth = True
    me.materials.append(mat)
    obj = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def tube(path, radius, ribs, depth, rng, cap=True, verts=None, faces=None, uvs=None, v0=0.0):
    """A ribbed tube along `path` (points, Y up), radius per point, rounded
    top. Appends to verts/faces/uvs; u runs around (one rib per 1/ribs),
    v along the length in metres / 2."""
    n = ribs * 4
    start = len(verts)
    rings = []
    length = v0
    for i, p in enumerate(path):
        a = np.array(path[max(i - 1, 0)])
        b = np.array(path[min(i + 1, len(path) - 1)])
        t = b - a
        t = t / (np.linalg.norm(t) + 1e-9)
        up = np.array([0.0, 0.0, 1.0]) if abs(t[1]) > 0.9 else np.array([0.0, 1.0, 0.0])
        u = np.cross(t, up)
        u /= np.linalg.norm(u)
        w = np.cross(t, u)
        if i > 0:
            length += np.linalg.norm(np.array(p) - np.array(path[i - 1]))
        ring = []
        for k in range(n + 1):
            ang = 2 * math.pi * k / n
            crest = 0.5 + 0.5 * math.cos(ang * ribs)
            r = radius[i] * (1.0 - depth + depth * crest ** 0.6)
            q = np.array(p) + (u * math.cos(ang) + w * math.sin(ang)) * r
            ring.append(len(verts))
            verts.append(tuple(q))
            uvs.append((k / n * ribs, length / 2.0))
        rings.append(ring)
    for i in range(len(rings) - 1):
        for k in range(n):
            a, b, c, d = rings[i][k], rings[i][k + 1], rings[i + 1][k + 1], rings[i + 1][k]
            faces.append((a, b, c, d))
    if cap:
        # A rounded crown: rings shrinking to a point.
        p = np.array(path[-1])
        t = p - np.array(path[-2])
        t /= np.linalg.norm(t)
        last = rings[-1]
        r0 = radius[-1]
        for j, f in enumerate([0.92, 0.75, 0.5, 0.22]):
            lift = r0 * math.sqrt(1 - f * f)
            ring = []
            for k in range(n + 1):
                base = np.array(verts[last[k]]) if j == 0 else None
                vk = np.array(verts[rings[-1][k]])
                q = p + (vk - p) * f + t * lift
                ring.append(len(verts))
                verts.append(tuple(q))
                uvs.append((k / n * ribs, (length + lift) / 2.0))
            prev = rings[-1]
            for k in range(n):
                faces.append((prev[k], prev[k + 1], ring[k + 1], ring[k]))
            rings.append(ring)
        tip = len(verts)
        verts.append(tuple(p + t * r0))
        uvs.append((0.5, (length + r0) / 2.0))
        for k in range(n):
            faces.append((rings[-1][k], rings[-1][k + 1], tip))
    return start


def cactus_skin(ribs_seen, seed, flower=False):
    """Green with dark grooves, pale crests with spine clusters."""
    rng = np.random.default_rng(seed)
    h, w = 512, 256
    v, u = np.mgrid[0:h, 0:w].astype(np.float64)
    v /= h
    u /= w
    rib = 0.5 + 0.5 * np.cos(u * 2 * math.pi)  # one rib across the picture
    base = np.array([0.31, 0.37, 0.25]) * (0.85 + 0.25 * rng.random())
    col = base[None, None, :] * (0.55 + 0.6 * rib[:, :, None] ** 0.8)
    # Mottling and dusty patches.
    noise = rng.random((h // 16, w // 16))
    noise = np.kron(noise, np.ones((16, 16)))
    col *= (0.9 + 0.2 * noise)[:, :, None]
    dust = np.clip(noise - 0.45, 0, 1)[:, :, None]
    col = col * (1 - dust * 0.5) + np.array([0.55, 0.5, 0.38]) * dust * 0.5
    # Spine clusters (areoles) along the crest every few centimetres.
    for y in range(0, h, 12):
        cx, cy = w // 2 + rng.integers(-3, 4), y + rng.integers(-2, 3)
        yy, xx = np.ogrid[-6:7, -6:7]
        spot = np.exp(-(xx ** 2 + yy ** 2) / 6.0)
        y0, y1 = max(cy - 6, 0), min(cy + 7, h)
        sl = spot[(y0 - cy + 6):(y1 - cy + 6), :]
        col[y0:y1, cx - 6:cx + 7] = col[y0:y1, cx - 6:cx + 7] * (1 - sl[:, :, None] * 0.8) + np.array([0.85, 0.8, 0.65]) * sl[:, :, None] * 0.8
    if flower:
        col[h - 40:, :] = col[h - 40:, :] * 0.4 + np.array([0.9, 0.25, 0.35]) * 0.6
    return col


def saguaro(i):
    clear()
    rng = random.Random(100 + i)
    ribs = 12
    verts, faces, uvs = [], [], []
    h = rng.uniform(4.2, 6.0)
    trunk = [(0, -0.4 + h * k / 7, 0) for k in range(8)]
    rad = [0.3 + 0.02 * (7 - k) / 7 for k in range(8)]
    tube(trunk, rad, ribs, 0.12, rng, verts=verts, faces=faces, uvs=uvs)
    for a in range(rng.choice([1, 2, 2, 3])):
        ang = rng.uniform(0, 2 * math.pi)
        d = np.array([math.cos(ang), 0, math.sin(ang)])
        y0 = rng.uniform(1.6, h * 0.55)
        out = rng.uniform(0.45, 0.75)
        up = rng.uniform(0.9, 1.9)
        pts, rs = [], []
        for k in range(9):
            t = k / 8
            if t < 0.45:
                s = t / 0.45
                p = d * (0.15 + out * s) + np.array([0, y0 + 0.15 * s * s, 0])
            else:
                s = (t - 0.45) / 0.55
                bend = math.sin(s * math.pi / 2)
                p = d * (0.15 + out + 0.12 * bend) + np.array([0, y0 + 0.15 + up * s + 0.1 * bend, 0])
            pts.append(tuple(p))
            rs.append(0.19 - 0.02 * t)
        tube(pts, rs, ribs - 2, 0.12, rng, verts=verts, faces=faces, uvs=uvs)
    img = picture(f"saguaro{i}", cactus_skin(ribs, 7 + i))
    mesh(f"saguaro-{i}", verts, faces, uvs, material("saguaro", img, 0.72))
    export(f"saguaro-{i}")


def barrel(i):
    clear()
    rng = random.Random(200 + i)
    verts, faces, uvs = [], [], []
    r = rng.uniform(0.28, 0.42)
    h = r * rng.uniform(1.1, 1.8)
    path = [(0, -0.1 + h * k / 5, 0) for k in range(6)]
    rad = [r * (0.85 + 0.15 * math.sin(math.pi * (k / 5 * 0.8 + 0.1))) for k in range(6)]
    tube(path, rad, 16, 0.14, rng, verts=verts, faces=faces, uvs=uvs)
    img = picture(f"barrel{i}", cactus_skin(16, 30 + i, flower=True))
    mesh(f"barrel-{i}", verts, faces, uvs, material("barrel", img, 0.7))
    export(f"barrel-{i}")


def blobby(center, radius, seg, rings, lumps, rng, verts, faces, uvs, v_scale=1.0):
    """An ellipsoid with lumps (wool), smooth."""
    start = len(verts)
    cx, cy, cz = center
    for j in range(rings + 1):
        th = math.pi * j / rings
        for k in range(seg + 1):
            ph = 2 * math.pi * k / seg
            n = np.array([math.sin(th) * math.cos(ph), math.cos(th), math.sin(th) * math.sin(ph)])
            bump = 1.0
            for (lc, lr, la) in lumps:
                bump += la * math.exp(-np.sum((n - lc) ** 2) / lr)
            verts.append((cx + n[0] * radius[0] * bump, cy + n[1] * radius[1] * bump, cz + n[2] * radius[2] * bump))
            uvs.append((k / seg, j / rings * v_scale))
    for j in range(rings):
        for k in range(seg):
            a = start + j * (seg + 1) + k
            b = a + 1
            c = a + seg + 2
            d = a + seg + 1
            faces.append((a, d, c, b))


def sheep():
    clear()
    rng = np.random.default_rng(5)
    # Wool: cream curls on a grey-cream base. Face/legs: near-black.
    h, w = 256, 512
    wool = np.array([0.82, 0.77, 0.66])[None, None, :] * np.ones((h, w, 3))
    for _ in range(2600):
        y, x = rng.integers(0, h), rng.integers(0, w)
        rr = rng.integers(3, 7)
        yy, xx = np.ogrid[-rr:rr + 1, -rr:rr + 1]
        ring = np.exp(-((np.sqrt(xx ** 2 + yy ** 2) - rr * 0.6) ** 2) / 1.5)
        y0, y1, x0, x1 = max(y - rr, 0), min(y + rr + 1, h), max(x - rr, 0), min(x + rr + 1, w)
        sl = ring[(y0 - y + rr):(y1 - y + rr), (x0 - x + rr):(x1 - x + rr)]
        wool[y0:y1, x0:x1] *= (1 - 0.22 * sl)[:, :, None]
    dirt = np.linspace(0, 1, h)[:, None, None] ** 3
    wool = wool * (1 - dirt * 0.35) + np.array([0.4, 0.33, 0.24]) * dirt * 0.35
    wool_m = material("wool", picture("wool", wool), 0.98)
    dark = np.array([0.08, 0.07, 0.065])[None, None, :] * (0.85 + 0.3 * rng.random((64, 64, 1)))
    dark_m = material("face", picture("face", dark), 0.7)

    verts, faces, uvs = [], [], []
    lumps = [(np.array(v) / np.linalg.norm(v), 0.08, 0.06) for v in rng.normal(size=(40, 3))]
    blobby((0, 0.68, 0.02), (0.36, 0.33, 0.55), 28, 18, lumps, rng, verts, faces, uvs)
    # A woolly crown over the forehead.
    blobby((0, 0.86, -0.5), (0.14, 0.12, 0.13), 14, 10, lumps[:10], rng, verts, faces, uvs)
    mesh("wool", verts, faces, uvs, wool_m)

    verts, faces, uvs = [], [], []
    blobby((0, 0.78, -0.66), (0.11, 0.13, 0.19), 16, 12, [], rng, verts, faces, uvs)  # head
    for x in (-1, 1):
        blobby((x * 0.15, 0.85, -0.6), (0.09, 0.035, 0.05), 10, 6, [], rng, verts, faces, uvs)  # ears
        for z in (-1, 1):
            leg = [(x * 0.17, 0.02, z * 0.3), (x * 0.17, 0.45, z * 0.3)]
            tube(leg, [0.045, 0.05], 3, 0.0, None, cap=False, verts=verts, faces=faces, uvs=uvs)
    mesh("face", verts, faces, uvs, dark_m)
    export("sheep")


def flat(name, rgb, rough):
    """A material of one colour (a tiny picture, so every part is alike)."""
    return material(name, picture(name, np.ones((4, 4, 3)) * np.array(rgb)), rough)


def flowers(i, petal, centre, seed):
    """A clump of meadow flowers: thin bent stems, a few leaves, flat
    heads of petals cupped upward."""
    clear()
    rng = random.Random(seed)
    stem_m = flat(f"stem{i}", (0.16, 0.3, 0.08), 0.8)
    petal_m = flat(f"petal{i}", petal, 0.6)
    centre_m = flat(f"centre{i}", centre, 0.7)
    sv, sf, su = [], [], []
    pv, pf, pu = [], [], []
    cv, cf, cu = [], [], []
    for k in range(rng.randint(6, 10)):
        a = rng.uniform(0, 2 * math.pi)
        r = rng.uniform(0.0, 0.22)
        base = np.array([math.cos(a) * r, -0.02, math.sin(a) * r])
        lean = np.array([rng.uniform(-0.12, 0.12), 0, rng.uniform(-0.12, 0.12)])
        h = rng.uniform(0.28, 0.5)
        pts = [tuple(base + lean * (t * t) + np.array([0, h * t, 0])) for t in np.linspace(0, 1, 4)]
        tube(pts, [0.006, 0.0055, 0.005, 0.0045], 2, 0.0, None, cap=False, verts=sv, faces=sf, uvs=su)
        # A leaf low on the stem.
        lb = np.array(pts[1]) * 0.6 + np.array(pts[0]) * 0.4
        ld = np.array([math.cos(a + 1.3), 0.5, math.sin(a + 1.3)]) * 0.12
        side = np.cross(ld, [0, 1, 0])
        side = side / (np.linalg.norm(side) + 1e-9) * 0.018
        j = len(sv)
        sv += [tuple(lb), tuple(lb + ld * 0.5 + side), tuple(lb + ld), tuple(lb + ld * 0.5 - side)]
        su += [(0, 0)] * 4
        sf.append((j, j + 1, j + 2, j + 3))
        # The head: petals around a centre.
        top = np.array(pts[-1])
        n = rng.choice([8, 10, 12])
        pr = rng.uniform(0.028, 0.045)
        c0 = len(cv)
        cv.append(tuple(top + [0, 0.008, 0]))
        cu.append((0, 0))
        for q in range(n):
            ang = 2 * math.pi * q / n
            cv.append(tuple(top + [math.cos(ang) * pr * 0.3, 0.004, math.sin(ang) * pr * 0.3]))
            cu.append((0, 0))
        for q in range(n):
            cf.append((c0, c0 + 1 + q, c0 + 1 + (q + 1) % n))
        for q in range(n):
            ang = 2 * math.pi * (q + 0.5) / n
            d = np.array([math.cos(ang), 0, math.sin(ang)])
            w = np.cross(d, [0, 1, 0]) * pr * 0.22
            j = len(pv)
            inner = top + d * pr * 0.25
            outer = top + d * pr + np.array([0, pr * 0.25, 0])
            pv += [tuple(inner), tuple(inner * 0.5 + outer * 0.5 + w), tuple(outer), tuple(inner * 0.5 + outer * 0.5 - w)]
            pu += [(0, 0)] * 4
            pf.append((j, j + 1, j + 2, j + 3))
    mesh("stems", sv, sf, su, stem_m)
    mesh("petals", pv, pf, pu, petal_m)
    mesh("centres", cv, cf, cu, centre_m)
    for o in bpy.context.scene.objects:
        if o.type == "MESH":
            o.data.materials[0].use_backface_culling = False
    export(f"flowers-{i}")


def tuft(i, seed, dry):
    """A tuft of grass: thin tapering blades bent outward."""
    clear()
    rng = random.Random(seed)
    col = (0.32, 0.36, 0.14) if dry else (0.13, 0.25, 0.06)
    tip = (0.62, 0.58, 0.32) if dry else (0.3, 0.42, 0.12)
    h, w = 64, 8
    ramp = np.linspace(0, 1, h)[::-1, None, None]
    img = np.array(col) * (1 - ramp) + np.array(tip) * ramp
    img = np.repeat(img, w, axis=1)
    m = material(f"blade{i}", picture(f"blade{i}", img), 0.85)
    verts, faces, uvs = [], [], []
    for k in range(rng.randint(18, 28)):
        a = rng.uniform(0, 2 * math.pi)
        r = rng.uniform(0, 0.08)
        base = np.array([math.cos(a) * r, -0.02, math.sin(a) * r])
        out = np.array([math.cos(a), 0, math.sin(a)]) * rng.uniform(0.05, 0.22)
        hh = rng.uniform(0.22, 0.5)
        side = np.array([-math.sin(a), 0, math.cos(a)]) * rng.uniform(0.006, 0.011)
        j = len(verts)
        segs = 4
        for q in range(segs + 1):
            t = q / segs
            c = base + out * t * t + np.array([0, hh * (t - 0.25 * t * t), 0])
            wv = side * (1 - t)
            verts += [tuple(c - wv), tuple(c + wv)]
            uvs += [(0, t), (1, t)]
        for q in range(segs):
            faces.append((j + 2 * q, j + 2 * q + 1, j + 2 * q + 3, j + 2 * q + 2))
    mesh("blades", verts, faces, uvs, m)
    m.use_backface_culling = False
    export(f"tuft-{i}")


def sward(name, seed, low, high, dry, blades=520, broad=1.0):
    """A square of meadow about 2.6 m across that tiles loosely with its
    neighbours: broad blades in clumps, thinning out towards the rim. One mesh
    and one small picture: every blade takes a column of it as its colour."""
    clear()
    rng = random.Random(seed)
    h, w = 32, 32
    ramp = np.linspace(0, 1, h)[::-1, None, None]
    img = np.array(low) * (1 - ramp) + np.array(high) * ramp
    img = np.repeat(img, w, axis=1)
    nrng = np.random.default_rng(seed)
    img *= (0.78 + 0.44 * nrng.random(w))[None, :, None]
    straw = nrng.random(w) < dry
    img[:, straw] = img[:, straw] * 0.35 + np.array((0.56, 0.5, 0.28)) * (0.35 + 0.65 * ramp) * 0.65
    m = material(name, picture(name, img), 0.85)
    clumps = [(rng.uniform(-1.3, 1.3), rng.uniform(-1.3, 1.3), rng.uniform(0.55, 1.7)) for _ in range(26)]
    verts, faces, uvs = [], [], []
    for _ in range(blades):
        cx, cz, tall = rng.choice(clumps)
        x, z = cx + rng.gauss(0, 0.15), cz + rng.gauss(0, 0.15)
        a = rng.uniform(0, 2 * math.pi)
        lean = np.array([math.cos(a), 0, math.sin(a)]) * rng.uniform(0.05, 0.2)
        hh = rng.uniform(0.18, 0.36) * tall
        side = np.array([-math.sin(a), 0, math.cos(a)]) * rng.uniform(0.013, 0.024) * broad
        u = (rng.randrange(w) + 0.5) / w
        base = np.array([x, -0.05, z])
        j = len(verts)
        for t, k in ((0.0, 1.0), (0.55, 0.8)):
            c = base + lean * t * t + np.array([0, (hh + 0.05) * t, 0])
            verts += [tuple(c - side * k), tuple(c + side * k)]
            uvs += [(u, t), (u, t)]
        verts.append(tuple(base + lean + np.array([0, hh + 0.05, 0])))
        uvs.append((u, 0.98))
        faces += [(j, j + 1, j + 3, j + 2), (j + 2, j + 3, j + 4)]
    obj = mesh("blades", verts, faces, uvs, m)
    m.use_backface_culling = False
    # Blades take the light of the ground they stand on, or a field of them
    # glitters like foil.
    up = [(rng.uniform(-0.25, 0.25), rng.uniform(-0.25, 0.25), 1.0) for _ in range(len(faces) // 2)]
    normals = []
    for i in range(len(verts)):
        n = np.array(up[i // 5])
        normals.append(tuple(n / np.linalg.norm(n)))
    obj.data.normals_split_custom_set_from_vertices(normals)
    export(name)


def swards():
    for i in range(3):
        sward(f"sward-green-{i}", 700 + i, (0.09, 0.14, 0.04), (0.47, 0.57, 0.2), 0.12)
        # Phones: a sixth of the blades, each as wide as three.
        sward(f"sward-green-low-{i}", 700 + i, (0.09, 0.14, 0.04), (0.47, 0.57, 0.2), 0.12, 85, 3.0)
        sward(f"sward-dry-low-{i}", 710 + i, (0.17, 0.15, 0.06), (0.62, 0.56, 0.28), 0.45, 85, 3.0)
        sward(f"sward-dry-{i}", 710 + i, (0.17, 0.15, 0.06), (0.62, 0.56, 0.28), 0.45)


def bush(name, seed, dark, light, berry, leaves=640, broad=1.0):
    """A low woody shrub: leaves crowded on the outside of a few merged lumps,
    dark inside and at the foot, light on top."""
    clear()
    rng = random.Random(seed)
    h, w = 64, 16
    ramp = np.linspace(0, 1, h)[::-1, None, None]
    img = np.repeat(np.array(dark) * (1 - ramp) + np.array(light) * ramp, w, axis=1)
    img *= (0.8 + 0.4 * np.random.default_rng(seed).random(w))[None, :, None]
    img[:, 0] = berry
    m = material(name, picture(name, img), 0.75)
    lumps = [((0.0, 0.3, 0.0), 0.42)]
    for _ in range(5):
        a, r = rng.uniform(0, 2 * math.pi), rng.uniform(0.25, 0.5)
        lumps.append(((math.cos(a) * r, rng.uniform(0.12, 0.42), math.sin(a) * r), rng.uniform(0.2, 0.36)))
    verts, faces, uvs, normals = [], [], [], []
    for _ in range(leaves):
        c, r = rng.choice(lumps)
        n = np.array([rng.gauss(0, 1), rng.gauss(0.35, 1), rng.gauss(0, 1)])
        n /= np.linalg.norm(n)
        depth = rng.uniform(0.72, 1.08)
        p = np.array(c) + n * r * depth
        if p[1] < 0.0:
            p[1] = rng.uniform(0.0, 0.1)
        # A leaf points out and a little up, turned any way about its stalk.
        along = n + np.array([rng.gauss(0, 0.5), rng.uniform(0.0, 0.6), rng.gauss(0, 0.5)])
        along /= np.linalg.norm(along)
        across = np.cross(along, np.array([rng.gauss(0, 1), rng.gauss(0, 1), rng.gauss(0, 1)]))
        across /= max(np.linalg.norm(across), 1e-6)
        size = rng.uniform(0.09, 0.15) * broad
        u = (rng.randrange(1, w) + 0.5) / w
        if rng.random() < 0.05:
            u = 0.5 / w
        v = min(max(0.75 * p[1] / 0.75 + 0.9 * (depth - 0.85), 0.03), 0.95)
        j = len(verts)
        verts += [tuple(p), tuple(p + along * size * 0.5 + across * size * 0.3),
                  tuple(p + along * size), tuple(p + along * size * 0.5 - across * size * 0.3)]
        uvs += [(u, max(v - 0.12, 0.02)), (u, v), (u, min(v + 0.08, 0.98)), (u, v)]
        faces += [(j, j + 1, j + 2, j + 3)]
        soft = n + np.array([0, 0.5, 0])
        soft /= np.linalg.norm(soft)
        normals += [(soft[0], -soft[2], soft[1])] * 4
    obj = mesh("leaves", verts, faces, uvs, m)
    m.use_backface_culling = False
    obj.data.normals_split_custom_set_from_vertices(normals)
    export(name)


def bushes():
    kinds = {
        "green": ((0.07, 0.11, 0.04), (0.4, 0.52, 0.18), (0.2, 0.22, 0.42)),
        "russet": ((0.14, 0.05, 0.03), (0.72, 0.3, 0.12), (0.75, 0.62, 0.2)),
        "sage": ((0.2, 0.18, 0.12), (0.62, 0.6, 0.44), (0.8, 0.66, 0.25)),
    }
    for kind, (dark, light, berry) in kinds.items():
        for i in range(3):
            bush(f"bush-{kind}-{i}", 800 + i, dark, light, berry)
            # Phones: a sixth of the leaves, each twice as wide.
            bush(f"bush-{kind}-low-{i}", 800 + i, dark, light, berry, 110, 2.2)


def bark_skin(seed, base, streak):
    """Bark: vertical fibres and cracks."""
    rng = np.random.default_rng(seed)
    h, w = 256, 128
    col = np.ones((h, w, 3)) * np.array(base)
    fib = rng.random((1, w)) * 0.35 + 0.8
    col *= fib[:, :, None]
    for _ in range(40):
        x = rng.integers(0, w)
        y0 = rng.integers(0, h)
        ln = rng.integers(10, 60)
        col[y0:y0 + ln, x:x + 2] *= streak
    return np.clip(col, 0, 1)


def branch_paths(rng, start, direction, length, radius, depth, out, up_bias):
    """Recursive forks: each limb a bent path, two children near its end."""
    d = np.array(direction, dtype=float)
    d /= np.linalg.norm(d)
    pts, rs = [], []
    p = np.array(start, dtype=float)
    segs = 5
    for k in range(segs + 1):
        t = k / segs
        pts.append(tuple(p))
        rs.append(radius * (1 - 0.35 * t))
        d = d + np.array([rng.uniform(-0.15, 0.15), up_bias, rng.uniform(-0.15, 0.15)])
        d /= np.linalg.norm(d)
        p = p + d * length / segs
    out.append((pts, rs, depth))
    if depth > 0:
        for _ in range(2):
            a = rng.uniform(0, 2 * math.pi)
            nd = d + np.array([math.cos(a), 0, math.sin(a)]) * rng.uniform(0.6, 1.1)
            branch_paths(rng, pts[-1], nd, length * rng.uniform(0.55, 0.75), rs[-1] * 0.9, depth - 1, out, up_bias)


def joshua(i):
    clear()
    rng = random.Random(300 + i)
    limbs = []
    branch_paths(rng, (0, -0.3, 0), (0, 1, 0), rng.uniform(1.6, 2.2), 0.2, 2, limbs, 0.18)
    verts, faces, uvs = [], [], []
    for pts, rs, _ in limbs:
        tube(pts, rs, 3, 0.25, None, cap=False, verts=verts, faces=faces, uvs=uvs)
    bark = material(f"jbark{i}", picture(f"jbark{i}", bark_skin(10 + i, (0.36, 0.3, 0.22), 0.55)), 0.95)
    mesh("trunk", verts, faces, uvs, bark)
    # Spiky leaf rosettes at every limb's end: stiff blades in all directions.
    lv, lf, lu = [], [], []
    for pts, rs, depth in limbs:
        if depth != 0:
            continue
        c = np.array(pts[-1])
        for _ in range(70):
            d = np.array([rng.gauss(0, 1), abs(rng.gauss(0, 1)) * 0.8 + 0.1, rng.gauss(0, 1)])
            d /= np.linalg.norm(d)
            side = np.cross(d, [0.3, 1, 0.2])
            side = side / (np.linalg.norm(side) + 1e-9) * 0.018
            ln = rng.uniform(0.25, 0.4)
            j = len(lv)
            lv += [tuple(c - side), tuple(c + side), tuple(c + d * ln)]
            lu += [(0, 0), (1, 0), (0.5, 1)]
            lf.append((j, j + 1, j + 2))
    h, w = 32, 8
    ramp = np.linspace(0, 1, h)[::-1, None, None]
    leaf_img = np.repeat(np.array([0.2, 0.28, 0.12]) * (1 - ramp) + np.array([0.45, 0.48, 0.25]) * ramp, w, axis=1)
    leaf = material(f"jleaf{i}", picture(f"jleaf{i}", leaf_img), 0.7)
    leaf.use_backface_culling = False
    mesh("leaves", lv, lf, lu, leaf)
    export(f"joshua-{i}")


def snag(i):
    """A dead tree: silver-grey bare limbs."""
    clear()
    rng = random.Random(400 + i)
    limbs = []
    branch_paths(rng, (0, -0.3, 0), (0, 1, 0), rng.uniform(2.5, 3.5), 0.16, 3, limbs, 0.12)
    verts, faces, uvs = [], [], []
    for pts, rs, _ in limbs:
        tube(pts, rs, 3, 0.15, None, cap=False, verts=verts, faces=faces, uvs=uvs)
    bark = material(f"snag{i}", picture(f"snag{i}", bark_skin(20 + i, (0.55, 0.52, 0.47), 0.5)), 0.9)
    mesh("snag", verts, faces, uvs, bark)
    export(f"snag-{i}")


def export(name):
    path = os.path.join(OUT, f"{name}.glb")
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", export_image_format="JPEG", export_jpeg_quality=88)
    n = sum(len(p.vertices) - 2 for o in bpy.context.scene.objects if o.type == "MESH" for p in o.data.polygons)
    print(f"{path}: {n} triangles")


def main():
    os.makedirs(OUT, exist_ok=True)
    if "swards" in sys.argv:
        swards()
        return
    if "bushes" in sys.argv:
        bushes()
        return
    if "cacti" in sys.argv:
        for i in range(4):
            saguaro(i)
        for i in range(3):
            barrel(i)
        return
    swards()
    bushes()
    for i in range(4):
        saguaro(i)
    for i in range(3):
        barrel(i)
    sheep()
    flowers(0, (0.92, 0.92, 0.88), (0.9, 0.7, 0.1), 1)   # daisies
    flowers(1, (0.95, 0.78, 0.1), (0.8, 0.55, 0.05), 2)  # buttercups
    flowers(2, (0.55, 0.42, 0.85), (0.9, 0.85, 0.5), 3)  # harebells
    flowers(3, (0.9, 0.45, 0.55), (0.95, 0.85, 0.4), 4)  # campion
    for i in range(3):
        tuft(i, 50 + i, False)
    tuft(3, 60, True)
    for i in range(3):
        joshua(i)
        snag(i)


if __name__ == "__main__":
    sys.exit(main())
