"""The island: python isle.py [land|stones|scenes|hedge|parts] [--view] writes
assets/isle/*.glb with Hidden Armies' sculpting kit. Written in the game's own
metres: L(x, y, z) turns a game position into Blender's axes. The trail's
spiral is the one of lib/trail.module.luau; change both together.

Surfaces name a kind of surface.wgsl (extras.warpSurface); house walls and
rocks carry the CC0 Poly Haven photographs that ship with Sideways."""
import sys, os
HERE = os.path.dirname(os.path.abspath(__file__)); HA = os.path.join(HERE, '../../../hidden-armies/tools/sculpt')
sys.path.insert(0, HA)
import court
from court import *
from armour import rock

HERE = os.path.dirname(os.path.abspath(__file__))  # court has its own
court.OUT = os.path.join(HERE, '../../assets/isle')
court.KIND = dict(knit=1, lake=3, carved=4, ground=5, mountain=6, gold=7, bronze=8, timber=9, tiles=10, plaster=11, hedge=12, slab=13, goldslab=14, window=15, iron=16, bone=17, marble=18, leaf=19)
FONT = os.path.join(HERE, '../../../hidden-armies/fonts/Cinzel-Bold.ttf')
RNG = np.random.default_rng(5)
TOP, WATER, LAST = 0.17, -0.28, 63
GEESE = {5, 9, 14, 18, 23, 27, 32, 36, 41, 45, 50, 54, 59}


def L(x, y, z): return np.array([x, -z, y], float)


def spiral():
    n = 4000; th = np.arange(n + 1) / n * 2.35 * TAU; r = 12.2 + (1.6 - 12.2) * th / th[-1]
    P = np.column_stack([np.cos(th + 2.1) * r, np.sin(th + 2.1) * r]); acc = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))])
    return P, np.array([P[min(np.searchsorted(acc, acc[-1] * s / LAST), n)] for s in range(LAST + 1)])


PATH, SPOT = spiral()
K = lambda n: kind_mat(n)


JETTY = math.atan2(SPOT[0][1], SPOT[0][0]) + 0.42
def out(s): return unit(SPOT[s])
def pond():
    """The water under the bridge: a kidney inside stones 7 to 11."""
    c = SPOT[9] - out(9) * 2.35; t = np.array([-out(9)[1], out(9)[0]]); return c, t, out(9)


def shore(a): return 15.6 + 0.75 * math.sin(a * 3 + 1) + 0.45 * math.sin(a * 7 + 2) + 0.25 * math.sin(a * 13)


def height(x, z):
    r, a = math.hypot(x, z), math.atan2(z, x); d = r - shore(a); y = 0.0
    if d > -1.3: k = d + 1.3; y -= 0.055 * k * k if k < 4 else 0.88 + 0.36 * (k - 4)
    y = max(y, -5.0)
    c, t, o = pond(); q = np.array([x, z]) - c; e = math.hypot(np.dot(q, t) / 2.7, np.dot(q, o) / 1.15) + 0.07 * math.sin(4 * math.atan2(q[1], q[0]) + 1)
    if e < 1.12: y -= 0.95 * (1 - max(0, e - 0.42) / 0.70) ** 1.0 if e > 0.42 else 0.95
    if r > 50:   # the far shore climbs into the woods
        y = min(6, y + (r - 50) * 0.62) + 0.8 * noise.noise(Vector((x * 0.05, z * 0.05, 2))) * min(1, (r - 50) / 8)
    return y


def grid_uv(ob, u):
    lay = (ob.data.uv_layers or [None])[0] or ob.data.uv_layers.new(name='UVMap'); lay = lay.data
    for i, l in enumerate(ob.data.loops): lay[i].uv = (u[l.vertex_index], 0)


def rings(rs, n, h, mat, name):
    V = [L(0, h(0, 0), 0)] + [L(r * math.cos(TAU * k / n), h(r * math.cos(TAU * k / n), r * math.sin(TAU * k / n)), r * math.sin(TAU * k / n)) for r in rs for k in range(n)]
    F = [[0, 1 + k, 1 + (k + 1) % n] for k in range(n)] + [[1 + j * n + k, 1 + j * n + (k + 1) % n, 1 + (j + 1) * n + (k + 1) % n, 1 + (j + 1) * n + k] for j in range(len(rs) - 1) for k in range(n)]
    ob = mesh(name, V, F, mat); fix(ob)
    if np.mean(normals(ob)[:, 2]) < 0: ob.data.flip_normals()
    return ob


def land():
    reset(); rs = np.concatenate([np.arange(0.3, 20, 0.24), np.geomspace(20.5, 64, 22)])
    g = rings(rs, 260, height, K('ground'), 'ground'); C = coords(g); xz = np.column_stack([C[:, 0], -C[:, 1]])
    P = PATH[::12]; grid_uv(g, [float(np.min(np.hypot(P[:, 0] - x, P[:, 1] - z))) if math.hypot(x, z) < 18 else 9.0 for x, z in xz]); write([g], 'ground')
    reset(); w = rings(np.concatenate([[0.5, 4, 6, 7, 7.6], np.arange(8, 11.4, 0.3), np.arange(12, 22, 0.3), np.geomspace(23, 62, 16)]), 200, lambda x, z: WATER, K('lake'), 'lake'); C = coords(w)
    dep = [WATER - height(c[0], -c[1]) for c in C]
    bm = bmesh.new(); bm.from_mesh(w.data); bm.verts.ensure_lookup_table(); grid_uv(w, dep); bm.free(); bm = bmesh.new(); bm.from_mesh(w.data)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if all(dep[v.index] < -0.02 for v in f.verts)], context='FACES'); bm.to_mesh(w.data); bm.free(); write([w], 'lake')
    reset(); n, rows = 300, 52; V = []   # wooded hills, then peaks
    for j in range(rows):
        t = j / (rows - 1); r = 60 + 190 * t ** 1.25
        for k in range(n):
            a = TAU * k / n; x, y = r * math.cos(a), r * math.sin(a); rid, amp, fq, w = 0, 1, 0.0125, 1
            wx, wy = x + 9 * noise.noise(Vector((x * .02, y * .02, 4))), y + 9 * noise.noise(Vector((x * .02, y * .02, 8)))
            for o in range(6): q = max(0, 1 - abs(noise.noise(Vector((wx * fq, wy * fq, 5.3 + o))) * 1.7)) ** 2 * w; w = min(1, q * 1.6); rid += q * amp; amp *= 0.5; fq *= 2.05
            up = min(1, t * 2.2) ** 1.4; V.append((x, y, 3.5 * min(1, t * 9) + up * (rid * 27 + 5) * (0.7 + 0.45 * math.sin(a * 2 + 1.1) ** 2)))
    pk = mesh('peaks', V, [[j * n + k, j * n + (k + 1) % n, (j + 1) * n + (k + 1) % n, (j + 1) * n + k] for j in range(rows - 1) for k in range(n)], K('mountain')); fix(pk)
    if np.mean(normals(pk)[:, 2]) < 0: pk.data.flip_normals()
    write([pk], 'peaks')


# ------------------------------------------------------------ parts in a local frame

