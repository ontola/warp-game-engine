"""Build the parts of the riders' bikes that have no player colour.

    pip install bpy numpy
    python3 games/downhill-rush/tools/bake_bike.py

Wheels, cranks, a pedal, the fork with the bars, and the saddle with the
chain, each about its own origin (lib/rider.module.luau places them; the
painted frame, helmet and pack are made there, in the player's colour).
Metres, Y up, the bike rides towards +Z. `-low` is for phones.
"""

import math
import os
import sys

import bpy
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from bake_props import clear, export  # noqa: E402

TAU = math.tau
# The same numbers as lib/rider.module.luau.
WHEEL, WHEELBASE = 0.27, 0.98
HEAD = np.array([0, 0.66, 0.36])
CRANK_AT = np.array([0, WHEEL + 0.06, -0.03])
CRANK_R = 0.16
GRIP = np.array([0.32, 0.3, -0.06])
FRONT_AXLE = np.array([0, WHEEL, WHEELBASE * 0.5])
REAR_AXLE = np.array([0, WHEEL, -WHEELBASE * 0.5])
SEAT = np.array([0, 0.7, -0.24])
X = np.array([1.0, 0, 0])

# sRGB colour, roughness, metal.
LOOKS = {
    "rubber": ((0.045, 0.045, 0.048), 0.88, 0),
    "grip": ((0.07, 0.07, 0.075), 0.8, 0),
    "black": ((0.08, 0.08, 0.09), 0.3, 0),
    "seat": ((0.06, 0.06, 0.065), 0.55, 0),
    "alloy": ((0.42, 0.42, 0.44), 0.35, 1),
    "steel": ((0.72, 0.73, 0.75), 0.28, 1),
    "gold": ((0.72, 0.55, 0.28), 0.22, 1),
}


def v(*p):
    return np.array(p, dtype=float)


def unit(a):
    return a / np.linalg.norm(a)


