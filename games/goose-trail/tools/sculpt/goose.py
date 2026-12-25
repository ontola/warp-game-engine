"""The goose, sculpted feather by feather and baked: python goose.py
[stand|fly|wing|scarf] [--view]. Uses Hidden Armies' sculpting kit.

One unit is the height of a standing goose; it looks along +Y (the game's
-Z). stand: wings folded. fly: no wings, legs tucked, neck stretched. wing:
one spread left wing, its shoulder at the origin (the game mirrors it).
scarf: the neckerchief for both poses, drawn in the player's colour."""
import sys, os
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../../hidden-armies/tools/sculpt'))
from kit import *

HERE = os.path.dirname(os.path.abspath(__file__)); OUT = os.path.join(HERE, '../../assets/goose')


def plumage():
    """White down: soft scales, warm in the hollows, a little grey."""
    def f(N):
        cav = N.ramp(N.cavity(0.035), 0.25, 0.95); n = N.noise(7, 5); fine = N.noise(90, 4)
        col = N.mix(N.ramp(n, 0.35, 0.72), (0.80, 0.77, 0.71), (0.66, 0.62, 0.55))
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, cav), 0.85), col, (0.25, 0.20, 0.145))
        h = N.math('ADD', N.math('MULTIPLY', fine, 0.45), N.math('MULTIPLY', N.voronoi(46, 'SMOOTH_F1'), 0.9))
        return col, 0.82, 0.0, h
    return material('plumage', f, bump=0.004)


def quill(name='quill', tone=1.0):
    """A feather blade: barbs either side of a pale shaft (UV: u across, v along)."""
    def f(N):
        uv = N.new('ShaderNodeSeparateXYZ'); N.put(uv.inputs[0], N.new('ShaderNodeTexCoord').outputs['UV'])
        across = N.math('ABSOLUTE', N.math('SUBTRACT', uv.outputs['X'], 0.5))
        shaft = N.ramp(across, 0.055, 0.02)
        barb = N.math('SINE', N.math('MULTIPLY', N.math('SUBTRACT', uv.outputs['Y'], N.math('MULTIPLY', across, 0.45)), 260.0))
        cav = N.ramp(N.cavity(0.02), 0.2, 0.95)
        base = tuple(c * tone for c in (0.80, 0.775, 0.72))
        col = N.mix(N.ramp(N.noise(9, 4), 0.35, 0.7), base, tuple(c * 0.80 for c in base))
        col = N.mix(N.math('MULTIPLY', N.ramp(across, 0.30, 0.5), 0.35), col, tuple(c * 0.62 for c in base))
        col = N.mix(shaft, col, (0.70, 0.60, 0.44))
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, cav), 0.85), col, (0.22, 0.175, 0.13))
        h = N.math('ADD', N.math('MULTIPLY', shaft, 0.9), N.math('MULTIPLY', barb, 0.12))
        return col, 0.70, 0.0, h
    return material(name, f, bump=0.0035)


def horn():
    def f(N):
        n = N.noise(16, 5); cav = N.ramp(N.cavity(0.025), 0.2, 0.95)
        col = N.mix(N.ramp(n, 0.3, 0.7), (0.72, 0.215, 0.025), (0.60, 0.135, 0.018))
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, cav), 0.8), col, (0.13, 0.03, 0.01))
        return col, N.math('MULTIPLY_ADD', n, 0.2, 0.30), 0.0, N.math('ADD', N.math('MULTIPLY', N.voronoi(75, 'DISTANCE_TO_EDGE'), 0.5), N.math('MULTIPLY', n, 0.3))
    return material('horn', f, bump=0.004)


def eye(): return flat('eye', (0.006, 0.010, 0.022), 0.06)


def spline(pts, n):
    """Catmull-Rom through rows of numbers."""
    P = np.array(pts, float); P = np.vstack([2 * P[0] - P[1], P, 2 * P[-1] - P[-2]]); out = []
    m = len(P) - 3
    for i in range(n):
        t = i / (n - 1) * m; k = min(int(t), m - 1); t -= k; a, b, c, d = P[k:k + 4]
        out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    return np.array(out)