class At:
    """Build in a frame: x right, y up, z towards the viewer; feet at `p`, facing `face` (game x, z)."""
    def __init__(self, p, face, up=0.0):
        f = unit(np.array([face[0], 0, face[1]])); r = np.cross((0, 1, 0), f); self.o = np.array([p[0], up, p[1]]); self.M = np.column_stack([r, (0, 1, 0), f]); self.out = []
    def P(self, x, y, z): return L(*(self.o + self.M @ np.array([x, y, z], float)))
    def D(self, v): return L(*(self.M @ np.asarray(v, float)))
    def add(self, *o): self.out += [x for x in o]; return o[0]
    def bar(self, a, b, w, d, mat='timber', bevel=0.012, turn=None):
        """A squared beam from a to b, its grain along it."""
        A, B = self.P(*a), self.P(*b); t = unit(B - A); ln = np.linalg.norm(B - A); s = self.D(turn) if turn is not None else (L(0, 1, 0) if abs(t[2]) < 0.9 else self.D((0, 0, 1)))
        s = unit(s - np.dot(s, t) * t); R = np.column_stack([t, s, np.cross(t, s)]); o = box((ln, w, d), K(mat) if isinstance(mat, str) else mat, (A + B) / 2, R, bevel, segs=1); u0 = RNG.uniform(0, 9), RNG.uniform(0, 9)
        lay = o.data.uv_layers.new(name='UVMap').data if not o.data.uv_layers else o.data.uv_layers[0].data; C = (coords(o) - (A + B) / 2) @ R
        for p in o.data.polygons:
            n = np.abs(R.T @ np.array(p.normal))
            for li in p.loop_indices: c = C[o.data.loops[li].vertex_index]; lay[li].uv = (c[0] + u0[0], c[1 if n[2] >= n[1] else 2] + u0[1] + 0.07)
        return self.add(o)
    def block(self, size, at, mat, bevel=0.02, scale=1.6, segs=1):
        R = np.column_stack([self.D((1, 0, 0)), self.D((0, 1, 0)), self.D((0, 0, 1))]); o = box(size, mat, self.P(*at), R, bevel, segs=segs); C = (coords(o) - self.P(*at)) @ R + np.array(at); me = o.data
        lay = (me.uv_layers[0] if me.uv_layers else me.uv_layers.new(name='UVMap')).data
        for p in me.polygons:
            n = np.abs(R.T @ np.array(p.normal)); i = (0, 2) if n[1] > 0.75 else ((2, 1) if n[0] > n[2] else (0, 1))
            for li in p.loop_indices: c = C[me.loops[li].vertex_index]; lay[li].uv = (c[i[0]] / scale, c[i[1]] / scale)
        return self.add(o)
    def pole(self, pts, r, mat, res=10): return self.add(tube([self.P(*p) for p in pts], r, K(mat) if isinstance(mat, str) else mat, res=res))
    def turned(self, prof, at, mat, segs=32, axis=(0, 1, 0), **kw): return self.add(lathe(prof, K(mat) if isinstance(mat, str) else mat, segs, self.P(*at), self.D(axis), **kw))
    def flat(self, pts, thick, mat, at, right=(1, 0, 0), up=(0, 1, 0), bevel=0.004):
        r, u = self.D(right), self.D(up); return self.add(extrude_outline(pts, thick, K(mat) if isinstance(mat, str) else mat, self.P(*at), np.column_stack([r, u, np.cross(r, u)]), bevel))
    def roof(self, w, d, y0, y1, cx=0, cz=0, over=0.16, tile=0.17):
        """A gable roof along x of real tiles in courses, ridge caps and bargeboards."""
        slope = math.hypot(d / 2 + over, y1 - y0); drop = (y1 - y0) / (d / 2); eave = y0 - over * drop; W = w / 2 + over; m = K('tiles')
        for s in (-1, 1):
            a, b = np.array([0, eave, s * (d / 2 + over)]), np.array([0, y1, 0]); t = unit(b - a); nrm = np.array([0, d / 2, s * (y1 - y0)]) / math.hypot(d / 2, y1 - y0); ln = np.linalg.norm(b - a); n = int(ln / tile)
            self.block((0.02, 0.02, 0.02), (cx, y0, cz), m)
            V = [self.P(cx + x * W, *(p + nrm * -0.02)[1:] + np.array([0, cz])) for p in (a, b) for x in (-1, 1)]; self.add(boxmap(mesh('deck', V, [[0, 1, 3, 2]], K('timber')), 1)); mod(self.out[-1], 'SOLIDIFY', thickness=0.03, offset=0)
            for j in range(n):
                q = a + t * (j * ln / n); k = int(2 * W / 0.135); off = 0.5 * (j % 2)
                for i in range(k + (j % 2)):
                    x0 = max(-W, -W + (i - off) * 2 * W / k); x1 = min(W, -W + (i + 1 - off) * 2 * W / k)
                    if x1 - x0 < 0.03: continue
                    e = RNG.normal(0, 0.007); L_ = ln / n * 1.55; c = q + t * (L_ / 2 - 0.02 + RNG.normal(0, 0.006)) + nrm * (0.016 + e * 0.5)
                    tilt = unit(t - nrm * 0.075); up = np.cross((1, 0, 0), tilt) * (1 if s < 0 else -1); R = np.column_stack([self.D((1, 0, 0)), self.D(tilt), self.D(up)])
                    if np.linalg.det(R) < 0: R[:, 2] *= -1
                    o = box((x1 - x0 - 0.008, L_, 0.018), m, self.P(cx + (x0 + x1) / 2, c[1], cz + c[2]), R, 0); u = RNG.uniform(0, 50), RNG.uniform(0, 50); lay = o.data.uv_layers.new(name='UVMap').data
                    for li in range(len(lay)): lay[li].uv = u
                    self.add(o)
            for x in (-1, 1): self.bar((cx + x * W, a[1] - 0.03, cz + a[2]), (cx + x * W, y1 + 0.01, cz), 0.10, 0.035, turn=(0, 1, 0))
        for i in range(int(2 * W / 0.2)):
            x = cx - W + 0.2 * i; self.add(lathe([(0.055, 0), (0.062, 0.02), (0.056, 0.215)], m, 12, self.P(x, y1 + 0.005, cz), self.D((1, 0, 0))))
            u = RNG.uniform(0, 50); lay = self.out[-1].data.uv_layers.new(name='UVMap').data
            for li in range(len(lay)): lay[li].uv = (u, u)


def text(s, at, right, up, size, mat, depth=0.02):
    c = bpy.data.curves.new('t', 'FONT'); c.body = s; c.font = bpy.data.fonts.load(FONT, check_existing=True); c.size = size; c.align_x = 'CENTER'; c.align_y = 'CENTER'; c.extrude = depth / 2; c.bevel_depth = 0.0; c.resolution_u = 2
    o = bpy.data.objects.new('t', c); bpy.context.scene.collection.objects.link(o); me = bpy.data.meshes.new_from_object(o); bpy.data.objects.remove(o)
    ob = link('t', me); R = np.column_stack([right, up, np.cross(right, up)]); set_coords(ob, coords(ob) @ R.T + at); me.materials.clear(); me.materials.append(mat); me.update(); return sharpen(ob, 30)


GOOSE = [(-0.98, 0.30), (-0.62, 0.30), (-0.30, 0.42), (0.02, 0.40), (0.26, 0.24), (0.36, 0.42), (0.34, 0.66), (0.42, 0.86), (0.58, 0.94), (0.72, 0.88), (0.98, 0.74), (0.74, 0.70), (0.60, 0.68), (0.58, 0.48), (0.62, 0.20), (0.54, -0.10), (0.30, -0.32), (0.10, -0.38), (0.10, -0.62), (0.30, -0.70), (0.02, -0.72), (0.00, -0.40), (-0.18, -0.38), (-0.20, -0.62), (0.0, -0.70), (-0.30, -0.72), (-0.30, -0.36), (-0.56, -0.20), (-0.78, 0.08)]
def smooth_outline(p, k=2):
    p = [np.array(q, float) for q in p]
    for _ in range(k): p = [q for i in range(len(p)) for q in (p[i] * .75 + p[(i + 1) % len(p)] * .25, p[i] * .25 + p[(i + 1) % len(p)] * .75)]
    return p