class Build:
    def __init__(self, low):
        self.low = low
        self.parts = {}

    def round(self, n):
        return max(5, n // 2) if self.low else n

    def add(self, look, verts, faces, inside):
        """Faces turned away from `inside(face centre)`."""
        vs, fs = self.parts.setdefault(look, ([], []))
        base = len(vs)
        vs.extend(verts)
        for f in faces:
            q = [verts[i] for i in f]
            c = sum(q) / len(q)
            n = np.cross(q[1] - q[0], q[2] - q[0])
            if np.dot(n, n) < 1e-18 and len(q) > 3:
                n = np.cross(q[2] - q[0], q[3] - q[0])
            if np.dot(n, c - inside(c)) < 0:
                f = f[::-1]
            fs.append([base + i for i in f])

    def pipe(self, look, path, radii, seg, flat=1.0):
        path = [np.asarray(p, float) for p in path]
        if not isinstance(radii, (list, tuple)):
            radii = [radii] * len(path)
        side, rows = None, []
        for i, p in enumerate(path):
            along = unit(path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)])
            ref = side if side is not None else (X if abs(along[0]) < 0.9 else v(0, 1, 0))
            u = unit(ref - along * np.dot(ref, along))
            w = np.cross(along, u)
            side = u
            rows.append([p + u * math.cos(TAU * k / seg) * radii[i] * flat + w * math.sin(TAU * k / seg) * radii[i] for k in range(seg)])
        verts = [q for r in rows for q in r]
        faces = [[i * seg + k, i * seg + (k + 1) % seg, (i + 1) * seg + (k + 1) % seg, (i + 1) * seg + k] for i in range(len(rows) - 1) for k in range(seg)]

        def core(c):
            best = None
            for a, b in zip(path, path[1:]):
                t = np.clip(np.dot(c - a, b - a) / np.dot(b - a, b - a), 0, 1)
                q = a + (b - a) * t
                d = np.linalg.norm(c - q)
                if best is None or d < best[0]:
                    best = (d, q)
            return best[1]

        self.add(look, verts, faces, core)
        # Ends, with their own vertices so the edge stays crisp.
        for e, n in ((0, 1), (-1, -2)):
            self.add(look, list(rows[e]), [list(range(seg))], lambda c, n=n: path[n])

    def lathe(self, look, centre, profile, seg, closed=False, sharp=False):
        """`profile` of (along X, radius) turned about X; a solid's outline,
        so the inside is the profile's middle."""
        n = len(profile)
        mid = v(sum(p[0] for p in profile) / n, sum(p[1] for p in profile) / n, 0)
        pairs = [(i, (i + 1) % n) for i in range(n if closed else n - 1)]

        def ring(p):
            return [centre + v(p[0], math.cos(TAU * k / seg) * p[1], math.sin(TAU * k / seg) * p[1]) for k in range(seg)]

        def inside(c):
            d = c - centre
            r = math.hypot(d[1], d[2]) or 1e-9
            return centre + v(mid[0], d[1] / r * mid[1], d[2] / r * mid[1])

        if sharp:
            for a, b in pairs:
                self.add(look, ring(profile[a]) + ring(profile[b]), [[k, (k + 1) % seg, seg + (k + 1) % seg, seg + k] for k in range(seg)], inside)
        else:
            verts = [q for p in profile for q in ring(p)]
            self.add(look, verts, [[a * seg + k, a * seg + (k + 1) % seg, b * seg + (k + 1) % seg, b * seg + k] for a, b in pairs for k in range(seg)], inside)

    def box(self, look, centre, size, x=X, y=v(0, 1, 0), z=v(0, 0, 1)):
        h = [np.asarray(a) * s / 2 for a, s in zip((x, y, z), size)]
        for i in range(3):
            j, k = (i + 1) % 3, (i + 2) % 3
            for s in (-1, 1):
                c = centre + h[i] * s
                self.add(look, [c - h[j] - h[k], c + h[j] - h[k], c + h[j] + h[k], c - h[j] + h[k]], [[0, 1, 2, 3]], lambda _: centre)

    def save(self, name):
        clear()
        for look, (verts, faces) in self.parts.items():
            rgb, rough, metal = LOOKS[look]
            m = bpy.data.materials.new(look)
            m.use_nodes = True
            b = m.node_tree.nodes["Principled BSDF"]
            b.inputs["Base Color"].default_value = (*[((c + 0.055) / 1.055) ** 2.4 if c > 0.04 else c / 12.92 for c in rgb], 1)
            b.inputs["Roughness"].default_value = rough
            b.inputs["Metallic"].default_value = metal
            me = bpy.data.meshes.new(look)
            me.from_pydata([(p[0], -p[2], p[1]) for p in verts], [], faces)
            me.update()
            for p in me.polygons:
                p.use_smooth = True
            me.materials.append(m)
            o = bpy.data.objects.new(look, me)
            bpy.context.scene.collection.objects.link(o)
        export(name + ("-low" if self.low else ""))


def curve(a, m, b, n):
    return [a * (1 - t) ** 2 + m * 2 * t * (1 - t) + b * t * t for t in (i / n for i in range(n + 1))]


def wheel(low, rear):
    b = Build(low)
    seg, fat, zero = b.round(48), 0.027, v(0, 0, 0)
    tyre = WHEEL - 0.006 - fat
    b.lathe("rubber", zero, [(math.sin(a) * fat, tyre + math.cos(a) * fat) for a in np.linspace(-2.5, 2.5, 7 if low else 13)], seg)
    knobs = 30 if low else 56
    for k in range(knobs):
        a = TAU * k / knobs
        d = v(0, math.cos(a), math.sin(a))
        t = np.cross(X, d)
        if k % 2 == 0:
            b.box("rubber", d * (tyre + fat + 0.001), (0.02, 0.009, 0.014), X, d, t)
        else:
            for side in (-1, 1):
                out = unit(d + X * side * 0.8)
                b.box("rubber", d * tyre + out * (fat + 0.001), (0.012, 0.009, 0.016), np.cross(out, t), out, t)
    rim = tyre - fat * 0.75
    b.lathe("black", zero, [(-0.015, rim + 0.006), (-0.013, rim - 0.01), (0, rim - 0.018), (0.013, rim - 0.01), (0.015, rim + 0.006)], seg)
    b.lathe("alloy", zero, [(-0.05, 0.004), (-0.048, 0.016), (-0.038, 0.026), (-0.03, 0.014), (0.03, 0.014), (0.038, 0.026), (0.048, 0.016), (0.05, 0.004)], b.round(16))
    for k in range(16 if low else 28):
        n = 16 if low else 28
        a = TAU * k / n
        side = 0.034 if k % 2 == 0 else -0.034
        lace = 0.32 if k % 4 < 2 else -0.32
        b.pipe("steel", [v(side, math.cos(a + lace) * 0.024, math.sin(a + lace) * 0.024), v(0, math.cos(a), math.sin(a)) * (rim - 0.014)], 0.0016, 3)
    b.lathe("steel", v(0.046, 0, 0), [(-0.001, 0.064), (-0.001, 0.082), (0.001, 0.082), (0.001, 0.064)], b.round(32), closed=True, sharp=True)
    for k in range(5):
        a = TAU * k / 5
        b.pipe("alloy", [v(0.046, math.cos(a + 0.5) * 0.016, math.sin(a + 0.5) * 0.016), v(0.046, math.cos(a) * 0.068, math.sin(a) * 0.068)], 0.003, 4)
    if rear:
        for k in range(3 if low else 7):
            r = 0.062 - k * (0.016 if low else 0.0065)
            x = -0.026 - k * (0.008 if low else 0.0035)
            b.lathe("steel", v(x, 0, 0), [(-0.0009, 0.01), (-0.0009, r), (0.0009, r), (0.0009, 0.01)], b.round(26), sharp=True)
    b.save("bike-wheel-rear" if rear else "bike-wheel-front")