def loft(rows, mat, n=90, res=56, name='loft', keel=0.0):
    """rows: y, z, half width, half height; rings stand square to the spine."""
    S = spline(rows, n); V, F = [], []
    for i, (y, z, w, h) in enumerate(S):
        a, b = S[max(0, i - 1)], S[min(n - 1, i + 1)]; t = unit(np.array([0, b[0] - a[0], b[1] - a[1]])); up = np.cross((1, 0, 0), t)
        for k in range(res):
            q = TAU * k / res; s, c = math.sin(q), math.cos(q)
            squash = 1 - keel * max(0, -c) ** 2 * 0.25
            V.append(np.array([0, y, z]) + np.array([1, 0, 0]) * s * max(w, 1e-3) * squash + up * c * max(h, 1e-3))
    for i in range(n - 1):
        for k in range(res):
            l = (k + 1) % res; F.append([i * res + k, i * res + l, (i + 1) * res + l, (i + 1) * res + k])
    F.append(list(range(res))[::-1]); F.append([(n - 1) * res + k for k in range(res)])
    return fix(mesh(name, V, F, mat))


def furrows(ob, rows, lo, hi):
    """The long wavy grooves of a goose's neck feathers, from lo to hi along the spine."""
    S = spline(rows, 300); C = coords(ob); D = np.zeros(len(C))
    for i, p in enumerate(C):
        k = int(np.argmin((S[:, 0] - p[1]) ** 2 + (S[:, 1] - p[2]) ** 2)); t = k / 299
        if not lo < t < hi: continue
        q = math.atan2(p[0], (p[2] - S[k, 1]) + (p[1] - S[k, 0])); fade = min(1, (t - lo) / 0.06, (hi - t) / 0.05)
        w = 13 * q + 2.6 * noise.noise(Vector((q * 1.5, t * 26, 1))) + 5 * t
        D[i] = fade * (0.0030 * (abs(math.sin(w)) ** 0.6 - 0.7) + 0.0012 * noise.noise(Vector((q * 9, t * 120, 4))))
    set_coords(ob, C + normals(ob) * D[:, None]); return ob


def feather(root, tip, up, width, mat, camber=0.10, curl=0.05, sweep=0.0, round_=0.5, nu=9, nv=22):
    """A blade from root to tip; `up` is the outside. round_ = blunt end."""
    root, tip = np.asarray(root, float), np.asarray(tip, float); d = tip - root; L = np.linalg.norm(d); t = d / L
    up = unit(np.asarray(up, float) - np.dot(up, t) * t); side = np.cross(t, up)
    def wide(v):
        return (0.30 + 0.70 * min(1, v / 0.30) ** 0.7) * (1 - max(0, (v - (1 - round_ * 0.55)) / (round_ * 0.55)) ** 2.2) ** 0.5 if v < 0.999 else 0.03
    V, UV, F = [], [], []
    for j in range(nv):
        v = j / (nv - 1); w = width * wide(v)
        c = root + d * v + side * sweep * L * v * v - up * curl * L * v * v
        for i in range(nu):
            u = i / (nu - 1); x = 2 * u - 1
            V.append(c + side * x * w - up * (camber * w * x * x)); UV.append((u, v * L * 3))
    for j in range(nv - 1):
        for i in range(nu - 1): F.append([j * nu + i, j * nu + i + 1, (j + 1) * nu + i + 1, (j + 1) * nu + i])
    ob = mesh('feather', V, F, mat); lay = ob.data.uv_layers.new(name='UVMap').data
    for li, lo in enumerate(ob.data.loops): lay[li].uv = UV[lo.vertex_index]
    mod(ob, 'SOLIDIFY', thickness=0.0035, offset=0)
    ob['keep'] = 0.7
    return ob