def flagstone(c, r, h, mat, seed):
    """A hand-dressed round stone, a little irregular, its edge worn."""
    rng = np.random.default_rng(seed); ph = rng.uniform(0, TAU, 4); am = rng.uniform(0.004, 0.018, 4)
    wob = lambda a, z: sum(am[i] * math.sin(a * (i + 2) + ph[i]) for i in range(4)) + 0.006 * math.sin(a * 17 + ph[0])
    prof = [(r * 1.03, -0.12), (r * 1.035, h - 0.075), (r * 1.02, h - 0.035), (r * 0.985, h - 0.010), (r * 0.94, h - 0.001), (0.02, h)]
    return lathe(prof, mat, 44, L(c[0], 0, c[1]), wobble=wob, hard=60)


def stones():
    reset(); o = []; gold, br, ca, sl, gs, ma = K('gold'), K('bronze'), K('carved'), K('slab'), K('goldslab'), K('marble')
    for s in range(LAST + 1):
        c = SPOT[s]; big = s in (0, LAST); r = 1.0 if s == 0 else (1.02 if big else 0.56); goose = s in GEESE
        o.append(flagstone(c, r, TOP if s < LAST else TOP + 0.02, gs if goose else (ma if s == LAST else sl), 100 + s))
        ring = gold if goose or s == LAST else br; h = TOP + (0.022 if s == LAST else 0.002)
        if goose or big or s in (6, 19, 31, 42, 52, 58): o.append(lathe([(r * 0.90, h - 0.02), (r * 0.90, h), (r * 0.895, h + 0.005), (r * 0.855, h + 0.005), (r * 0.85, h), (r * 0.85, h - 0.02)], ring, 64, L(c[0], 0, c[1])))
        if s in (0, LAST): continue
        # The number stands towards the camera, which looks out from the middle (in, near the pavilion).
        f = -out(s) if np.linalg.norm(c) >= 5 else out(s); up = L(-f[0], 0, -f[1]); right = np.cross(up, (0, 0, 1)); p = c + f * r * 0.57
        o.append(text(str(s), L(p[0], TOP + 0.006, p[1]), right, up, 0.32, ring, 0.014))
        if goose:
            for sg in (-1, 1): q = c + np.array([right[0], -right[1]]) * sg * r * 0.60 - f * 0.05; o.append(extrude_outline([p_ * 0.115 * np.array([sg * -1, 1]) for p_ in smooth_outline(GOOSE, 1)], 0.012, gold, L(q[0], TOP + 0.005, q[1]), np.column_stack([right, up, (0, 0, 1)]), 0))
    # Kerb pebbles along the gravel between the stones.
    pm = photo_mat('pebble', 'rock_face_03', (1, 0.96, 0.9), 512, 0.8, 1.3)
    for i in range(0, len(PATH) - 1, 7):
        if RNG.random() < 0.35: continue
        d = unit(PATH[i + 1] - PATH[i]); q = PATH[i] + np.array([-d[1], d[0]]) * RNG.choice([-1, 1]) * RNG.uniform(0.62, 0.80); k = RNG.uniform(0.045, 0.11)
        if np.min(np.linalg.norm(SPOT - q, axis=1)) < 0.62 or np.linalg.norm(q - SPOT[-1]) < 1.9: continue
        b = rock(L(q[0], k * 0.15, q[1]), k, pm, 900 + i); mod(b, 'DECIMATE', ratio=0.05); o.append(boxmap(b, 0.7))
    write(o, 'stones')


def lantern(F, x, y, z):
    F.turned([(0.07, 0), (0.075, 0.02), (0.03, 0.03)], (x, y, z), 'iron', 8); F.turned([(0.050, 0.03), (0.056, 0.17)], (x, y, z), 'window', 8); F.turned([(0.085, 0.17), (0.02, 0.25), (0.012, 0.29)], (x, y, z), 'iron', 8)
    for k in range(4): a = TAU * k / 4 + 0.4; F.pole([(x + math.cos(a) * 0.06, y + 0.02, z + math.sin(a) * 0.06), (x + math.cos(a) * 0.06, y + 0.18, z + math.sin(a) * 0.06)], 0.007, 'iron', 5)


def window(F, x, y, z, w=0.34, h=0.46):
    F.block((w, h, 0.02), (x, y, z), K('window'), 0)
    for s in (-1, 1): F.bar((x + s * w / 2, y - h / 2 - 0.03, z + 0.02), (x + s * w / 2, y + h / 2 + 0.03, z + 0.02), 0.05, 0.06); F.bar((x - w / 2 - 0.04, y + s * h / 2, z + 0.02), (x + w / 2 + 0.04, y + s * h / 2, z + 0.02), 0.05, 0.07)
    F.pole([(x, y - h / 2, z + 0.018), (x, y + h / 2, z + 0.018)], 0.010, 'timber', 6)
    for q in (-0.16, 0.16): F.pole([(x - w / 2, y + q * h, z + 0.018), (x + w / 2, y + q * h, z + 0.018)], 0.009, 'timber', 6)


def inn():
    F = At(SPOT[19] + out(19) * 2.15, -out(19)); wall = photo_mat('wall', 'stone_wall_04', (1.05, 0.98, 0.88), 1024, 0.2, 1.0); pl = K('plaster')
    W, D = 2.7, 1.7; F.block((W, 1.15, D), (0, 0.50, 0), wall, 0.03, 1.8); F.block((W + 0.24, 1.05, D + 0.22), (0, 1.62, 0), pl, 0.01, 1)
    y0, y1, X, Z = 1.09, 2.15, W / 2 + 0.12, D / 2 + 0.115
    for z in (-Z, Z):
        for y in (y0 + 0.03, y1 - 0.04): F.bar((-X - 0.03, y, z), (X + 0.03, y, z), 0.10, 0.06)
        for x in (-X, -0.78, -0.26, 0.26, 0.78, X): F.bar((x, y0, z), (x, y1, z), 0.09, 0.055)
        for s in (-1, 1): F.bar((s * X, y0 + 0.08, z), (s * 0.80, y1 - 0.10, z), 0.08, 0.045); F.bar((-0.24 * s, y0 + 0.08, z), (0.24 * s, y0 + 0.40, z), 0.06, 0.04)
    for x in (-X, X):
        for y in (y0 + 0.03, y1 - 0.04): F.bar((x, y, -Z), (x, y, Z), 0.10, 0.06, turn=(0, 1, 0))
        for z in (-0.35, 0.35): F.bar((x, y0, z), (x, y1, z), 0.08, 0.05)
        tri = [(-Z, 0), (Z, 0), (0, 1.0)]; F.flat([(a, b) for a, b in tri], 0.06, 'plaster', (x * 0.985, y1 - 0.03, 0), (0, 0, 1), (0, 1, 0)); boxmap(F.out[-1], 1)
        F.bar((x * 1.01, y1, 0), (x * 1.01, y1 + 0.9, 0), 0.08, 0.05)
        for s in (-1, 1): F.bar((x * 1.01, y1 + 0.05, s * 0.55), (x * 1.01, y1 + 0.55, 0.0), 0.07, 0.045)
    for k in range(9): F.bar((-1.2 + 0.3 * k, y0 - 0.03, Z - 0.35), (-1.2 + 0.3 * k, y0 - 0.03, Z + 0.09), 0.10, 0.08)
    F.roof(W + 0.24, D + 0.22, y1 - 0.02, y1 + 1.08)
    for x in (-0.52, 0.0, 0.52): window(F, x, 1.66, Z + 0.004, 0.36, 0.52)
    for x in (-1.06, 1.06): window(F, x, 1.66, Z + 0.004, 0.26, 0.42)
    window(F, -0.72, 0.58, D / 2 + 0.01, 0.46, 0.44); window(F, 0.98, 0.58, D / 2 + 0.01, 0.34, 0.44)
    arch = [(-0.24, 0), (-0.24, 0.52)] + [(0.24 * math.cos(t), 0.52 + 0.20 * math.sin(t)) for t in np.linspace(math.pi, 0, 9)] + [(0.24, 0)]   # the door
    F.flat(arch, 0.05, 'timber', (0.22, 0.02, D / 2 + 0.012)); boxmap(F.out[-1], 1); F.pole([(0.22 + a * 1.18, 0.02 + b * 1.06, D / 2 + 0.03) for a, b in arch], 0.045, 'carved', 8)
    for y in (0.16, 0.5): F.block((0.40, 0.035, 0.012), (0.22, y, D / 2 + 0.043), K('iron'), 0.004)
    F.add(ball(F.P(0.36, 0.34, D / 2 + 0.05), 0.02, K('bronze'), 12)); F.block((0.72, 0.09, 0.30), (0.22, 0.02, D / 2 + 0.15), K('carved'), 0.02)
    # The sign of the golden goose, lanterns, a chimney, barrels and a bench.
    F.pole([(-1.22, 1.30, Z), (-1.22, 1.30, Z + 0.62)], 0.020, 'iron', 8); F.pole([(-1.22, 1.02, Z), (-1.22, 1.14, Z + 0.25), (-1.22, 1.29, Z + 0.42)], 0.012, 'iron', 6)
    F.flat([(0.25 * math.cos(t), 0.25 * math.sin(t)) for t in np.linspace(0, TAU, 28, endpoint=False)], 0.045, 'timber', (-1.22, 0.96, Z + 0.36), (0, 0, 1)); boxmap(F.out[-1], 1)
    for s in (-1, 1): F.flat([p * 0.18 for p in smooth_outline(GOOSE, 1)], 0.03, 'gold', (-1.22 + s * 0.03, 0.95, Z + 0.36), (0, 0, 1))
    for z in (0.24, 0.48): F.pole([(-1.22, 1.13, Z + z), (-1.22, 1.30, Z + z)], 0.008, 'iron', 5)
    lantern(F, 0.60, 0.70, D / 2 + 0.10); lantern(F, -0.16, 0.70, D / 2 + 0.10)
    F.block((0.42, 2.1, 0.42), (0.85, 2.6, -0.35), wall, 0.03, 1.2); F.block((0.54, 0.09, 0.54), (0.85, 3.66, -0.35), K('carved'), 0.02)
    for a in (0, 1, 2): F.turned([(0.055, 0), (0.05, 0.16)], (0.75 + 0.10 * a, 3.7, -0.35), 'tiles', 12)
    barrel(F, -1.52, 0.62); barrel(F, -1.62, 1.08, 0.82); bench(F, 1.05, 1.30); return F.out