def cranks(low):
    b = Build(low)
    b.lathe("black", v(-0.05, 0, 0), [(-0.002, 0.045), (-0.002, 0.066), (0.002, 0.066), (0.002, 0.045)], b.round(30), closed=True, sharp=True)
    teeth = 15 if low else 30
    for k in range(teeth):
        a = TAU * k / teeth
        d = v(0, math.cos(a), math.sin(a))
        b.box("black", v(-0.05, 0, 0) + d * 0.067, (0.003, 0.006, 0.006), X, d, np.cross(X, d))
    for k in range(4):
        a = TAU * k / 4 + 0.4
        b.pipe("alloy", [v(-0.05, 0, 0), v(-0.05, math.cos(a) * 0.05, math.sin(a) * 0.05)], 0.006, 6)
    for side in (-1, 1):
        b.pipe("alloy", [v(side * 0.058, -side * 0.012, 0), v(side * 0.064, side * CRANK_R * 0.5, 0), v(side * 0.075, side * (CRANK_R + 0.012), 0)], [0.019, 0.012, 0.014], b.round(10), 0.7)
    b.pipe("alloy", [v(-0.066, 0, 0), v(0.066, 0, 0)], 0.017, b.round(12))
    b.save("bike-cranks")


def pedal(low):
    b = Build(low)
    for z in (-1, 1):
        b.box("alloy", v(0, 0, z * 0.042), (0.1, 0.014, 0.014))
    for x in (-1, 0, 1):
        b.box("alloy", v(x * 0.044, 0, 0), (0.012, 0.014, 0.084))
    b.pipe("steel", [v(-0.062, 0, 0), v(0.062, 0, 0)], 0.007, 6)
    if not low:
        for x in (-0.04, 0, 0.04):
            for z in (-1, 1):
                b.pipe("steel", [v(x, 0.006, z * 0.042), v(x, 0.012, z * 0.042)], 0.0025, 4)
    b.save("bike-pedal")


