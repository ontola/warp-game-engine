"""The dragon: a remeshed body of swept limbs, a lofted head, membrane wings."""
from armour import *

GROUND = 0.17


def spline(pts, n):
    """Catmull-Rom through points (any dimension)."""
    P = [np.asarray(p, float) for p in pts]; P = [2 * P[0] - P[1]] + P + [2 * P[-1] - P[-2]]; out = []
    m = len(P) - 3
    for k in range(n):
        t = k / (n - 1) * m; i = min(int(t), m - 1); f = t - i; a, b, c, d = P[i:i + 4]
        out.append(0.5 * (2 * b + (c - a) * f + (2 * a - 5 * b + 4 * c - d) * f * f + (3 * b - a - 3 * c + d) * f ** 3))
    return np.array(out)


def scales(name, color, belly=None, size=62, rough=0.42):
    def f(N):
        big, small = N.voronoi(size, 'F1'), N.voronoi(size, 'DISTANCE_TO_EDGE')
        tone = N.noise(7, 5)
        groove = N.ramp(small, 0.10, 0.0)
        col = N.mix(N.ramp(tone, 0.35, 0.7), tuple(c * 0.55 for c in color), tuple(min(1, c * 1.7 + 0.01) for c in color))
        col = N.mix(N.math('MULTIPLY', N.ramp(big, 0.55, 0.05), 0.4), col, tuple(min(1, c * 2.6 + 0.03) for c in color))
        col = N.mix(N.math('MULTIPLY', groove, 0.8), col, tuple(c * 0.12 for c in color))
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, N.ramp(N.cavity(0.10), 0.25, 1.0)), 0.7), col, tuple(c * 0.10 for c in color))
        return col, N.math('MULTIPLY_ADD', groove, 0.35, rough), 0.15, N.math('SUBTRACT', N.math('MULTIPLY', N.ramp(big, 0.7, 0.0), 0.8), groove)
    return material(name, f, bump=0.008)


def membrane(name, color):
    def f(N):
        v = N.noise(9, 6); vein = N.ramp(N.math('ABSOLUTE', N.math('SUBTRACT', N.noise(11, 3, rough=0.4), 0.5)), 0.022, 0.0)
        col = N.mix(N.ramp(v, 0.3, 0.7), tuple(c * 0.7 for c in color), tuple(min(1, c * 1.6 + 0.01) for c in color))
        col = N.mix(N.math('MULTIPLY', vein, 0.65), col, tuple(c * 0.30 for c in color))
        return col, 0.55, 0.0, N.math('ADD', N.math('MULTIPLY', vein, 0.7), N.math('MULTIPLY', N.noise(60, 3), 0.3))
    return material(name, f)


def horn_mat():
    def f(N):
        n = N.noise(20, 5); r = N.noise(40, 2, (1, 1, 5))
        col = N.mix(N.ramp(n, 0.3, 0.7), (0.05, 0.036, 0.026), (0.26, 0.20, 0.13)); col = N.mix(N.edge(0.004), col, (0.45, 0.37, 0.26))
        return col, 0.40, 0.0, r
    return material('horn', f)


def limb(pts, radii, n=40, res=18):
    q = spline([(*p, r) for p, r in zip(pts, radii)], n)
    return tube(q[:, :3], list(np.maximum(q[:, 3], 0.003)), None, res=res)


def claw(at, d, up, L, r, mat):
    d, up = unit(d), unit(up)
    return tube([np.asarray(at) + d * L * t - up * (L * 0.55 * t * t - 0.10 * L * math.sin(t * 3)) for t in np.linspace(0, 1, 9)], [r * (1 - t) ** 0.75 + 0.0008 for t in np.linspace(0, 1, 9)], mat, res=8)