def barrel(F, x, z, k=1.0):
    m = 'timber'; prof = [(0.145, 0), (0.17, 0.10), (0.182, 0.24), (0.17, 0.38), (0.145, 0.48)]; F.turned([(r * k, h * k) for r, h in prof], (x, 0, z), m, 22); roundmap(F.out[-1], F.P(x, 0, z)[:2], 0.17, 0.5)
    lay = F.out[-1].data.uv_layers[0].data
    for l in lay: l.uv = (l.uv[1] * 0.5, l.uv[0] * 0.5)   # staves run up
    for h, r in ((0.05, 0.163), (0.15, 0.181), (0.33, 0.181), (0.43, 0.163)): F.turned([(r * k, (h - 0.016) * k), (r * k * 1.02, h * k), (r * k, (h + 0.016) * k)], (x, 0, z), 'iron', 22)


def bench(F, x, z):
    F.bar((x - 0.36, 0.25, z), (x + 0.36, 0.25, z), 0.05, 0.20, turn=(0, 1, 0))
    for s in (-1, 1): F.bar((x + s * 0.27, 0, z), (x + s * 0.27, 0.24, z), 0.05, 0.16)


def bezier(t):
    a, b = SPOT[6], SPOT[12]; c, _, o = pond(); m = 2 * (c + o * 0.10) - (a + b) / 2; return a * (1 - t) ** 2 + 2 * m * t * (1 - t) + b * t * t


def bridge():
    """An old packhorse bridge over the pond, from stone 6 to stone 12."""
    o = []; wall = photo_mat('wall', 'stone_wall_04', (1.05, 0.98, 0.88), 1024, 0.2, 1.0); cv = K('carved'); T = np.linspace(0, 1, 400); C = np.array([bezier(t) for t in T]); acc = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(C, axis=0), axis=1))]); S = acc[-1]; n = 30
    deck = lambda s: TOP - 0.03 + 1.12 * math.sin(math.pi * np.clip((s / S - 0.06) / 0.88, 0, 1)) ** 1.25
    under = lambda s: 0.86 * math.sqrt(max(0, 1 - ((s - S / 2) / 1.75) ** 2)) - 0.42 if abs(s - S / 2) < 1.75 else -0.5
    pt = lambda s: np.array([np.interp(s, acc, C[:, 0]), np.interp(s, acc, C[:, 1])])
    for i in range(n):
        s0, s1 = S * (0.06 + 0.88 * i / n), S * (0.06 + 0.88 * (i + 1) / n); sm = (s0 + s1) / 2; a, b = pt(s0), pt(s1); t = unit(b - a); nr = np.array([-t[1], t[0]]); ln = np.linalg.norm(b - a); y = deck(sm); g = math.atan2(deck(s1) - deck(s0), ln)
        X, Y = L(t[0] * math.cos(g), math.sin(g), t[1] * math.cos(g)), L(nr[0], 0, nr[1]); R = np.column_stack([X, Y, np.cross(X, Y)])
        if R[2, 2] < 0: R[:, 1] *= -1; R[:, 2] = np.cross(R[:, 0], R[:, 1])
        m = (a + b) / 2
        for k in range(3): q = m + nr * (k - 1) * 0.30; o.append(box((ln / math.cos(g) - 0.012, 0.285, 0.10), cv, L(q[0], y - 0.03 + RNG.normal(0, 0.006), q[1]), R, 0.012, segs=1))
        top, bot = y - 0.05, under(sm)
        for sg in (-1, 1):
            q = m + nr * sg * 0.50; R0 = np.column_stack([L(t[0], 0, t[1]), L(-t[1], 0, t[0]) * 1.0, (0, 0, 1)])
            if np.linalg.det(R0) < 0: R0[:, 1] *= -1
            h = top - bot
            if h > 0.03: w = box((ln + 0.02, 0.16, h), wall, L(q[0], (top + bot) / 2, q[1]), R0, 0); o.append(strip_uv(w, L(m[0], 0, m[1]), R0, sm))
            o.append(box((ln / math.cos(g) - 0.008, 0.15, 0.26), cv, L(q[0], y + 0.10, q[1]), R, 0.018, segs=1)); q = m + nr * sg * 0.505; o.append(box((ln / math.cos(g) - 0.006, 0.21, 0.07), cv, L(q[0], y + 0.26, q[1]), R, 0.016, segs=1))
        if h > 0.03: o.append(box((ln + 0.02, 0.90, 0.10), wall, L(m[0], bot + 0.05, m[1]), R0, 0)); boxmap(o[-1], 1.8)
    for sg in (-1, 1):   # the ring of voussoirs on both faces
        for k in range(17):
            a = math.pi * (k + 0.5) / 17; s = S / 2 - 1.85 * math.cos(a); y = 0.94 * math.sin(a) - 0.42; p = pt(s); e = 0.05; t = unit(pt(s + e) - pt(s - e)); nr = np.array([-t[1], t[0]]); q = p + nr * sg * 0.565
            d = unit(L(-t[0] * math.cos(a) / 1.85, math.sin(a) / 0.94, -t[1] * math.cos(a) / 1.85)); Y = L(nr[0], 0, nr[1]); R = np.column_stack([np.cross(Y, d), Y, d]); o.append(box((0.31, 0.10, 0.25), cv, L(q[0], y + 0.04, q[1]), R, 0.016, segs=1))
    for s, sg in ((0.05, -1), (0.05, 1), (0.95, -1), (0.95, 1)):
        p, t = pt(S * s), unit(pt(S * s + .05) - pt(S * s - .05)); q = p + np.array([-t[1], t[0]]) * sg * 0.51; F = At(q, t); F.block((0.30, 0.62, 0.30), (0, 0.29, 0), cv, 0.03); F.block((0.38, 0.08, 0.38), (0, 0.63, 0), cv, 0.02); lantern(F, 0, 0.67, 0); o += F.out
    return o