def head(at, pitch, white, beak):
    """Skull, cheeks, beak with nostril and grin line, eyes with their rings."""
    at = np.asarray(at, float); c, s = math.cos(pitch), math.sin(pitch)
    R = np.array([[1, 0, 0], [0, c, s], [0, -s, c]]).T   # local y forward
    P = lambda x, y, z: at + R @ np.array([x, y, z], float)
    out = [ball(P(0, 0, 0.004), (0.050, 0.078, 0.053), white, 64, R), ball(P(0, 0.040, -0.008), (0.040, 0.052, 0.040), white, 48, R)]
    for o in out: o['keep'] = 2.2
    # Beak: high at the brow, broad and flat at the tip; two mandibles.
    for sg, z0 in ((1, 0.0), (-1, -0.004)):
        rows = []
        for v in np.linspace(0, 1, 26):
            y = 0.066 + 0.112 * v; w = 0.032 * (1 - 0.18 * v) * (1 - max(0, (v - 0.80) / 0.2) ** 2.5) ** 0.5 if v < 1 else 0.004
            h = (0.040 * (1 - v) ** 1.25 + 0.0105 * (1 - v ** 6)) if sg > 0 else (0.018 * (1 - v) ** 0.8 + 0.006 * (1 - v ** 6))
            rows.append((y, w, max(h, 0.001), -0.013 * v - 0.012))
        res = 28; V, F = [], []
        for y, w, h, z in rows:
            for k in range(res):
                a = TAU * k / res; q = math.sin(a); u = math.cos(a)
                up = u * h if u * sg > 0 else u * 0.004
                V.append(P(w * q * (1 if abs(q) < 0.98 else 1.03), y, z + z0 + up))
        for j in range(len(rows) - 1):
            for k in range(res): l = (k + 1) % res; F.append([j * res + k, j * res + l, (j + 1) * res + l, (j + 1) * res + k])
        F.append(list(range(res))[::-1]); F.append([(len(rows) - 1) * res + k for k in range(res)])
        o = fix(mesh('beak', V, F, beak)); o['keep'] = 1.5; out.append(o)
    for x in (-1, 1):
        n = unit(R @ np.array([x, 0.30, 0.25])); p = P(x * 0.0425, 0.026, 0.017)
        out.append(ball(p, 0.0125, eye(), 24)); out[-1]['keep'] = 5.0
        ring = []
        a1 = unit(np.cross(n, (0, 0, 1))); a2 = np.cross(n, a1)
        for k in range(24): q = TAU * k / 24; ring.append(p + n * 0.0045 + (a1 * math.cos(q) * 1.15 + a2 * math.sin(q)) * 0.0118)
        out.append(tube(ring, 0.0030, beak, cyclic=True, res=10)); out[-1]['keep'] = 4.0
        out.append(ball(P(x * 0.018, 0.112, 0.006), (0.004, 0.009, 0.004), flat('nostril', (0.03, 0.008, 0.004), 0.8), 12, R))
    return out


def leg(x, beak, white, tuck=False):
    out = []
    if tuck:
        p = [(x, -0.10, 0.34), (x, -0.22, 0.31), (x, -0.36, 0.325)]; out.append(tube(p, [0.020, 0.013, 0.012], beak, res=12))
        foot, R = np.array([x, -0.36, 0.325]), rot((1, 0, 0), math.radians(165))
    else:
        out.append(ball((x, -0.02, 0.245), (0.050, 0.070, 0.075), white, 32))
        p = [(x, -0.02, 0.22), (x * 1.02, -0.032, 0.13), (x * 1.04, -0.012, 0.022)]; out.append(tube(spline(p, 12), [0.021] * 3 + [0.0145] * 6 + [0.017] * 3, beak, res=14))
        foot, R = np.array([x * 1.04, -0.012, 0.0]), np.eye(3)
    tips = [np.array([math.sin(a) * L, math.cos(a) * L, 0]) for a, L in ((-0.52, 0.125), (0.0, 0.145), (0.52, 0.125))]
    heel = np.array([0, -0.012, 0.020])
    for t in tips:
        q = [heel, heel * 0.4 + t * 0.35 + (0, 0, 0.016), t * 0.72 + np.array([0, 0, 0.014]), t + np.array([0, 0, 0.007])]
        out.append(tube([foot + R @ a for a in spline(q, 12)], list(np.linspace(0.0135, 0.0070, 12)), beak, res=10))
        out.append(ball(foot + R @ (t + np.array([0, 0.004, 0.006])), 0.0075, flat('claw', (0.10, 0.055, 0.03), 0.5), 10))
    V = [heel * [1, 1, 0.6]]; F = []
    m = 8   # the web, scalloped between the toes
    for i in range(2):
        for k in range(m + 1):
            u = k / m; e = tips[i] * (1 - u) + tips[i + 1] * u; V.append(e * (0.98 - 0.16 * math.sin(u * math.pi)) + np.array([0, 0, 0.0075]))
    for i in range(2):
        for k in range(m): F.append([0, 1 + i * (m + 1) + k + 1, 1 + i * (m + 1) + k])
    w = mesh('web', [foot + R @ np.asarray(v) for v in V], F, beak); mod(w, 'SOLIDIFY', thickness=0.005, offset=0); out.append(w)
    return out