def steering(low):
    """About the top of the head tube."""
    b = Build(low)
    axle, crown = FRONT_AXLE - HEAD, v(0, -0.17, 0.035)
    b.pipe("black", [crown - X * 0.074, crown, crown + X * 0.074], [0.021, 0.026, 0.021], b.round(12))
    for side in (-1, 1):
        top, foot = crown + v(side * 0.058, 0.012, 0), axle + v(side * 0.058, 0, 0)
        mid = top + (foot - top) * 0.5
        b.pipe("gold", [top, mid], 0.0155, b.round(12))
        b.pipe("black", [mid - (mid - top) * 0.12, mid, foot], [0.0225, 0.0215, 0.017], b.round(12))
        b.pipe("black", [foot - X * 0.012, foot + X * 0.012], 0.019, b.round(12))
    h = crown + (axle - crown) * 0.4
    b.pipe("black", curve(h - X * 0.058, h + v(0, 0.09, 0.05), h + X * 0.058, 4 if low else 8), 0.011, b.round(10))
    b.pipe("alloy", [crown, v(0, 0.045, -0.004)], 0.0165, b.round(12))
    b.pipe("black", [v(0, 0.035, -0.008), v(0, 0.05, 0.055)], [0.023, 0.02], b.round(12))
    y, z = GRIP[1], GRIP[2]
    for side in (-1, 1):
        path = curve(v(0, 0.052, 0.058), v(side * 0.07, 0.05, 0.06), v(side * 0.13, y - 0.03, z + 0.07), 3 if low else 6)
        path += [v(side * 0.2, y - 0.005, z + 0.05), v(side * 0.36, y, z + 0.03)]
        b.pipe("black", path, 0.0118, b.round(12))
        b.pipe("grip", [v(side * 0.235, y, z + 0.0455), v(side * 0.365, y, z + 0.029)], 0.0165, b.round(12))
        for x in (0.236, 0.362):
            b.pipe("alloy", [v(side * (x - 0.004), y, z + 0.046 - (x - 0.236) * 0.13), v(side * (x + 0.004), y, z + 0.046 - (x - 0.236) * 0.13)], 0.018, b.round(12))
        b.pipe("alloy", curve(v(side * 0.19, y + 0.002, z + 0.05), v(side * 0.2, y - 0.005, z + 0.12), v(side * 0.3, y - 0.012, z + 0.105), 3 if low else 7), 0.0055, 6)
        b.pipe("black", [v(side * 0.17, y - 0.005, z + 0.055), v(side * 0.2, y - 0.003, z + 0.05)], 0.0175, b.round(10))
        b.pipe("rubber", curve(v(side * 0.17, y, z + 0.07), v(side * 0.1, y, 0.2), v(side * 0.03, -0.1, 0.06), 4 if low else 9), 0.0035, 5)
    b.save("bike-steering")


def frame_parts(low):
    """In the bike's own space."""
    b = Build(low)
    b.pipe("alloy", [SEAT - v(0, 0.05, 0), SEAT + v(0, 0.075, -0.01)], 0.0135, b.round(12))
    b.pipe("black", [SEAT - v(0, 0.035, 0), SEAT - v(0, 0.015, 0)], 0.022, b.round(12))
    top = SEAT + v(0, 0.09, -0.01)
    shape = [(0.152, 0.01, -0.012), (0.14, 0.019, -0.003), (0.1, 0.023, 0.0), (0.05, 0.026, 0.0), (0.0, 0.034, -0.002), (-0.05, 0.054, 0.002), (-0.085, 0.067, 0.006), (-0.112, 0.066, 0.008), (-0.128, 0.04, 0.003)]
    seg = b.round(18)
    rows = []
    for z, w, y in shape:
        rows.append([top + v(math.cos(a) * w, y + math.sin(a) * (0.013 if math.sin(a) > 0 else 0.022), z) for a in (TAU * k / seg for k in range(seg))])
    verts = [q for r in rows for q in r]
    faces = [[i * seg + k, i * seg + (k + 1) % seg, (i + 1) * seg + (k + 1) % seg, (i + 1) * seg + k] for i in range(len(rows) - 1) for k in range(seg)]
    faces += [list(range(seg)), [(len(rows) - 1) * seg + k for k in range(seg)]]
    b.add("seat", verts, faces, lambda c: top + v(0, 0, np.clip(c[2] - top[2], -0.11, 0.135)))
    for side in (-1, 1):
        b.pipe("steel", [top + v(side * 0.018, -0.026, 0.07), top + v(side * 0.02, -0.036, 0.0), top + v(side * 0.03, -0.024, -0.08)], 0.0035, 5)
        b.pipe("black", [REAR_AXLE + v(side * 0.05, 0, 0), REAR_AXLE + v(side * 0.076, 0, 0)], 0.012, b.round(10))
    c = CRANK_AT
    b.pipe("steel", [c + v(-0.05, 0.064, 0.01), REAR_AXLE + v(-0.036, 0.045, 0)], 0.004, 4)
    b.pipe("steel", [c + v(-0.05, -0.064, 0.01), REAR_AXLE + v(-0.036, -0.105, 0.035)], 0.004, 4)
    b.pipe("black", [REAR_AXLE + v(-0.056, 0.0, 0), REAR_AXLE + v(-0.05, -0.045, -0.012), REAR_AXLE + v(-0.036, -0.1, 0.03)], [0.012, 0.015, 0.009], b.round(10))
    b.save("bike-parts")


if __name__ == "__main__":
    for low in (False, True):
        wheel(low, False)
        wheel(low, True)
        cranks(low)
        pedal(low)
        steering(low)
        frame_parts(low)