def strip_uv(ob, o, R, s0, scale=1.8):
    C = (coords(ob) - o) @ R; me = ob.data; lay = me.uv_layers.new(name='UVMap').data
    for p in me.polygons:
        n = np.abs(R.T @ np.array(p.normal))
        for li in p.loop_indices: c = C[me.loops[li].vertex_index]; lay[li].uv = ((c[1] if n[0] > n[1] else c[0] + s0) / scale, (c[1] if n[2] > .8 else c[2]) / scale)
    return ob


def well():
    F = At(SPOT[31] + out(31) * 1.45, -out(31)); cv = K('carved')
    for j in range(4):
        n = 13; h = 0.165
        for k in range(n):
            a = TAU * (k + 0.5 * (j % 2)) / n; r = 0.52 + RNG.normal(0, 0.007); o = np.array([math.cos(a), 0, math.sin(a)]); R = np.column_stack([F.D((-math.sin(a), 0, math.cos(a))), F.D(o), F.D((0, 1, 0))])
            if np.linalg.det(R) < 0: R[:, 0] *= -1
            F.add(box((TAU * 0.52 / n - 0.014, 0.17, h - 0.012), cv, F.P(o[0] * r, h * (j + 0.5) - 0.02, o[2] * r), R, 0.022, segs=2))
    F.turned([(0.40, 0.62), (0.62, 0.62), (0.635, 0.65), (0.63, 0.71), (0.60, 0.73), (0.42, 0.73), (0.40, 0.70)], (0, 0, 0), 'carved', 40); F.turned([(0.44, 0.02), (0.44, 0.10)], (0, 0, 0), flat('dark', (0.004, 0.006, 0.008), 0.05), 30)
    for s in (-1, 1): F.bar((s * 0.55, 0.55, 0), (s * 0.55, 1.72, 0), 0.10, 0.10); F.bar((s * 0.55, 1.35, 0), (s * 0.55, 1.62, 0.26), 0.05, 0.05); F.bar((s * 0.55, 1.35, 0), (s * 0.55, 1.62, -0.26), 0.05, 0.05)
    F.roof(1.25, 0.95, 1.62, 2.12, over=0.10, tile=0.14); F.pole([(-0.62, 1.22, 0), (0.72, 1.22, 0)], 0.045, 'timber', 12); F.pole([(0.72, 1.22, 0), (0.72, 1.04, 0), (0.86, 1.04, 0)], 0.016, 'iron', 6)
    rope = K('timber'); F.pole([(0.16 + 0.018 * k * 0.5, 1.22 + 0.055 * math.sin(k * 1.3), 0.055 * math.cos(k * 1.3)) for k in range(26)], 0.013, rope, 5); F.pole([(-0.2, 1.22, 0.05), (-0.20, 0.96, 0.05)], 0.010, rope, 5)
    F.turned([(0.075, 0), (0.095, 0.18), (0.085, 0.18), (0.07, 0.02)], (-0.20, 0.74, 0.05), 'timber', 16); F.pole([(-0.29, 0.90, 0.05), (-0.20, 0.99, 0.05), (-0.11, 0.90, 0.05)], 0.007, 'iron', 5)
    return F.out


def prison():
    F = At(SPOT[52] + out(52) * 1.75, -out(52)); wall = photo_mat('wall', 'stone_wall_04', (1.05, 0.98, 0.88), 1024, 0.2, 1.0); cv = K('carved'); c = F.P(0, 0, 0)
    F.out += [roundmap(lathe([(1.02, -0.2), (0.98, 0.35), (0.90, 0.50), (0.86, 2.5), (0.90, 2.62), (1.0, 2.74), (1.0, 3.02), (0.86, 3.02), (0.86, 2.86), (0.02, 2.86)], wall, 48, c, hard=30), c, 0.9, 1.8), lathe([(0.93, 0.48), (0.96, 0.52), (0.95, 0.60), (0.89, 0.63)], cv, 48, c)]
    for k in range(9):
        a = TAU * k / 9; R = np.column_stack([F.D((math.cos(a), 0, math.sin(a))), F.D((0, 1, 0)), F.D((-math.sin(a), 0, math.cos(a)))])
        if np.linalg.det(R) < 0: R[:, 2] *= -1
        F.add(boxmap(box((0.17, 0.34, 0.36), wall, F.P(0.93 * math.cos(a), 3.16, 0.93 * math.sin(a)), R, 0.02, segs=1), 1.8))
    dk = flat('dark', (0.006, 0.006, 0.007), 0.95); arch = lambda w, h, r: [(-w, 0), (-w, h)] + [(w * math.cos(t), h + r * math.sin(t)) for t in np.linspace(math.pi, 0, 11)] + [(w, 0)]
    F.flat(arch(0.40, 0.80, 0.36), 0.30, dk, (0, 0.06, 0.80)); F.pole([(x * 1.12, 0.05 + y * 1.03, 0.945) for x, y in arch(0.40, 0.80, 0.36)], 0.085, 'carved', 8)
    for x in np.linspace(-0.32, 0.32, 6): F.pole([(x, 0.05, 0.965), (x, 0.86 + 0.36 * math.sqrt(1 - (x / 0.4) ** 2) + 0.02, 0.965)], 0.021, 'iron', 8)
    for y in (0.30, 0.72): F.block((0.80, 0.055, 0.03), (0, y, 0.97), K('iron'), 0.006)
    F.block((0.12, 0.15, 0.05), (0.26, 0.51, 0.99), K('iron'), 0.012); F.turned([(0.03, 0), (0.03, 0.02)], (0.26, 0.51, 1.01), 'bronze', 10, (0, 0, 1))
    F.block((0.34, 0.42, 0.10), (0, 1.95, 0.84), dk, 0); 
    for x in (-0.09, 0, 0.09): F.pole([(x, 1.74, 0.90), (x, 2.16, 0.90)], 0.016, 'iron', 6)
    for y in (1.72, 2.18): F.block((0.48, 0.08, 0.16), (0, y, 0.87), cv, 0.015)
    for s in (-1, 1): F.pole([(s * 0.72, 1.35, 0.62), (s * 0.80, 1.40, 0.80)], 0.018, 'iron', 6); lantern(F, s * 0.80, 1.12, 0.82)
    F.block((1.3, 0.10, 0.5), (0, 0.01, 1.15), cv, 0.02); return F.out