BODY = [(-0.40, 0.475, 0.030, 0.012), (-0.33, 0.455, 0.075, 0.042), (-0.24, 0.425, 0.120, 0.092), (-0.12, 0.385, 0.160, 0.138), (0.0, 0.372, 0.178, 0.160),
        (0.105, 0.392, 0.165, 0.160), (0.180, 0.455, 0.122, 0.122), (0.205, 0.545, 0.078, 0.080), (0.190, 0.640, 0.054, 0.058), (0.170, 0.735, 0.044, 0.048), (0.180, 0.830, 0.041, 0.045), (0.215, 0.900, 0.042, 0.045)]
FLY = [(-0.40, 0.42, 0.030, 0.012), (-0.33, 0.415, 0.075, 0.040), (-0.24, 0.405, 0.120, 0.085), (-0.12, 0.392, 0.155, 0.125), (0.0, 0.390, 0.168, 0.140),
       (0.11, 0.402, 0.150, 0.130), (0.20, 0.425, 0.108, 0.096), (0.29, 0.450, 0.068, 0.066), (0.39, 0.470, 0.050, 0.052), (0.49, 0.485, 0.042, 0.045), (0.58, 0.495, 0.041, 0.044), (0.62, 0.500, 0.040, 0.042)]


def scales(rows, mat, rng, lo=0.02, hi=0.62, step=0.030, size=0.052, skip=None):
    """Small overlapping feathers over the body, tail first."""
    S = spline(rows, 200); out = []; n = int((hi - lo) / step * 1.0)
    for i in range(n):
        t = lo + (hi - lo) * i / n; k = int(t * 199); y, z, w, h = S[k]; a, b = S[max(0, k - 1)], S[min(199, k + 1)]
        T = unit(np.array([0, b[0] - a[0], b[1] - a[1]])); up = np.cross((1, 0, 0), T); m = max(5, int(TAU * (w + h) / 2 / (size * 0.72)))
        for j in range(m):
            q = TAU * (j + 0.5 * (i % 2)) / m + rng.normal(0, 0.03); s, c = math.sin(q), math.cos(q)
            p = np.array([0, y, z]) + np.array([1, 0, 0]) * s * w + up * c * h; nrm = unit(np.array([1, 0, 0]) * s / max(w, .01) + up * c / max(h, .01))
            if skip and skip(p): continue
            L = size * rng.uniform(0.9, 1.25) * min(1, 0.4 + (w + h) * 2.6)
            out.append(feather(p - nrm * 0.004, p - T * L + nrm * 0.007, nrm, L * 0.40, mat, 0.3, 0.02, 0, 0.9, 5, 7))
    return out


def fan(y, z, white, tip=0.15, n=9):
    """The tail."""
    out = []
    for i in range(n):
        a = (i / (n - 1) - 0.5) * 1.05; k = abs(i - (n - 1) / 2)
        r = np.array([math.sin(a) * 0.05, y + 0.06, z - 0.004 * k]); d = np.array([math.sin(a), -math.cos(a), 0.20])
        out.append(feather(r, r + d * (tip + 0.05 - 0.004 * k), (0, 0.2, 1), 0.026, white, 0.12, -0.06, 0, 0.6))
    return out