def dragon(P):
    z = GROUND; T = P['T']; skin_ = scales('scales_' + P['team'], T['scale']); belly = scales('belly_' + P['team'], T['belly'], size=30, rough=0.5)
    horn = horn_mat(); out = plinth(P, seed=23)
    # Perch: a pile of boulders.
    for at, s, k in (((0.02, 0.24, z + 0.13), 0.27, 1), ((-0.22, 0.08, z + 0.05), 0.19, 2), ((0.25, 0.10, z + 0.05), 0.20, 3), ((0.0, -0.12, z + 0.03), 0.22, 4)): out.append(rock(at, s, P['stone'], 70 + k))
    spine = [(0.30, 0.47, z + 0.045, 0.006), (0.50, 0.22, z + 0.05, 0.024), (0.47, -0.16, z + 0.075, 0.042), (0.22, -0.42, z + 0.13, 0.062), (0.03, -0.37, z + 0.28, 0.090), (0, -0.23, z + 0.45, 0.155), (0, -0.05, z + 0.61, 0.170), (0, 0.12, z + 0.76, 0.180), (0, 0.17, z + 0.98, 0.125), (0, 0.06, z + 1.19, 0.092), (0, 0.045, z + 1.38, 0.077), (0, 0.17, z + 1.50, 0.072), (0, 0.30, z + 1.50, 0.066)]
    S = spline(spine, 150); parts = [tube(S[:, :3], list(S[:, 3]), None, res=28)]
    legs = []
    for s in (-1, 1):
        parts += [limb([(s * 0.10, -0.20, z + 0.44), (s * 0.24, -0.03, z + 0.40), (s * 0.25, -0.17, z + 0.19), (s * 0.27, -0.04, z + 0.06)], [0.125, 0.092, 0.043, 0.040])]
        parts += [limb([(s * 0.11, 0.12, z + 0.80), (s * 0.235, 0.05, z + 0.60), (s * 0.175, 0.20, z + 0.44), (s * 0.13, 0.31, z + 0.385)], [0.095, 0.062, 0.042, 0.038])]
        for foot, fw, spread in (((s * 0.27, -0.03, z + 0.055), (s * 0.25, 1, 0), 0.5), ((s * 0.13, 0.315, z + 0.385), (s * 0.1, 0.9, -0.5), 0.5)):
            fw = unit(fw); sd = unit(np.cross(fw, (0, 0, 1)))
            for k in range(4):
                a = (k - 1.5) * spread * 0.72; d = unit(fw * math.cos(a) + sd * math.sin(a)); tip = np.array(foot) + d * 0.105 + np.array([0, 0, -0.012])
                parts.append(limb([foot, np.array(foot) + d * 0.055 + np.array([0, 0, 0.022]), tip], [0.032, 0.026, 0.019], 12, 10))
                out.append(claw(tip - d * 0.008, d, (0, 0, 1), 0.066, 0.0145, horn))
        # Wing arm.
        sh, el, wr = np.array([s * 0.10, -0.02, z + 0.86]), np.array([s * 0.36, -0.24, z + 1.10]), np.array([s * 0.44, -0.10, z + 1.56])
        parts += [limb([(s * 0.05, 0.02, z + 0.80), sh, (sh + el) / 2 + np.array([0, 0, 0.02]), el], [0.085, 0.070, 0.048, 0.036]), limb([el, (el + wr) / 2 + np.array([s * 0.015, -0.02, 0]), wr], [0.038, 0.030, 0.026])]
        ends = [(0.66, -0.12, 2.05), (0.96, -0.26, 1.66), (0.93, -0.40, 1.12), (0.62, -0.47, 0.72)]
        fingers = []
        for k, e in enumerate(ends):
            e = np.array([s * e[0], e[1], z + e[2]]); mid = (wr + e) / 2 + np.array([s * 0.05, 0.03, 0.10 - 0.03 * k])
            q = spline([wr, mid, e], 24); fingers.append(q); parts.append(tube(q, [0.019 * (1 - 0.75 * t) + 0.003 for t in np.linspace(0, 1, 24)], None, res=8))
        out.append(claw(wr, (s * 0.3, 0.8, 0.8), (0, -1, 0.2), 0.10, 0.017, horn))
        root = spline([wr, el, (s * 0.22, -0.30, z + 0.80), (s * 0.09, -0.30, z + 0.42)], 24); rails = fingers + [root]
        for a, b in zip(rails, rails[1:]):
            def web(u, v, a=a, b=b):
                i = v * 23; k = min(22, int(i)); f = i - k; p, q = a[k] + (a[k + 1] - a[k]) * f, b[k] + (b[k + 1] - b[k]) * f
                x = p + (q - p) * u; bow = math.sin(math.pi * u)
                pull = (wr - x) * 0.20 * bow * v ** 3   # scalloped edge
                return x + pull + np.array([0, -0.060 * bow * v, 0])
            w = sheet(web, 22, 30, membrane('web_' + P['team'], tuple(0.5 * c + 0.5 * d for c, d in zip(T['belly'], T['scale']))), 'web'); mod(w, 'SOLIDIFY', thickness=0.006, offset=0.0); w['keep'] = 0.7; out.append(w)
    body = join(parts, 'dragon'); body.data.materials.clear()
    mod(body, 'REMESH', mode='VOXEL', voxel_size=0.0085); mod(body, 'SMOOTH', iterations=7, factor=0.5)
    # Muscle and folds.
    c, n = coords(body), normals(body)
    d = np.array([noise.noise(Vector(p * 9)) * 0.006 + noise.noise(Vector(p * 21 + 5)) * 0.0025 for p in c]); set_coords(body, c + n * d[:, None])
    body.data.materials.append(skin_); body.data.shade_smooth(); body['keep'] = 1.25; out.append(body)
    # Belly plates from tail root to throat, overlapping.
    tang = np.gradient(S[:, :3], axis=0); idx = np.linspace(48, 146, 34).astype(int)
    for k, i in enumerate(idx):
        t = unit(tang[i]); r = S[i, 3]; side = np.array([1.0, 0, 0]); side = unit(side - np.dot(side, t) * t); dn = np.cross(t, side)
        if np.dot(dn, (0, 1, -0.55)) < 0: dn = -dn
        L = np.linalg.norm(S[min(i + 4, 149), :3] - S[max(i - 1, 0), :3])
        def f(u, v, c0=S[i, :3], t=t, r=r, side=side, dn=dn, L=L):
            a = (u - 0.5) * 1.75
            return c0 + t * L * (v - 0.4) + (dn * math.cos(a) * 1.02 + side * math.sin(a)) * (r * (1.015 + 0.075 * (1 - v)) + 0.004)
        pl = sheet(f, 15, 5, belly, 'plate'); mod(pl, 'SOLIDIFY', thickness=0.006, offset=0.0); out.append(pl)
    # Back spines.
    for i in range(6, 146, 4):
        t = unit(tang[i]); side = unit(np.array([1.0, 0, 0]) - t * t[0]) if abs(t[0]) < 0.9 else np.array([0, 1.0, 0]); up = np.cross(side, t); b = np.array([0, -1, 0.7])
        if i < 45: b = np.array([0, 0, 1.0])
        up = unit(b - np.dot(b, t) * t); r = S[i, 3]; h = 0.030 + 0.075 * math.sin(math.pi * min(1, i / 146)) ** 1.3 * (0.75 + 0.25 * (i // 4 % 2)); p = S[i, :3] + up * r * 0.93
        q = np.cross(up, t); V = [p - t * h * 0.42, p + t * h * 0.42, p + q * 0.013, p - q * 0.013, p + up * h - t * h * 0.55]
        s_ = mesh('spike', V, [[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [0, 3, 1, 2]], horn, smooth=False); fix(s_); mod(s_, 'SUBSURF', levels=1, subdivision_type='SIMPLE'); out.append(s_)
    out += dragon_head(S[-1, :3], P, skin_, belly, horn)
    return out


def dragon_head(at, P, skin_, belly, horn):
    """Lofted skull and jaw, mouth open, looking down its nose."""
    fw = unit((0.10, 1, -0.30)); up = unit(np.array([0, 0, 1.0]) - fw * fw[2]); x = np.cross(fw, up); R = np.column_stack([x, fw, up]); at = np.asarray(at) - fw * 0.03; k_ = 1.12
    W = lambda p: at + R @ (np.asarray(p, float) * k_)
    out = []
    def loft(rows, mat, bend, seg=28):
        V, F = [], []
        for (y, w, top, bot, zc) in rows:
            for k in range(seg):
                a = TAU * k / seg; c, s = math.cos(a), math.sin(a)
                V.append(W((w * np.sign(c) * abs(c) ** 0.8, y, zc + (top * s ** 0.85 if s > 0 else -bot * (-s) ** 0.6))))
        m = len(rows)
        for j in range(m - 1):
            for k in range(seg): F.append([j * seg + k, j * seg + (k + 1) % seg, (j + 1) * seg + (k + 1) % seg, (j + 1) * seg + k])
        F += [list(range(seg)), [(m - 1) * seg + k for k in range(seg)]]
        ob = mesh('head', V, F, mat); fix(ob); mod(ob, 'SUBSURF', levels=1); return ob
    prof = spline([(-0.05, 0.062, 0.060, 0.060, 0.000), (0.02, 0.080, 0.078, 0.050, 0.010), (0.08, 0.084, 0.080, 0.036, 0.020), (0.14, 0.066, 0.058, 0.024, 0.020), (0.21, 0.050, 0.042, 0.020, 0.016), (0.28, 0.044, 0.040, 0.018, 0.012), (0.33, 0.034, 0.030, 0.018, 0.006), (0.352, 0.014, 0.012, 0.012, 0.000)], 26)
    skull = loft(prof, skin_, 0); skull['keep'] = 2.2; out.append(skull)
    drop = lambda y: -0.028 - 0.40 * max(0, y - 0.0)
    jaw = spline([(-0.03, 0.055, 0.030, 0.040, drop(-0.03)), (0.04, 0.062, 0.012, 0.030, drop(0.04)), (0.12, 0.050, 0.010, 0.024, drop(0.12)), (0.20, 0.038, 0.009, 0.020, drop(0.20)), (0.27, 0.030, 0.010, 0.017, drop(0.27) + 0.008), (0.30, 0.012, 0.006, 0.008, drop(0.30) + 0.018)], 20)
    j = loft(jaw, belly, 0); j['keep'] = 1.8; out.append(j)
    mouth = flat('mouth', (0.16, 0.010, 0.008), 0.35); bone = flat('tooth', (0.62, 0.55, 0.42), 0.35)
    out.append(tube([W((0, y, drop(y) + 0.020 + 0.012 * math.sin(y * 20))) for y in np.linspace(0.02, 0.26, 12)], [0.026 * (1 - t) ** 0.6 + 0.002 for t in np.linspace(0, 1, 12)], mouth, res=10, flat_=0.45))
    out.append(ball(W((0, 0.03, -0.030)), 0.040, mouth, 16))
    wide = lambda rows, y: np.interp(y, rows[:, 0], rows[:, 1])
    for s in (-1, 1):
        for k, y in enumerate(np.linspace(0.10, 0.335, 10)):
            L = 0.042 if k in (7, 8) else (0.020 + 0.010 * (k % 2)); w = wide(prof, y) * 0.90
            out.append(tube([W((s * w, y, -0.002)), W((s * w * 0.99, y + 0.003, -0.012 - L * 0.5)), W((s * w * 0.93, y - 0.002, -0.012 - L))], [0.0075, 0.0055, 0.0006], bone, res=6))
        for k, y in enumerate(np.linspace(0.10, 0.285, 8)):
            L = 0.036 if k == 7 else (0.016 + 0.009 * (k % 2)); w = wide(jaw, y) * 0.86
            out.append(tube([W((s * w, y, drop(y) + 0.004)), W((s * w, y, drop(y) + 0.010 + L * 0.5)), W((s * w * 0.95, y - 0.003, drop(y) + 0.010 + L))], [0.0065, 0.005, 0.0006], bone, res=6))
        # Brow, eye, nostril.
        br = tube([W(q) for q in ((s * 0.072, 0.000, 0.068), (s * 0.074, 0.050, 0.092), (s * 0.066, 0.100, 0.082), (s * 0.046, 0.150, 0.056))], [0.012, 0.019, 0.017, 0.004], skin_, res=10); br['keep'] = 2; out.append(br)
        eye = ball(W((s * 0.074, 0.085, 0.057)), 0.0165, flat('ember', (1.0, 0.55, 0.04) if P['team'] == 'sun' else (0.35, 0.85, 1.0), 0.1), 14); eye['keep'] = 3; out.append(eye)
        out.append(ball(W((s * 0.078, 0.089, 0.057)), (0.012, 0.004, 0.013), P['dark'], 10, R))
        out += [ball(W((s * 0.024, 0.322, 0.030)), (0.013, 0.020, 0.013), skin_, 12, R), ball(W((s * 0.031, 0.330, 0.030)), (0.006, 0.009, 0.006), P['dark'], 8, R)]
        # Great swept horns, then a fan of smaller ones along the cheek.
        out.append(tube([W(q) for q in spline([(s * 0.048, 0.00, 0.066), (s * 0.085, -0.09, 0.125), (s * 0.125, -0.21, 0.150), (s * 0.130, -0.33, 0.215), (s * 0.105, -0.41, 0.300)], 26)], [0.025 * (1 - t) ** 0.8 * (1 + 0.07 * math.sin(t * 75)) + 0.001 for t in np.linspace(0, 1, 26)], horn, res=12)); out[-1]['keep'] = 1.8
        for a, y, zz, L in ((0.5, -0.02, 0.030, 0.13), (0.1, -0.03, -0.005, 0.12), (-0.35, -0.02, -0.040, 0.10), (-0.7, 0.03, -0.060, 0.07)):
            d = np.array([s * 0.75, -1.0, a * 0.8]); d /= np.linalg.norm(d)
            out.append(tube([W(np.array([s * 0.066, y, zz]) + d * L * t + np.array([0, 0, 0.05 * L * t * t * 4])) for t in np.linspace(0, 1, 8)], [0.0125 * (1 - t) ** 0.8 + 0.0007 for t in np.linspace(0, 1, 8)], horn, res=8))
    for k in range(4): out.append(claw(W((0, 0.19 + 0.035 * k, 0.062 - 0.005 * k)), -fw * 0.3 + up, fw * -1, 0.030 - 0.004 * k, 0.009, horn))
    return out