def grave():
    F = At(SPOT[58] + out(58) * 1.35, -out(58)); cv = K('carved')
    def tomb(x, z, h, w, turn, tilt, kind):
        G = At(SPOT[58] + out(58) * 1.35 + (F.M @ np.array([x, 0, z]))[[0, 2]], (F.M @ np.array([math.sin(turn), 0, math.cos(turn)]))[[0, 2]]); G.M = G.M @ np.array([[math.cos(tilt), -math.sin(tilt), 0], [math.sin(tilt), math.cos(tilt), 0], [0, 0, 1]])
        top = [(w * math.cos(t), h + w * (0.9 if kind == 0 else 0.45) * math.sin(t)) for t in np.linspace(math.pi, 0, 13)]; G.flat([(-w, -0.1)] + top + [(w, -0.1)], 0.13, 'carved', (0, 0, 0), bevel=0.018); G.block((2 * w + 0.12, 0.12, 0.26), (0, 0.02, 0), cv, 0.02)
        for y in (0.62, 0.50, 0.38): G.block((w * 1.2, 0.018, 0.01), (0, h * y + 0.05, 0.066), flat('cut', (0.03, 0.028, 0.026), 0.9), 0)
        F.out.extend(G.out)
    tomb(0, -0.42, 0.72, 0.30, 0, 0.04, 0); tomb(-0.95, -0.60, 0.50, 0.22, 0.25, -0.12, 1); tomb(0.95, -0.72, 0.56, 0.22, -0.2, 0.10, 0); tomb(1.55, -0.15, 0.38, 0.18, -0.5, -0.08, 1); tomb(-1.55, -0.10, 0.42, 0.20, 0.5, 0.06, 0)
    earth = photo_mat('earth', 'forrest_ground_03', (0.75, 0.66, 0.55), 512, 0.2, 0.85)
    m = ball(F.P(0, -0.03, 0.12), (1, 1, 1), earth, 40); P = coords(m); c = F.P(0, -0.03, 0.12); Q = (P - c); X, Y, Z = F.D((1, 0, 0)), F.D((0, 1, 0)), F.D((0, 0, 1)); q = np.column_stack([Q @ X, Q @ Y, Q @ Z]); q *= [0.40, 0.13, 0.62]; q += 0.03 * np.array([[noise.noise(Vector(p * 7 + k * 9)) for k in range(3)] for p in q]); set_coords(m, c + np.outer(q[:, 0], X) + np.outer(q[:, 1], Y) + np.outer(q[:, 2], Z)); F.add(boxmap(m, 0.9))
    for k in range(23):   # the iron fence behind
        x = -2.0 + 4.0 * k / 22; z = -1.10 + 0.22 * (x / 2) ** 2 * 1.5; h = 0.78 + 0.03 * math.sin(k * 2.7); F.pole([(x, 0, z), (x + 0.01 * math.sin(k), h, z)], 0.013, 'iron', 6); F.turned([(0.012, 0), (0.028, 0.03), (0.003, 0.11)], (x + 0.01 * math.sin(k), h, z), 'iron', 6)
    for y in (0.16, 0.62): F.pole([(-2.0 + 4.0 * k / 22, y, -1.10 + 0.33 * ((-2.0 + 4.0 * k / 22) / 2) ** 2) for k in range(23)], 0.012, 'iron', 6)
    # A dead tree.
    bark = K('timber'); rng = np.random.default_rng(8)
    def limb(p, d, r, ln, depth):
        pts, rs = [p], [r]
        for i in range(5): d = unit(d + rng.normal(0, 0.20, 3) + np.array([0, 0.06, 0])); p = p + d * ln / 5; pts.append(p); rs.append(r * (1 - 0.13 * (i + 1)))
        F.add(tube([F.P(*q) for q in pts], rs, bark, res=9 if depth < 2 else 5)); boxmap(F.out[-1], 0.6)
        if depth < 3:
            for _ in range(3 if depth < 2 else 2): k = int(rng.integers(2, 6)); limb(pts[k], unit(d + rng.normal(0, 0.75, 3)), rs[k] * 0.68, ln * rng.uniform(0.45, 0.70), depth + 1)
    limb(np.array([-1.75, -0.1, -0.75]), np.array([0.15, 1, 0.05]), 0.12, 1.5, 0); return F.out


def skeleton():
    """Rises from the grave: skull, spine, ribs and reaching arms. Feet of the model at the ground."""
    F = At((0, 0), (0, 1)); b = K('bone'); dk = flat('dark', (0.01, 0.008, 0.006), 0.95); P = F.P
    F.add(ball(P(0, 0.86, 0.0), (0.112, 0.135, 0.118), b, 36)); F.add(ball(P(0, 0.795, 0.045), (0.080, 0.080, 0.075), b, 28))
    for s in (-1, 1): F.add(ball(P(s * 0.043, 0.845, 0.108), (0.031, 0.022, 0.034), dk, 18)); F.add(ball(P(s * 0.072, 0.795, 0.075), (0.022, 0.05, 0.015), b, 14))
    F.flat([(0, 0.032), (0.018, -0.014), (-0.018, -0.014)], 0.03, dk, (0, 0.800, 0.118))
    F.add(ball(P(0, 0.695, 0.052), (0.066, 0.072, 0.026), b, 24))
    for k in range(7): F.block((0.013, 0.024, 0.014), ((k - 3) * 0.0165, 0.742, 0.120 - 0.0022 * (k - 3) ** 2), b, 0.003); F.block((0.012, 0.022, 0.013), ((k - 3) * 0.0155, 0.713, 0.119 - 0.0022 * (k - 3) ** 2), b, 0.003)
    for k in range(17): y = 0.68 - 0.043 * k; z = -0.03 - 0.03 * math.sin(k / 16 * math.pi); F.turned([(0.022, 0), (0.030, 0.010), (0.022, 0.030)], (0, y, z), 'bone', 10)
    for k in range(8):
        y = 0.55 - 0.045 * k; w = 0.13 + 0.05 * math.sin((k + 1) / 9 * math.pi)
        for s in (-1, 1): F.pole([(s * w * math.sin(t) * 1.0, y - 0.055 * t / 2.7, -0.055 - (w * 0.72) * math.cos(t) + 0.05) for t in np.linspace(0.12, 2.75 if k < 6 else 1.9, 14)], 0.0115, 'bone', 7)
    F.block((0.035, 0.24, 0.014), (0, 0.42, 0.125), b, 0.006)
    for s in (-1, 1):
        F.pole([(s * 0.02, 0.60, 0.09), (s * 0.12, 0.625, 0.04), (s * 0.205, 0.60, -0.03)], 0.013, 'bone', 8); el, wr = np.array([s * 0.36, 0.52, 0.14]), np.array([s * 0.30, 0.78, 0.30]); sh = np.array([s * 0.21, 0.59, -0.02])
        F.add(tube([F.P(*(sh + (el - sh) * t)) for t in (0, .1, .5, .9, 1)], [0.028, 0.017, 0.013, 0.017, 0.026], b, res=9))
        for q in (-0.011, 0.011): F.add(tube([F.P(*(el + (wr - el) * t + np.array([q, 0, 0]))) for t in (0, .1, .5, .9, 1)], [0.017, 0.011, 0.008, 0.011, 0.015], b, res=7))
        for k in range(5): a = (k - 2) * 0.27; d = np.array([math.sin(a) + s * -0.05, math.cos(a), 0.25]); L_ = 0.15 if k not in (0, 4) else 0.12; p0 = wr + np.array([(k - 2) * 0.012, 0.012, 0]); F.add(tube([F.P(*(p0 + d * L_ * t + np.array([0, 0, 0.10 * t * t]))) for t in (0, .3, .36, .62, .68, 1)], [0.0095, 0.0065, 0.0095, 0.006, 0.0085, 0.004], b, res=6))
    return F.out