def folded(side, q):
    """A closed wing: coverts in rows over secondaries over long primaries,
    every blade laid on the flank so none sinks into the body."""
    out = []; s = side; S = spline(BODY, 200)[:125]; C, A = np.array([0.112, -0.045, 0.425]), np.array([0.070, 0.235, 0.108])
    def flank(y, z):
        k = int(np.argmin(np.abs(S[:, 0] - y))); _, cz, w, h = S[k]; u = min(0.97, abs((z - cz) / h)); x = w * math.sqrt(1 - u * u) if y > S[0, 0] else 0.03
        e = 1 - ((y - C[1]) / A[1]) ** 2 - ((z - C[2]) / A[2]) ** 2
        return max(x, C[0] + A[0] * math.sqrt(e)) if e > 0 else x
    P = lambda y, z, o: np.array([s * (flank(y, z) + o), y, z])
    out.append(ball((s * C[0], C[1], C[2]), tuple(A), plumage(), 48))
    out_n = lambda z: unit(np.array([s, 0, (z - 0.40) * 5.0]))
    for i in range(7):   # primaries, crossing over the rump
        y1 = -0.475 + 0.026 * i; out.append(feather(P(-0.13, 0.418 + 0.013 * i, 0.004 + 0.003 * i), np.array([s * (0.050 - 0.004 * i), y1, 0.480 + 0.011 * i]), (s, 0, 0.8), 0.026, q, 0.12, 0.02, 0, 0.45))
    for y0, slope, L, w, n, off in ((-0.055, 0.10, 0.205, 0.027, 9, 0.014), (0.015, 0.10, 0.150, 0.024, 9, 0.022), (0.070, 0.09, 0.110, 0.021, 9, 0.029), (0.110, 0.08, 0.080, 0.018, 9, 0.035), (0.140, 0.06, 0.055, 0.015, 8, 0.040)):
        for i in range(n):
            u = i / (n - 1); z = 0.340 + 0.180 * u; y = y0 - slope * abs(u - 0.62) * 1.3; z1 = z + L * (0.30 - 0.22 * u)
            out.append(feather(P(y, z, off), P(y - L, z1, off - 0.012), out_n(z), w, q, 0.22, 0.0, 0, 0.75, 7, 14))
    return out


def stand():
    white, q, b = plumage(), quill(), horn(); rng = np.random.default_rng(3)
    out = [furrows(loft(BODY, white, 340, 240, keel=0.3), BODY, 0.60, 0.985)] + scales(BODY, white, rng, 0.05, 0.60, skip=lambda p: abs(p[0]) > 0.10 and 0.33 < p[2] < 0.50 and -0.25 < p[1] < 0.10)
    out += head((0, 0.238, 0.930), math.radians(-6), white, b) + fan(-0.36, 0.475, q)
    for s in (-1, 1): out += folded(s, q) + leg(s * 0.068, b, white)
    return out


def fly():
    white, q, b = plumage(), quill(), horn(); rng = np.random.default_rng(4)
    out = [furrows(loft(FLY, white, 340, 240, keel=0.3), FLY, 0.60, 0.985)] + scales(FLY, white, rng, 0.05, 0.62) + head((0, 0.665, 0.512), math.radians(2), white, b) + fan(-0.36, 0.425, q, 0.17, 11)
    for s in (-1, 1): out += leg(s * 0.055, b, white, True)
    return out