def pavilion():
    c = SPOT[LAST]; F = At(c, (0, 1)); m, g, cv = K('marble'), K('gold'), K('carved')
    for k, (r, h) in enumerate(((1.62, 0.055), (1.42, 0.115), (1.24, 0.175))): F.turned([(r, -0.12), (r, h - 0.02), (r - 0.015, h), (0.9, h)], (0, 0, 0), 'marble' if k else 'carved', 72)
    for k in range(8):
        a = TAU * (k + 0.5) / 8; x, z = 1.12 * math.cos(a), 1.12 * math.sin(a); F.turned([(0.125, 0.17), (0.125, 0.21), (0.105, 0.23), (0.118, 0.26), (0.095, 0.29)], (x, 0, z), 'marble', 28)
        F.turned([(0.088, 0.28), (0.090, 0.9), (0.074, 2.25)], (x, 0, z), 'marble', 48, wobble=lambda q, h: -0.09 * max(0, math.cos(q * 12)) ** 2); F.turned([(0.075, 2.23), (0.09, 2.25), (0.08, 2.28), (0.12, 2.38), (0.135, 2.40)], (x, 0, z), 'gold', 28)
    F.turned([(1.0, 2.40), (1.27, 2.40), (1.27, 2.50), (1.30, 2.52), (1.30, 2.62), (1.38, 2.67), (1.38, 2.72), (0.95, 2.72)], (0, 0, 0), 'marble', 80)
    for k in range(40): a = TAU * k / 40; F.add(ball(F.P(1.315 * math.cos(a), 2.57, 1.315 * math.sin(a)), 0.026, g, 10))
    F.turned([(1.22 * math.cos(t) + 0.004, 2.72 + 1.02 * math.sin(t)) for t in np.linspace(0, math.pi / 2, 24)], (0, 0, 0), 'gold', 96, wobble=lambda q, h: 0.030 * abs(math.cos(q * 8)) ** 0.5); F.turned([(1.15 * math.cos(t), 2.66 + 0.95 * math.sin(t)) for t in np.linspace(0, 1.5, 12)], (0, 0, 0), 'marble', 48); F.out[-1].data.flip_normals()
    F.turned([(0.20, 3.70), (0.22, 3.76), (0.12, 3.80), (0.10, 3.88), (0.17, 3.95), (0.13, 4.02), (0.05, 4.05)], (0, 0, 0), 'gold', 32); o = F.flat([p * 0.42 for p in smooth_outline(GOOSE, 2)], 0.13, 'gold', (0, 4.33, 0), bevel=0.035); return F.out


def gate():
    d = unit(SPOT[1] - SPOT[0]); F = At(SPOT[0], d); cv = K('carved'); wall = photo_mat('wall', 'stone_wall_04', (1.05, 0.98, 0.88), 1024, 0.2, 1.0)
    for s in (-1, 1):
        x = s * 1.35; F.block((0.52, 1.1, 0.52), (x, 0.5, 0), wall, 0.04, 1.8); F.block((0.64, 0.11, 0.64), (x, 1.10, 0), cv, 0.025); F.bar((x, 1.1, 0), (x, 2.45, 0), 0.17, 0.17); F.bar((x, 1.75, 0), (x - s * 0.55, 2.36, 0), 0.10, 0.10); lantern(F, x, 1.60, 0.24); F.pole([(x, 1.92, 0.08), (x, 1.92, 0.25)], 0.012, 'iron', 6)
    F.bar((-1.75, 2.45, 0), (1.75, 2.45, 0), 0.18, 0.20); F.bar((-1.5, 2.02, 0.0), (1.5, 2.02, 0.0), 0.08, 0.09); F.roof(3.3, 0.62, 2.56, 2.90, over=0.10, tile=0.13)
    F.block((1.9, 0.36, 0.06), (0, 2.22, 0.06), K('timber'), 0.02, 1)
    for s, z in ((1, 0.095), (-1, -0.005)): F.add(text('Goose Trail', F.P(0, 2.22, z), F.D((s, 0, 0)), F.D((0, 1, 0)), 0.25, K('gold'), 0.02))
    return F.out


def jetty():
    a = JETTY; d = np.array([math.cos(a), math.sin(a)]); F = At(d * 14.6, d)
    for k in range(27): F.bar((-0.52 + RNG.normal(0, .02), -0.02, 0.19 * k), (0.52 + RNG.normal(0, .02), -0.02 + RNG.normal(0, .006), 0.19 * k), 0.045, 0.17, turn=(0, 1, 0))
    for s in (-1, 1):
        F.bar((s * 0.42, -0.10, -0.1), (s * 0.42, -0.10, 5.05), 0.09, 0.09)
        for z in (0.9, 2.2, 3.6, 5.0): F.pole([(s * 0.52, -2.2, z), (s * 0.52, 0.42, z)], 0.065, 'timber', 12); boxmap(F.out[-1], 1); F.turned([(0.075, 0.30), (0.082, 0.33), (0.075, 0.36)], (s * 0.52, 0, z), 'iron', 12)
    lantern(F, 0.52, 0.42, 5.0)
    B = At(d * 14.6 + (F.M @ np.array([1.25, 0, 4.1]))[[0, 2]], (F.M @ np.array([0.12, 0, 1]))[[0, 2]], WATER + 0.02)   # a rowing boat
    hull = lambda u, v: (lambda w, t: (w * math.sin(v * math.pi - math.pi / 2) * 0.46, -0.16 + (0.33 + 0.12 * (2 * u - 1) ** 2) * (1 - math.cos((v - 0.5) * math.pi) ** 0.8), (u - 0.5) * 2.2))(max(0.03, (1 - abs(2 * u - 1) ** 2.4)) ** 0.75, 0)
    o = sheet(lambda u, v: B.P(*hull(u, v)), 28, 15, K('timber'), 'hull'); mod(o, 'SOLIDIFY', thickness=0.035, offset=0); lay = o.data.uv_layers.new(name='UVMap').data; C = (coords(o) - B.P(0, 0, 0)) @ np.column_stack([B.D((1, 0, 0)), B.D((0, 1, 0)), B.D((0, 0, 1))])
    for i, l in enumerate(o.data.loops): c = C[l.vertex_index]; lay[i].uv = (c[2], c[1] + abs(c[0]) * 0.6)
    B.add(o)
    for z in (-0.45, 0.35): B.bar((-0.41, 0.06, z), (0.41, 0.06, z), 0.035, 0.20, turn=(0, 1, 0))
    for s in (-1, 1): B.bar((s * 0.30, 0.12, -0.75), (s * 0.22, 0.16, 0.95), 0.035, 0.035); B.bar((s * 0.225, 0.16, 0.75), (s * 0.20, 0.17, 1.12), 0.02, 0.12)
    return F.out + B.out


def rocks():
    m = photo_mat('boulder', 'mossy_rock', (1, 1, 1), 1024, 0.15, 0.95); o = []
    for k in range(64):
        a = TAU * (k + RNG.uniform(-0.4, 0.4)) / 64; big = k % 7 == 0; r = shore(a) + RNG.uniform(-0.9, 1.6); s = RNG.uniform(0.55, 1.0) if big else RNG.uniform(0.12, 0.42)
        if abs((a - JETTY + math.pi) % TAU - math.pi) < 0.16: continue
        x, z = r * math.cos(a), r * math.sin(a)
        b = rock(L(x, height(x, z) + s * 0.12, z), s, m, 300 + k)
        if not big: mod(b, 'DECIMATE', ratio=0.4)
        o.append(boxmap(b, 1.6))
    c, t, e = pond()
    for k in range(20):
        a = TAU * k / 20 + RNG.uniform(-.1, .1); p = c + t * math.cos(a) * 2.85 + e * math.sin(a) * 1.25; s = RNG.uniform(0.09, 0.24); b = rock(L(p[0], height(*p) + s * 0.1, p[1]), s, m, 500 + k); mod(b, 'DECIMATE', ratio=0.3); o.append(boxmap(b, 1.6))
    return o


def finish(o):
    for x in o:
        if not x.data.uv_layers: boxmap(x, 1)
    return o


def scenes():
    for name, parts in dict(village=(inn, well, gate, jetty), stonework=(bridge, prison, grave, pavilion), rocks=(rocks,)).items():
        reset(); o = []
        for f in parts: q = f(); print(' ', f.__name__, sum(tris(x) for x in q), flush=True); o += q
        write(finish(o), name)
    reset(); write(finish(skeleton()), 'skeleton')