def wing():
    """The left wing (towards -X), spread flat, leading edge forward (+Y)."""
    q, q2 = quill(), quill('quill_grey', 0.93); white = plumage(); out = []
    arm = spline([(0, 0.04, 0, 0.040), (-0.14, 0.095, 0.022, 0.032), (-0.32, 0.085, 0.030, 0.024), (-0.48, 0.055, 0.020, 0.015), (-0.60, 0.0, 0.010, 0.006)], 40)
    out.append(tube(arm[:, :3], list(arm[:, 3]), white, res=16))
    at = lambda t: arm[int(np.clip(t, 0, 1) * 39), :3]
    n = 23
    for i in range(n):   # flight feathers, body to tip
        t = i / (n - 1); hand = max(0, (t - 0.50) / 0.5); r = at(0.04 + 0.93 * t); a = 0.10 + hand ** 1.15 * 1.28
        L = 0.235 + 0.16 * math.sin(min(1, t * 1.15) * math.pi * 0.62) - 0.05 * max(0, t - 0.9) * 10 * 0.6
        d = np.array([-math.sin(a), -math.cos(a), -0.03]); lift = np.array([0, 0, 0.0016 * (i % 2)])
        out.append(feather(r + lift, r + d * L + lift, (0, 0, 1), 0.030 - 0.006 * hand, q2 if hand > 0.25 else q, 0.12, 0.05 - 0.10 * hand, -0.06 * hand, 0.55))
    for L0, w, m, up in ((0.165, 0.028, 19, 0.007), (0.115, 0.025, 20, 0.013), (0.070, 0.022, 21, 0.019), (0.040, 0.018, 22, 0.024)):
        for i in range(m):
            t = i / (m - 1); hand = max(0, (t - 0.55) / 0.45); r = at(0.02 + 0.90 * t) + (0, 0.012, up); a = 0.08 + hand * 0.95
            for sg in (1, -1):
                k = np.array([0, 0, up * (sg - 1)]); out.append(feather(r + k, r + k + np.array([-math.sin(a), -math.cos(a), -0.06 * sg]) * L0 * (1 - 0.35 * hand), (0, 0, sg), w, q, 0.18, 0.05, 0, 0.8, 7, 12))
    return out


def scarf(rows, name):
    """A knitted scarf wound round the neck with two fringed tails."""
    m = bpy.data.materials.new('knit'); m.use_nodes = True
    S = spline(rows, 200); lo, hi = (0.645, 0.755) if name == 'scarf' else (0.64, 0.75); out = []
    def ring(t, q, r):
        y, z, w, h = S[int(t * 199)]; a, b = S[int(t * 199) - 1], S[int(t * 199) + 1]; T = unit(np.array([0, b[0] - a[0], b[1] - a[1]])); up = np.cross((1, 0, 0), T)
        return np.array([0, y, z]) + np.array([1, 0, 0]) * math.sin(q) * (w + r) + up * math.cos(q) * (h + r)
    for k in range(3):
        t0 = lo + (hi - lo) * (k + 0.5) / 3.4; pts = [ring(t0 + 0.010 * math.sin(q * 1.0 + k * 2), q, 0.006 + 0.007 * (2 - k)) for q in np.linspace(0, TAU, 40, endpoint=False)]
        out.append(tube(pts, 0.030 - 0.002 * k, m, cyclic=True, res=14))
    root = ring(lo + 0.03, math.pi * 0.82 if name == 'scarf' else math.pi * 0.5, 0.045)
    for k, (dx, L) in enumerate(((0.020, 0.200), (-0.030, 0.155))):
        if name == 'scarf': f = lambda u, v, dx=dx, L=L, k=k: root + np.array([dx + (u - 0.5) * (0.062 + 0.018 * v) + 0.03 * v * (1 if k == 0 else -1), 0.012 - 0.030 * v * v + 0.004 * math.sin(v * 7 + k) + 0.012 * k, -L * v])
        else: f = lambda u, v, dx=dx, L=L, k=k: root + np.array([0.02 + 0.015 * v, -L * 1.5 * v, 0.02 * k - 0.02 * v + 0.028 * math.sin(v * 8 + k * 2) * v + (u - 0.5) * 0.075])
        o = sheet(f, 7, 18, m, 'tail'); mod(o, 'SOLIDIFY', thickness=0.012, offset=0); out.append(o)
        for i in range(7):
            p = np.asarray(f((i + 0.5) / 7, 1.0)); e = np.asarray(f((i + 0.5) / 7, 1.0)) - np.asarray(f((i + 0.5) / 7, 0.9)); out.append(tube([p, p + unit(e) * 0.030], [0.0045, 0.0035], m, res=5))
    knot = ball(root, (0.034, 0.026, 0.030), m, 20); out.append(knot)
    return out


def write_luau(poses):
    """The scarf as numbers in lib/scarf_data: a mesh the game builds itself
    can take each player's colour, a model file has one colour for all."""
    out = ['--!strict', '-- Made by tools/sculpt/goose.py scarf. Per pose: vertices as hex, position in', '-- 1/20000 m (4 digits an axis, offset 32768) and normal (2 digits an axis), and', '-- triangles as 3-digit vertex numbers.', 'return {']
    for name, rows in poses:
        reset(); ob = join(scarf(rows, name), name); mod(ob, 'DECIMATE', ratio=2200 / tris(ob)); mod(ob, 'TRIANGULATE'); ob.data.shade_smooth()
        C, N = coords(ob), normals(ob); C, N = C[:, [0, 2, 1]] * [1, 1, -1], N[:, [0, 2, 1]] * [1, 1, -1]; assert len(C) < 4096
        v = ''.join('%04x%04x%04x' % tuple(int(round(x * 20000)) + 32768 for x in c) + '%02x%02x%02x' % tuple(int(round(x * 127)) + 128 for x in n) for c, n in zip(C, N))
        t = ''.join('%03x' % i for p in ob.data.polygons for i in p.vertices); out.append(f'\t{name} = {{\n\t\tvertices = "{v}",\n\t\ttriangles = "{t}",\n\t}},'); print(name, len(C), 'vertices', len(t) // 9, 'triangles', flush=True)
    open(os.path.join(HERE, '../../lib/scarf_data.module.luau'), 'w').write('\n'.join(out + ['}', '']))


def build(name, view):
    reset(); t = time.time()
    if name == 'scarf':
        write_luau((('scarf', BODY), ('scarf_fly', FLY))); return
    objs = dict(stand=stand, fly=fly, wing=wing)[name](); print(name, len(objs), 'parts', sum(tris(o) for o in objs), 'triangles', round(time.time() - t), 's', flush=True)
    if view:
        extra = scarf(BODY if name == 'stand' else FLY, 'scarf' if name == 'stand' else 'scarf_fly') if name != 'wing' else []
        for o in extra: o.data.materials[0].node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value = (0.5, 0.02, 0.015, 1)
        cam, look, fov = dict(stand=((1.5, 1.6, 0.95), (0, -0.03, 0.50), 34), fly=((1.6, 1.3, 1.0), (0, 0.1, 0.42), 36), wing=((-0.1, -0.7, 1.35), (-0.36, -0.05, 0), 42))[name]
        preview(objs + extra, f'/tmp/goose_{name}.png', cam, look, (820, 820), 24, fov); return
    budget, size = dict(stand=(15000, 1024), fly=(11000, 1024), wing=(2600, 512))[name]
    lo = low(objs, budget, name); hi = join(objs, name + '_hi')
    if name != 'wing': unseen(lo)
    # Cameras come close to the face: it gets three times the texels.
    c = dict(stand=(0, 0.26, 0.93), fly=(0, 0.70, 0.51), wing=(9, 9, 9))[name]
    share = lambda p: 1 if name == 'wing' or (p - Vector(c)).length > 0.17 else 2.6
    print('  low', tris(lo), flush=True); bake(hi, lo, size, f'{OUT}/{name}.glb', cage=0.007, share=share)
    print(name, os.path.getsize(f'{OUT}/{name}.glb') // 1024, 'KB', round(time.time() - t), 's', flush=True)


if __name__ == '__main__':
    os.makedirs(OUT, exist_ok=True); args = [a for a in sys.argv[1:] if a[0] != '-'] or ['stand', 'fly', 'wing', 'scarf']
    for a in args: build(a, '--view' in sys.argv)