def leaves(hull, rng, n=14000):
    """Box leaves all over a hedge: folded blades, lit like the hedge they
    clothe. UV: a number per leaf, and the way along it."""
    me = hull.data; me.calc_loop_triangles(); C, N = coords(hull), normals(hull); T = np.array([t.vertices[:] for t in me.loop_triangles])
    A = np.linalg.norm(np.cross(C[T[:, 1]] - C[T[:, 0]], C[T[:, 2]] - C[T[:, 0]]), axis=1); A[C[T].mean(1)[:, 2] < 0.02] = 0
    A *= 1 + 1.3 * np.clip(N[T].mean(1)[:, 2], 0, 1)   # denser on top, where the light and the camera are
    pick = rng.choice(len(T), n, p=A / A.sum()); w = rng.dirichlet((1, 1, 1), n); P = (C[T[pick]] * w[:, :, None]).sum(1); M = (N[T[pick]] * w[:, :, None]).sum(1)
    V, F, UV, NV = [], [], [], []
    for p, m in zip(P, M):
        m = unit(m); s = unit(np.cross(m, rng.normal(size=3))); lean = rng.uniform(0.25, 1.15); t = unit(s * math.cos(lean) + m * math.sin(lean) + np.array([0, 0, 0.35]))
        x = unit(np.cross(t, m)); up = np.cross(x, t); L = rng.uniform(0.044, 0.070); W = L * rng.uniform(0.26, 0.34); k = len(V); id_ = rng.uniform(0.02, 0.98); r = p - m * 0.012
        for a, b, c, v in ((0, 0, 0, 0), (0.42, -1, 0.25, 0.42), (0.42, 1, 0.25, 0.42), (1, 0, -0.10, 1), (0.45, 0, 0, 0.45)): V.append(r + t * L * a + x * W * b + up * W * c); UV.append((id_, v)); NV.append(unit(m * 0.75 + up * 0.65 + rng.normal(size=3) * 0.10))
        F += [[k, k + 1, k + 4], [k + 1, k + 3, k + 4], [k, k + 4, k + 2], [k + 4, k + 3, k + 2]]
    ob = mesh('leaves', V, F, K('leaf')); lay = ob.data.uv_layers.new(name='UVMap').data
    for li, l in enumerate(ob.data.loops): lay[li].uv = UV[l.vertex_index]
    ob.data.shade_smooth(); ob.data.normals_split_custom_set_from_vertices([tuple(q) for q in NV]); return ob


def hedge():
    """A clipped maze, 5 x 5 rooms, grown as one lump and roughened."""
    reset(); F = At(SPOT[42] + out(42) * 2.12, -out(42)); m = K('hedge'); rng = np.random.default_rng(6); n = 5; q = 0.54; seen = {(2, 0)}; open_ = set(); st = [(2, 0)]
    while st:
        x, y = st[-1]; nb = [(x + a, y + b) for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1)) if 0 <= x + a < n and 0 <= y + b < n and (x + a, y + b) not in seen]
        if not nb: st.pop(); continue
        c = nb[rng.integers(len(nb))]; open_.add(frozenset([(x, y), c])); seen.add(c); st.append(c)
    w = 0.19; H = 0.62; bx = lambda x0, z0, x1, z1, h=H: F.block((abs(x1 - x0) + w, h, abs(z1 - z0) + w), ((x0 + x1) / 2, h / 2 - 0.03, (z0 + z1) / 2), m, 0)
    X = lambda i: (i - n / 2) * q; Z = lambda j: (n / 2 - j) * q
    for i in range(n):
        for j in range(n + 1):
            if not (0 < j < n and frozenset([(i, j - 1), (i, j)]) in open_) and not (j == 0 and i == 2) : bx(X(i), Z(j), X(i + 1), Z(j))
            if not (0 < j < n and frozenset([(j - 1, i), (j, i)]) in open_): bx(X(j), Z(i), X(j), Z(i + 1))
    for i in (0, n):
        for j in (0, n): F.block((0.36, 0.86, 0.36), (X(i), 0.40, Z(j)), m, 0); F.add(ball(F.P(X(i), 1.0, Z(j)), 0.22, m, 20))
    F.turned([(0.30, 0), (0.24, 0.3), (0.05, 0.36)], (0, 0, 0), 'hedge', 20); ob = join(F.out, 'hedge'); mod(ob, 'REMESH', mode='VOXEL', voxel_size=0.045); C, N = coords(ob), normals(ob)
    set_coords(ob, C + N * np.array([0.050 * noise.noise(Vector(p * 9)) + 0.035 * noise.noise(Vector(p * 23)) for p in C])[:, None]); ob.data.materials.clear(); ob.data.materials.append(m); mod(ob, 'DECIMATE', ratio=min(1, 16000 / tris(ob))); ob.data.shade_smooth(); write([boxmap(ob, 1), leaves(ob, rng)], 'hedge')


def cage():
    """Falls over a goose that is locked up; centre at the ground."""
    F = At((0, 0), (0, 1))
    # Hoops, not turned rings: `turned` closes its profile over the axis.
    for y in (0.04, 0.62, 1.12): F.pole([(0.452 * math.cos(t), y, 0.452 * math.sin(t)) for t in np.linspace(0, TAU, 49)], 0.021, 'iron', 8)
    for k in range(14): a = TAU * k / 14; F.pole([(0.452 * math.cos(a), 0.03, 0.452 * math.sin(a)), (0.452 * math.cos(a), 1.14, 0.452 * math.sin(a)), (0.36 * math.cos(a), 1.36, 0.36 * math.sin(a)), (0.05 * math.cos(a), 1.52, 0.05 * math.sin(a))], 0.0135, 'iron', 7)
    F.turned([(0.07, 1.48), (0.09, 1.53), (0.03, 1.60)], (0, 0, 0), 'iron', 16); F.pole([(0.055 * math.cos(t), 1.65 + 0.055 * math.sin(t), 0) for t in np.linspace(0, TAU, 14)], 0.012, 'iron', 6); return F.out


def die():
    """A bone die with rounded edges and drilled pips, one metre across; faces as lib/pieces expects."""
    reset(); o = box((1, 1, 1), K('bone'), (0, 0, 0), None, 0); mod(o, 'BEVEL', width=0.13, segments=6); mod(o, 'SUBSURF', levels=1, subdivision_type='SIMPLE'); bpy_faces = {1: ((0, 1, 0), (1, 0, 0), (0, 0, 1)), 2: ((0, 0, 1), (1, 0, 0), (0, 1, 0)), 3: ((1, 0, 0), (0, 0, 1), (0, 1, 0)), 4: ((-1, 0, 0), (0, 0, 1), (0, 1, 0)), 5: ((0, 0, -1), (1, 0, 0), (0, 1, 0)), 6: ((0, -1, 0), (1, 0, 0), (0, 0, 1))}
    H = 0.27; pips = {1: [(0, 0)], 2: [(-H, -H), (H, H)], 3: [(-H, -H), (0, 0), (H, H)], 4: [(-H, -H), (H, -H), (-H, H), (H, H)], 5: [(-H, -H), (H, -H), (0, 0), (-H, H), (H, H)], 6: [(-H, -H), (H, -H), (-H, 0), (H, 0), (-H, H), (H, H)]}; parts = [o]; ink = K('gold')
    cut = []
    for k, (n, u, v) in bpy_faces.items():
        for a, b in pips[k]:
            p = L(*(np.array(n) * 0.5 + np.array(u) * a + np.array(v) * b)); N = L(*n); r = 0.125 if k == 1 else 0.092; cut.append(ball(p + N * r * 0.45, r, K('bone'), 24)); parts.append(lathe([(r * 0.80, -0.052), (r * 0.72, -0.066), (0.004, -0.072)], ink, 20, p, N))
    c = join(cut, 'cut'); mod(o, 'BOOLEAN', operation='DIFFERENCE', object=c, solver='EXACT'); bpy.data.objects.remove(c); sharpen(o, 40); write(finish(parts), 'die')


def parts(): die(); reset(); write(finish(cage()), 'cage')


if __name__ == '__main__':
    for w in [a for a in sys.argv[1:] if a[0] != '-'] or ['land', 'stones', 'scenes', 'hedge', 'parts']: globals()[w]()
