"""Clothes, plate and arms shared by the figures."""
from kit import *


def girth(V, z, centre=None, band=0.03, n=48, least=0.05):
    """The outline of a set of points near height z: (centre, radius per angle)."""
    P = V[np.abs(V[:, 2] - z) < band][:, :2]
    c = P.mean(0) if centre is None else np.asarray(centre)
    d = P - c; a = np.arctan2(d[:, 1], d[:, 0]); r = np.linalg.norm(d, axis=1)
    out = np.zeros(n)
    for k in range(n):
        t = TAU * k / n
        near = np.abs((a - t + math.pi) % TAU - math.pi) < 0.22
        out[k] = max((r[near] * np.cos(a[near] - t)).max() if near.any() else 0, least)
    for _ in range(3): out = (np.roll(out, 1) + 2 * out + np.roll(out, -1)) / 4
    return c, out


def torso_points(body, V):
    """Trunk and thighs only: no arms."""
    keep = body.mass('spine', 'breast', 'pelvis', 'root', 'upperleg', 'clavicle') > 0.6
    ids = np.zeros(len(V), bool); ids[body.groups['body']] = True
    return V[keep & ids]


def skirt(body, V, mat, top, bottom, flare=0.10, split=0.0, colliders=(), n=96, rows=34, wind=(0, -0.6, 0), frames=40, pleats=0, gap=0.02, pin_rows=2, name='skirt'):
    """Cloth hung from the waist at height `top` down to `bottom`, simulated."""
    T = torso_points(body, V)
    c, r = girth(T, top, n=n)
    # Never narrower than the hips above: the cloth starts outside the body.
    hull = [r]
    for j in range(1, 12):
        zz = top + (bottom - top) * j / 11
        try: hull.append(np.maximum(hull[-1], girth(T, zz, c, n=n)[1]) if zz > top - 0.28 else hull[-1])
        except Exception: hull.append(hull[-1])
    def f(u, v):
        r = hull[min(11, int(math.ceil(v * 11)))]
        a = math.pi / 2 + split / 2 + u * (TAU - split) if split else math.pi / 2 + u * TAU
        k = ((a % TAU) / TAU * n); i = int(k) % n; rr = r[i] + (r[(i + 1) % n] - r[i]) * (k - int(k))
        z = top + (bottom - top) * v
        out = rr + gap + flare * v ** 0.8 + (0.022 * math.sin(a * pleats) * min(1, v * 4) if pleats else 0.004 * math.sin(a * 9 + 1))
        return np.array([c[0] + math.cos(a) * out, c[1] + math.sin(a) * out, z])
    ob = sheet(f, n if not split else n + 1, rows, mat, name, cyclic=not split)
    w = n if not split else n + 1
    pins = [1.0 if j < pin_rows else 0.0 for j in range(rows) for _ in range(w)]
    drape(ob, colliders, pins, frames=frames, wind=wind)
    return outward(ob, np.array([c[0], c[1], 0]))


def outward(ob, inside, thick=0.007):
    """Give a simulated sheet its cloth thickness, normals away from `inside`."""
    d = coords(ob) - np.asarray(inside); d[:, 2] = 0
    if np.einsum('ij,ij->', normals(ob), d) < 0: ob.data.flip_normals()
    mod(ob, 'SOLIDIFY', thickness=thick, offset=0.0)
    return ob


def cape(body, V, mat, top=1.47, length=1.25, width=0.44, spread=1.9, wind=(0, -3.0, 0.4), frames=55, colliders=(), n=56, rows=60, name='cape', bend=0.8):
    """A cloak pinned along the shoulders, blown and dropped onto the back."""
    L, R = body.at('upperarm01.L'), body.at('upperarm01.R')
    mid = (L + R) / 2
    side = unit(R - L); back = unit(np.cross(side, (0, 0, 1))) * -1
    if back[1] > 0: back = -back
    half = width / 2
    def f(u, v):
        s = (u - 0.5) * 2
        wrap = abs(s) ** 2.2
        w = half * (1 + (spread - 1) * v)
        p = mid + side * s * w + back * (0.17 - 0.13 * wrap + 0.16 * v + 0.03 * math.sin(s * 11) * min(1, v * 5))
        p = p + np.array([0, 0, top - mid[2] - wrap * 0.015 - length * v])
        return p
    ob = sheet(f, n, rows, mat, name)
    pins = [1.0 if j == 0 else (0.6 if j == 1 else 0.0) for j in range(rows) for _ in range(n)]
    drape(ob, colliders, pins, frames=frames, wind=wind, bend=bend)
    return outward(ob, mid + np.array([0, 0.3, 0]))


def collider(body, V, *extra):
    """The posed body (and any armour) as one cloth collider, not drawn."""
    fs = body.faces('body'); ob = mesh('collider', V, fs)
    mod(ob, 'SMOOTH', iterations=2, factor=0.5)
    c, n = coords(ob), normals(ob); set_coords(ob, c + n * 0.022)
    ob['tool'] = True
    floor = mesh('floor', [(-3, -3, 0), (3, -3, 0), (3, 3, 0), (-3, 3, 0)], [[0, 1, 2, 3]]); floor['tool'] = True
    return [ob, floor] + list(extra)


def belt(body, V, z, mat, buckle, width=0.05, out=0.026, tilt=0.0, name='belt'):
    T = torso_points(body, V); c, r = girth(T, z, n=64)
    F, P = [], []
    prof = [(-0.5, 0.0), (-0.5, 1.0), (-0.38, 1.25), (0.38, 1.25), (0.5, 1.0), (0.5, 0.0)]
    for k in range(64):
        a = TAU * k / 64
        for h, d in prof:
            rr = r[k] + out * (0.3 + 0.7 * d)
            P.append((c[0] + math.cos(a) * rr, c[1] + math.sin(a) * rr, z + h * width + tilt * math.cos(a)))
    m = len(prof)
    for k in range(64):
        for j in range(m):
            F.append([k * m + j, ((k + 1) % 64) * m + j, ((k + 1) % 64) * m + (j + 1) % m, k * m + (j + 1) % m])
    ob = mesh(name, P, F, mat); fix(ob); sharpen(ob)
    out_ = [ob]
    y = c[1] + r[16] + out * 1.2
    out_.append(box((width * 1.25, 0.012, width * 1.3), buckle, (c[0], y, z), bevel=0.005))
    return out_


def lames(at, axis, r, mat, trim, n=3, face=(0, 0, 1), cover=200, size=1.0, step=0.045, squash=0.85, grow=0.012, name='pauldron'):
    """Overlapping curved plates down a limb: a pauldron or fauld."""
    ax = unit(axis); up = unit(np.asarray(face) - np.dot(face, ax) * ax); sd = np.cross(ax, up)
    out = []
    for i in range(n - 1, -1, -1):
        base = i * step * size
        rad = r * size * (1 + 0.02 * (n - i)) + grow * (n - 1 - i) * 0.6
        def f(u, v, i=i, base=base, rad=rad):
            a = math.radians(cover * (u - 0.5))
            if i == 0:   # the cop: a dome closing over the joint
                t = v * 1.25 - 0.55
                q = rad * math.cos(max(-1.45, min(0, t * 1.9 - 0.35))) if t < 0.18 else rad * (1 + (t - 0.18) * 0.10)
                h = t * 0.17 * size * 1.0
            else:
                q = rad * (1 + 0.10 * v); h = 0.01 * size + (v - 0.15) * step * 1.75 * size
            q *= 1 + 0.03 * math.cos(a * 2)
            return np.asarray(at) + ax * (base + h) + up * math.cos(a) * q + sd * math.sin(a) * q * squash
        ob = sheet(f, 34, 14 if i == 0 else 6, mat, name)
        rims = rim(ob, trim, 0.0055 * size)
        thicken(ob, 0.007)
        out += [ob] + rims
    return out


def cop(at, axis, front, r, mat, trim, wing=True):
    """A knee or elbow: a pointed dome with a fan at the outside."""
    ax, fr = unit(axis), unit(np.asarray(front) - np.dot(front, unit(axis)) * unit(axis)); sd = np.cross(ax, fr)
    def f(u, v):
        a = math.radians(210) * (u - 0.5); t = (v - 0.5) * 2
        q = r * math.sqrt(max(0.05, 1 - 0.62 * t * t)) * (1 + 0.16 * math.exp(-(a / 0.35) ** 2) * (1 - t * t))
        return np.asarray(at) + ax * t * r * 1.15 + fr * math.cos(a) * q + sd * math.sin(a) * q * 0.95
    ob = sheet(f, 30, 15, mat, 'cop'); rs = rim(ob, trim, 0.005); thicken(ob, 0.006)
    out = [ob] + rs
    if wing:
        for s in (-1, 1):
            pts = [(0.075 * math.cos(t) * (1 + 0.18 * math.cos(3 * t)), 0.062 * math.sin(t)) for t in np.linspace(0, TAU, 28)[:-1]]
            R = np.column_stack([-fr, ax, sd * s]);
            if np.linalg.det(R) < 0: R[:, 0] *= -1
            out.append(extrude_outline(pts, 0.008, mat, np.asarray(at) + sd * s * r * 0.98 - fr * 0.02, R))
            out.append(ball(np.asarray(at) + sd * s * (r * 0.98 + 0.006) - fr * 0.02, 0.014, trim, 12))
    return out


def plate_limb(body, V, prefix, s, mat, trim, off=0.016, smooth=12, least=0.6):
    m = body.region(*(f'{p}.{s}' for p in prefix), least=least)
    ob = shell(body, m, mat, off, 0.006, smooth, V=V, name='plate')
    rs = rim(ob, trim, 0.006); thicken(ob, 0.005)
    return [ob] + rs


def gauntlets(body, V, s, mat, trim):
    m = body.region(f'wrist.{s}', f'metacarpal', 'finger', least=0.5) & (np.sign(body.rest[:, 0]) == (-1 if s == 'L' else 1))
    hand = shell(body, m, mat, 0.006, 0.004, 1, V=V, sub=1, name='hand')
    w, e = body.at(f'wrist.{s}'), body.at(f'lowerarm01.{s}')
    ax = unit(e - w)
    cuff = lathe([(0.036, -0.02), (0.044, 0.0), (0.050, 0.05), (0.068, 0.12), (0.070, 0.124), (0.063, 0.124), (0.045, 0.05)], mat, 28, w, ax, name='cuff')
    ring = tube([w + ax * 0.122 + 0.069 * (math.cos(t) * unit(np.cross(ax, (0.3, 0.2, 1))) + math.sin(t) * np.cross(ax, unit(np.cross(ax, (0.3, 0.2, 1))))) for t in np.linspace(0, TAU, 25)[:-1]], 0.006, trim, cyclic=True)
    return [hand, cuff, ring]


def sabaton(body, V, s, mat, trim=None, plated=True, long=1.0):
    """A shoe lofted along the foot: heel, instep and a pointed toe; plated
    ones step in overlapping lames."""
    ank = body.at(f'foot.{s}'); R = body.R[f'foot.{s}']
    m = (body.mass(f'foot.{s}', 'toe') > 0.6) & (np.sign(body.rest[:, 0]) == (-1 if s == 'L' else 1))
    P = V[m]; f0 = body.tail[f'foot.{s}'] - body.head[f'foot.{s}']; f0[2] = 0
    d = R @ unit(f0); up = R @ np.array([0, 0, 1.0]); sd = np.cross(d, up)
    q = (P - ank) @ np.column_stack([sd, d, up])
    y0, y1, floor = q[:, 1].min() - 0.014, q[:, 1].max() + 0.035 * long, q[:, 2].min() - 0.004
    prof = [(0, .55, .062), (.05, .80, .098), (.14, .93, .135), (.27, .90, .142), (.40, .92, .112), (.55, 1.05, .088), (.70, 1.08, .068), (.84, .88, .052), (.94, .52, .040), (1, .10, .026)]
    ts, ws, hs = zip(*prof); rows, seg = 46, 28
    def f(u, v):
        w = np.interp(v, ts, ws) * 0.050; h = np.interp(v, ts, hs)
        if plated and v > 0.36: h += 0.006 * (1 - ((v - 0.36) * 11) % 1); w += 0.003 * (1 - ((v - 0.36) * 11) % 1)
        near = (q[:, 1] > y0 + v * (y1 - y0) - 0.03) & (q[:, 1] < y0 + v * (y1 - y0) + 0.03)
        cx = q[near, 0].mean() if near.any() else q[q[:, 1] > y1 - 0.09, 0].mean()
        a = TAU * u; c_, s_ = math.cos(a), math.sin(a)
        x = cx + w * (abs(c_) ** 0.8) * (1 if c_ > 0 else -1); z = floor + (h * s_ ** 0.9 if s_ > 0 else 0.0)
        if s_ > 0 and plated: z += 0.008 * math.exp(-(c_ / 0.16) ** 2)
        return ank + sd * x + d * (y0 + v * (y1 - y0)) + up * z
    cache = [f(k / 24, i / 45) for i in range(46) for k in range(24)]
    F = [[i * 24 + k, i * 24 + (k + 1) % 24, (i + 1) * 24 + (k + 1) % 24, (i + 1) * 24 + k] for i in range(45) for k in range(24)] + [list(range(24)), [45 * 24 + k for k in range(24)]]
    ob = mesh('shoe', cache, F, mat); mod(ob, 'SMOOTH', iterations=1, factor=0.4); fix(ob)
    return [ob]


def boot(body, V, s, mat, trim, top=0.42):
    m = body.region(f'lowerleg01.{s}', f'lowerleg02.{s}', f'foot.{s}', least=0.6) & (np.sign(body.rest[:, 0]) == (-1 if s == 'L' else 1)) & (body.rest[:, 2] < top) & (body.rest[:, 2] > 0.07)
    ob = shell(body, m, mat, lambda c, n: 0.016 + 0.014 * np.clip((c[:, 2] - c[:, 2].min() - 0.18) / 0.2, 0, 1), 0.006, 10, V=V, name='boot')
    c, n = coords(ob), normals(ob); z = c[:, 2] - c[:, 2].min()
    f = np.exp(-((z - 0.09) / 0.07) ** 2)
    set_coords(ob, c + n * (0.006 * f * np.sin(z * 210 + c[:, 0] * 30))[:, None])
    rs = rim(ob, trim, 0.011, pick=lambda p: p[2] > c[:, 2].mean()); thicken(ob, 0.006)
    return [ob] + rs + sabaton(body, V, s, mat, plated=False, long=0.5)


def hands(body, V, mat, s, off=0.0):
    m = (body.mass(f'wrist.{s}', 'metacarpal', 'finger', f'lowerarm02.{s}') > 0.5) & (np.sign(body.rest[:, 0]) == (-1 if s == 'L' else 1))
    return shell(body, m, mat, off, 0, 0, V=V, sub=1, name='bare')


def head(body, V, mat, off=0.0):
    m = body.mass('head', 'neck', 'jaw', 'special', 'oris', 'levator', 'orbicularis', 'oculi', 'temporalis', 'risorius', 'tongue', 'eye') > 0.35
    ob = shell(body, m, mat, off, 0, 0, V=V, sub=1, name='head')
    ob['keep'] = 2.2
    eyes = mesh('eyes', V, body.faces('helper-l-eye', 'helper-r-eye'), flat('eye', (0.16, 0.13, 0.11), 0.2))
    return [ob, eyes]


# ------------------------------------------------------------ arms

def sword(grip, up, edge, P, length=0.86, width=0.052, grip_len=0.20, guard=0.24, pommel=0.026, curve=0.0):
    """A sword held at `grip`, its blade along `up`, its edge along `edge`."""
    z = unit(up); x = unit(np.asarray(edge) - np.dot(edge, z) * z); y = np.cross(z, x)
    R = np.column_stack([x, y, z]); at = np.asarray(grip)
    b0 = grip_len / 2 + 0.012
    V, F = [], []
    rows = 26
    for i in range(rows):
        t = i / (rows - 1); h = b0 + t * length
        w = width / 2 * (1 - 0.28 * t) * (1 if t < 0.86 else max(0.02, 1 - ((t - 0.86) / 0.14) ** 1.6))
        d = 0.0065 * (1 - 0.45 * t) * (1 if t < 0.9 else max(0.1, (1 - t) / 0.1))
        ful = 0.55 if 0.0 < t < 0.68 else 1.0   # the fuller
        for px, py in ((-w, 0), (-w * 0.42, d), (-w * 0.16, d * ful), (w * 0.16, d * ful), (w * 0.42, d), (w, 0), (w * 0.42, -d), (w * 0.16, -d * ful), (-w * 0.16, -d * ful), (-w * 0.42, -d)):
            V.append(at + R @ np.array([px + curve * t * t, py, h]))
    for i in range(rows - 1):
        for k in range(10):
            F.append([i * 10 + k, i * 10 + (k + 1) % 10, (i + 1) * 10 + (k + 1) % 10, (i + 1) * 10 + k])
    F += [list(range(10))[::-1], [(rows - 1) * 10 + k for k in range(10)]]
    blade = mesh('blade', V, F, metal('blade', (0.74, 0.76, 0.79), 0.17, 0.35, 0.04)); fix(blade); sharpen(blade, 20); blade['keep'] = 2.0
    g = guard / 2
    gpts = [at + R @ np.array([s * g, 0, b0 - 0.004 + 0.035 * abs(s) ** 2.5]) for s in np.linspace(-1, 1, 15)]
    out = [blade, tube(gpts, [0.009 + 0.006 * abs(s) ** 4 for s in np.linspace(-1, 1, 15)], P['trim'], res=10), box((0.05, 0.026, 0.03), P['trim'], at + R @ np.array([0, 0, b0 - 0.006]), R, 0.006)]
    hs = np.linspace(-grip_len / 2, b0 - 0.02, 40)
    out.append(tube([at + R @ np.array([0, 0, h]) for h in hs], [0.0145 + 0.002 * math.sin(i * 1.9) for i in range(40)], P['leather'], res=10))
    pb = at - z * (grip_len / 2 + 0.016)
    out.append(lathe([(0.004, -0.013), (pommel * 0.8, -0.012), (pommel, -0.006), (pommel, 0.006), (pommel * 0.8, 0.012), (0.004, 0.013)], P['trim'], 24, pb, y))
    return out


def spear(grip, up, P, length=2.1, below=0.95, pennant=False):
    z = unit(up); at = np.asarray(grip) - z * below
    out = [tube([at + z * length * t for t in np.linspace(0, 1, 12)], 0.0135, P['wood'], res=10)]
    x = unit(np.cross(z, (0.2, 1, 0))); y = np.cross(z, x); R = np.column_stack([x, y, z]); tip = at + z * length
    out.append(lathe([(0.0145, -0.10), (0.019, -0.09), (0.017, 0.0), (0.010, 0.05)], P['iron'], 16, tip, z))
    o = [(0.010, 0.03), (0.040, 0.09), (0.034, 0.14), (0.016, 0.24), (0, 0.32)]
    V = []; F = []
    for w, h in o:
        V += [tip + R @ np.array(q) for q in ((-w, 0, h), (0, 0.009 * min(1, w * 60 + 0.05), h), (w, 0, h), (0, -0.009 * min(1, w * 60 + 0.05), h))]
    for i in range(len(o) - 1):
        for k in range(4): F.append([i * 4 + k, i * 4 + (k + 1) % 4, (i + 1) * 4 + (k + 1) % 4, (i + 1) * 4 + k])
    F += [[3, 2, 1, 0]]
    h = mesh('tip', V, F, metal('blade', (0.74, 0.76, 0.79), 0.17, 0.35, 0.04)); fix(h); sharpen(h, 15); h['keep'] = 2.0
    out.append(h)
    out.append(lathe([(0.012, 0), (0.017, 0.01), (0.012, 0.09), (0.003, 0.12)], P['iron'], 12, at, -z))
    return out


def emblem(team, at, R, r, mat, depth=0.008):
    """The army's badge in relief: a rayed sun, or a crescent and star."""
    at = np.asarray(at); out = []
    lift = at + R[:, 2] * depth * 0.5
    if team == 'sun':
        pts = []
        for k in range(24):
            a = TAU * k / 24; q = r if k % 2 == 0 else r * 0.60
            if k % 4 == 0: q = r * 1.16
            pts.append((q * math.sin(a), q * math.cos(a)))
        out.append(extrude_outline(pts, depth, mat, lift, R, 0.0015))
        out.append(ball(at + R[:, 2] * depth * 0.7, (r * 0.47, r * 0.47, depth * 1.1), mat, 28, R))
    else:
        # A crescent lying in a ring with four points, like a moon dial.
        q = lambda x, y, h: lift + R @ np.array([x, y, h])
        out.append(tube([q(r * math.cos(t), r * math.sin(t), 0) for t in np.linspace(0, TAU, 41)[:-1]], max(depth * 0.55, r * 0.075), mat, cyclic=True, res=8, flat_=0.7))
        for k in range(4):
            t = TAU * k / 4; c, s_ = math.cos(t), math.sin(t)
            out.append(extrude_outline([(r * 1.30 * c, r * 1.30 * s_), (r * 1.02 * c - r * 0.16 * s_, r * 1.02 * s_ + r * 0.16 * c), (r * 1.02 * c + r * 0.16 * s_, r * 1.02 * s_ - r * 0.16 * c)], depth, mat, lift, R, 0.0))
        V, F, m = [], [], 36; tilt = math.radians(118); k_ = r * 0.72
        for i in range(m + 1):
            t = i / m; w = math.radians(48 + 264 * t); wi = math.radians(68 + 224 * t); thin = min(1, 14 * min(t, 1 - t) + 0.05)
            o = np.array([math.cos(w), math.sin(w)]); p = np.array([0.32 + 0.80 * math.cos(wi), 0.80 * math.sin(wi)]); p = o + (p - o) * thin
            turn = lambda z: k_ * np.array([z[0] * math.cos(tilt - math.radians(40)) - z[1] * math.sin(tilt - math.radians(40)), z[0] * math.sin(tilt - math.radians(40)) + z[1] * math.cos(tilt - math.radians(40))])
            o, p = turn(o), turn(p); mid = (o + p) / 2
            V += [q(*o, -depth / 2), q(*o, depth * 0.2), q(*mid, depth * 0.9), q(*p, depth * 0.2), q(*p, -depth / 2)]
        for i in range(m):
            for k in range(5): F.append([i * 5 + k, i * 5 + (k + 1) % 5, i * 5 + 5 + (k + 1) % 5, i * 5 + 5 + k])
        cr = mesh('crescent', V, F, mat); fix(cr); out.append(sharpen(cr, 30))
    for o in out: o['keep'] = 1.6
    return out


def shield(at, normal, up, P, w=0.50, h=0.66, bulge=0.075, kind='heater', field=None):
    """A curved shield: painted field, metal rim, the badge in relief."""
    n = unit(normal); u = unit(np.asarray(up) - np.dot(up, n) * n); x = np.cross(u, n); R = np.column_stack([x, u, n]); at = np.asarray(at)
    def half(t):   # half width at t (0 top .. 1 point)
        if kind == 'round': return w / 2 * math.sqrt(max(0, 1 - (2 * t - 1) ** 2))
        return w / 2 * (1 if t < 0.38 else max(0.0, 1 - ((t - 0.38) / 0.62) ** 2.0))
    def surf(px, py):
        if kind == 'round': return bulge * (1 - (px * px + py * py) / (w / 2) ** 2)
        return bulge * (1 - (px / (w / 2)) ** 2)
    def f(q, t):
        s = (q - 0.5) * 2; hw = max(half(t), 0.002); px = s * hw; py = h / 2 - t * h
        if kind != 'round' and t < 0.15: py += 0.02 * (1 - (abs(s)) ** 2) * (1 - t / 0.15)
        return at + R @ np.array([px, py, surf(px, py)])
    ob = sheet(f, 33, 41, field or P['paint'], 'shield')
    bm = bmesh.new(); bm.from_mesh(ob.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.0005); bm.to_mesh(ob.data); bm.free(); fix(ob)
    c = coords(ob)
    if np.mean(normals(ob) @ n) < 0: ob.data.flip_normals()
    rs = rim(ob, P['trim'], 0.012)
    back = ob.copy(); back.data = ob.data.copy(); bpy.context.scene.collection.objects.link(back)
    back.data.materials.clear(); back.data.materials.append(P['wood']); set_coords(back, c - n * 0.012); back.data.flip_normals()
    out = [ob, back] + rs
    ey = 0.03 if kind != 'round' else 0
    out += emblem(P['team'], at + R @ np.array([0, ey, surf(0, ey) - 0.004]), R, w * 0.27, P['trim'], 0.012)
    if kind != 'round':
        for sx in (-0.42, 0.42):
            for ty in (0.42, 0.12, -0.12):
                px = sx * w; out.append(ball(at + R @ np.array([px * (1 if ty > 0 else 0.86), ty * h, surf(px, 0) + 0.002]), 0.010, P['trim'], 10))
    else:
        for k in range(12):
            a = TAU * k / 12; px, py = 0.43 * w * math.cos(a), 0.43 * w * math.sin(a)
            out.append(ball(at + R @ np.array([px, py, surf(px, py) + 0.002]), 0.011, P['trim'], 10))
    return out


def paint(team):
    """Chipped enamel over steel and wood for shields."""
    c = TEAMS[team]['cloth']; c = tuple(min(1, x * 1.35 + 0.006) for x in c)
    def f(N):
        chip = N.math('MAXIMUM', N.ramp(N.noise(17, 8, rough=0.7), 0.63, 0.67), N.math('MULTIPLY', N.edge(0.01), N.ramp(N.noise(26, 4), 0.42, 0.55)))
        scr = N.ramp(N.noise(34, 3, (1, 7, 1)), 0.70, 0.74)
        chip = N.math('MAXIMUM', chip, scr)
        big = N.noise(6, 5)
        col = N.mix(N.ramp(big, 0.35, 0.7), tuple(x * 0.7 for x in c), c)
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, N.ramp(N.cavity(0.05), 0.3, 1.0)), 0.85), col, tuple(x * 0.15 for x in c))
        col = N.mix(chip, col, (0.30, 0.29, 0.27))
        return col, N.math('MULTIPLY_ADD', big, 0.2, 0.28), N.math('MULTIPLY', chip, 0.85), N.math('SUBTRACT', N.math('MULTIPLY', big, 0.3), N.math('MULTIPLY', chip, 0.5))
    return material('paint_' + team, f)


# ------------------------------------------------------------ helmets

def great_helm(body, P, crest=True):
    c = body.at('head') + body.R['head'] @ np.array([0, 0.018, 0.075]); R = body.R['head']
    def f(u, v):
        a = TAU * u; z = -0.175 + v * 0.315
        q = 0.119 if z < 0.06 else 0.119 * math.sqrt(max(0.0, 1 - ((z - 0.06) / 0.085) ** 2.6))
        q *= 1 + 0.05 * max(0, (-z - 0.05) / 0.12)
        fr = max(0, math.sin(a)) ** 8
        return c + R @ np.array([q * math.cos(a) * 0.94, q * math.sin(a) * 1.12 + 0.016 * fr * (1 if z < 0.08 else 0.3), z])
    ob = sheet(f, 64, 44, P['plate'], 'helm', cyclic=True); fix(ob)
    if np.mean(np.einsum('ij,ij->i', normals(ob), coords(ob) - c)) < 0: ob.data.flip_normals()
    ob['keep'] = 1.8
    out = [ob] + rim(ob, P['trim'], 0.007, pick=lambda m: m[2] < c[2])
    def on(x, z, lift=0.002):
        a = math.acos(max(-1, min(1, x / (0.119 * 0.94)))); q = 0.119
        fr = math.sin(a) ** 8
        return c + R @ np.array([x, q * math.sin(a) * 1.12 + 0.016 * fr + lift, z])
    # Cross-shaped brass face plate, eye slits, breathing holes.
    out.append(tube([on(0, z, 0.003) for z in np.linspace(-0.165, 0.075, 14)], 0.010, P['trim'], res=8))
    out.append(tube([on(x, 0.026, 0.002) for x in np.linspace(-0.098, 0.098, 21)], 0.0085, P['trim'], res=8))
    out.append(tube([on(x, -0.010, 0.002) for x in np.linspace(-0.098, 0.098, 21)], 0.0085, P['trim'], res=8))
    for s in (-1, 1):
        out.append(tube([on(s * x, 0.008, 0.0015) for x in np.linspace(0.014, 0.088, 10)], 0.0095, P['dark'], res=8))
        for i in range(3):
            for j in range(4):
                out.append(ball(on(s * (0.026 + 0.018 * i + 0.009 * (j % 2)), -0.045 - 0.022 * j, 0.0005), 0.0048, P['dark'], 8))
    return out, c, R


def plume(at, back, up, mat, length=0.34, n=26, rise=0.13, wide=0.05, seed=3, r=0.012):
    """A horsehair crest: many tapering locks falling backwards."""
    rng = np.random.default_rng(seed); b, u = unit(back), unit(up); s = np.cross(b, u); out = []
    for k in range(n):
        t = k / (n - 1); st = np.asarray(at) - b * 0.05 * (1 - 2 * t) + s * rng.normal(0, 0.010)
        L = length * rng.uniform(0.75, 1.1); lat = rng.normal(0, wide)
        pts = [st + u * (rise * math.sin(min(1, q * 1.5) * math.pi / 2) * (1 - 0.15 * t) - 0.34 * q * q * L / 0.34) + b * (q * L * 0.85) + s * (lat * q + 0.012 * math.sin(q * 7 + k)) for q in np.linspace(0, 1, 12)]
        out.append(tube(pts, [r * (0.7 + 0.9 * math.sin(math.pi * min(1, q * 1.1 + 0.1))) * (1 - q) ** 0.3 + 0.0008 for q in np.linspace(0, 1, 12)], mat, res=6, name='lock'))
    o = join(out, 'plume'); o['keep'] = 1.2
    return [o]


OPEN = 50   # half the hood's front opening, degrees


def hood(body, mat, c=None, R=None, drop=0.20, deep=0.06, peak=0.05, r=0.135, name='hood'):
    """A cowl: open at the front, standing off the face, falling onto the shoulders."""
    R = body.R['head'] if R is None else R
    c = body.at('head') + R @ np.array([0, 0.012, 0.075]) if c is None else c
    def f(u, v):
        a = math.radians(90 + OPEN + (360 - 2 * OPEN) * u)   # from one cheek round the back to the other
        side = abs(u - 0.5) * 2
        if v < 0.45:
            t = v / 0.45 * math.pi / 2; q = r * math.sin(t) ** 0.8; z = 0.135 * math.cos(t) + 0.01
        else:
            t = (v - 0.45) / 0.55; q = r * (1 - 0.14 * math.sin(t * math.pi)) + 0.05 * t ** 2.2; z = 0.01 - drop * t
        x = q * math.cos(a) * 0.93; y = q * math.sin(a) * 1.08
        y += deep * side ** 3 * (1 - 0.6 * max(0, (v - 0.45) / 0.55)) + (0.03 * (1 - v) if v < 0.45 else 0)
        y -= peak * max(0, 1 - side * 1.6) * math.exp(-((v - 0.30) / 0.2) ** 2)
        fold = 0.0045 * math.sin(a * 11 + v * 9) * min(1, v * 2) + 0.004 * math.sin(a * 5 - v * 14)
        return c + R @ np.array([x * (1 + fold * 7), y * (1 + fold * 7), z])
    ob = sheet(f, 72, 46, mat, name)
    bm = bmesh.new(); bm.from_mesh(ob.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.0008); bm.to_mesh(ob.data); bm.free(); fix(ob)
    if np.einsum('ij,ij->', normals(ob), coords(ob) - c) < 0: ob.data.flip_normals()
    mod(ob, 'SMOOTH', iterations=4, factor=0.5)
    rs = rim(ob, mat, 0.009); thicken(ob, 0.008); ob['keep'] = 1.5
    return [ob] + rs


def mantle(body, V, mat, off=0.036, reach=0.4, trim=None, name='mantle'):
    """A short shoulder cape."""
    ob = shell(body, body.mass('clavicle', 'shoulder', 'spine01', 'spine02', 'upperarm01', 'neck', 'breast') > reach, mat, off, 0, 26, V=V, name=name)
    c, n = coords(ob), normals(ob)
    a = np.arctan2(c[:, 1], c[:, 0]); low = np.clip((c[:, 2].max() - c[:, 2]) / 0.25, 0, 1)
    set_coords(ob, c + n * (0.010 * low * np.sin(a * 16))[:, None])
    rs = rim(ob, trim or mat, 0.008); thicken(ob, 0.008)
    return [ob] + rs


def sleeve(body, s, mat, wide=0.13, start=0.35, trim=None, seed=0):
    """A wide hanging sleeve from the upper arm past the wrist."""
    A, E, W = body.at(f'upperarm01.{s}'), body.at(f'lowerarm01.{s}'), body.at(f'wrist.{s}')
    path = [A + (E - A) * t for t in np.linspace(start, 0.92, 7)] + [E + (W - E) * t for t in np.linspace(0.06, 1.0, 10)]
    n = len(path); V, F = [], []; seg = 40
    for i, p in enumerate(path):
        t = i / (n - 1); ax = unit(path[min(i + 1, n - 1)] - path[max(i - 1, 0)])
        down = unit(np.array([0, 0, -1.0]) + ax * ax[2]) if abs(ax[2]) < 0.95 else unit(np.array([0, -1.0, 0]) + ax * ax[1])
        sd = np.cross(ax, down); q = 0.064 + (wide - 0.064) * t ** 2.2
        for k in range(seg):
            a = TAU * k / seg; hang = max(0, math.cos(a))
            rr = q * 0.62 + hang * (q * 1.25) * t ** 1.5 + 0.005 * math.sin(a * 6 + t * 9 + seed)
            V.append(p + down * math.cos(a) * rr + sd * math.sin(a) * rr * 0.86)
    for i in range(n - 1):
        for k in range(seg): F.append([i * seg + k, i * seg + (k + 1) % seg, (i + 1) * seg + (k + 1) % seg, (i + 1) * seg + k])
    ob = mesh('sleeve', V, F, mat); fix(ob); mod(ob, 'SMOOTH', iterations=2, factor=0.5)
    if np.einsum('ij,ij->', normals(ob), coords(ob) - np.repeat(np.array(path), seg, 0)) < 0: ob.data.flip_normals()
    rs = rim(ob, trim or mat, 0.007); thicken(ob, 0.006)
    return [ob] + rs


def beard(body, mat, length=0.34, n=70, seed=4, wide=0.055):
    R = body.R['head']; c = body.at('head'); rng = np.random.default_rng(seed); out = []
    for k in range(n):
        a = rng.uniform(-1, 1); layer = rng.uniform(0, 1)
        st = c + R @ np.array([a * 0.058, 0.108 - 0.052 * a * a - 0.012 * layer, 0.006 + 0.036 * a * a - 0.016 * layer])
        L = length * (1 - 0.55 * abs(a)) * rng.uniform(0.75, 1.1); w = rng.normal(0, 0.008)
        pts = [st + R @ np.array([-a * 0.045 * q + w * math.sin(q * 6 + k), 0.030 * math.sin(q * 2.4) - 0.035 * q, 0]) - np.array([0, 0, L * q]) for q in np.linspace(0, 1, 10)]
        out.append(tube(pts, [0.0085 * (1 - q) ** 0.45 + 0.0006 for q in np.linspace(0, 1, 10)], mat, res=5))
    for s in (-1, 1):
        for k in range(9):
            st = c + R @ np.array([s * 0.006, 0.131, 0.024 + k * 0.0012])
            pts = [st + R @ np.array([s * (0.05 * q), -0.028 * q * q, -0.015 * q - (0.06 + 0.004 * k) * q * q]) for q in np.linspace(0, 1, 8)]
            out.append(tube(pts, [0.0055 * (1 - q) ** 0.5 + 0.0006 for q in np.linspace(0, 1, 8)], mat, res=5))
    o = join(out, 'beard'); o['keep'] = 1.6
    return [o]


def banner(at, up, face, P, w=0.40, h=0.66, name='banner'):
    """A hanging flag with the army's badge, from a crossbar at `at`."""
    u = unit(up); n = unit(np.asarray(face) - np.dot(face, u) * u); x = np.cross(u, n); at = np.asarray(at)
    def surf(px, py):   # px across, py down
        d = min(1, py / h)
        return 0.030 * math.sin(px * 13 + py * 3) * d + 0.045 * math.sin(py * 7.0) * d
    def f(q, v):
        s = (q - 0.5) * 2; low = h * (1 - 0.16 * (1 - abs(abs(s) - 0.0)) if False else 1)
        tail = 1 - 0.20 * (1 - abs(s))   # a swallowtail
        py = v * h * tail; px = s * w / 2 * (1 - 0.05 * math.sin(v * 3))
        return at + x * px - u * py + n * surf(px, py)
    ob = sheet(f, 41, 41, P['cloth'], name); mod(ob, 'SOLIDIFY', thickness=0.006, offset=0.0)
    out = [ob]
    edge = [f(q, 0) for q in np.linspace(0, 1, 20)] + [f(1, v) for v in np.linspace(0.05, 1, 24)] + [f(q, 1) for q in np.linspace(0.95, 0, 28)] + [f(0, v) for v in np.linspace(0.95, 0.05, 24)]
    out.append(tube(edge, 0.007, P['trim'], cyclic=True, res=6))
    c = at - u * h * 0.42 + n * (surf(0, h * 0.42) + 0.004); slope = (surf(0, h * 0.42 + 0.03) - surf(0, h * 0.42 - 0.03)) / 0.06
    n2 = unit(n + u * slope); R = np.column_stack([x, np.cross(n2, x), n2])
    for side in (1, -1):
        Rs = R if side > 0 else np.column_stack([-x, R[:, 1], -n2])
        out += emblem(P['team'], c + n2 * (0.0 if side > 0 else -0.010), Rs, w * 0.27, P['trim'], 0.010)
    out.append(tube([at + x * s * (w / 2 + 0.05) + u * 0.006 for s in np.linspace(-1, 1, 9)], 0.011, P['wood'], res=10))
    for s in (-1, 1): out.append(ball(at + x * s * (w / 2 + 0.055) + u * 0.006, 0.019, P['trim'], 14))
    return out


# ------------------------------------------------------------ plinth

def plinth(P, r=0.66, h=0.17, rocky=0.05, seed=1):
    """A turned stone drum with the army's metal band and rough ground on top."""
    prof = [(r * 1.02, 0), (r * 1.02, 0.035), (r * 0.985, 0.045), (r * 0.955, 0.058), (r * 0.955, h - 0.062), (r * 0.985, h - 0.05), (r * 1.0, h - 0.038), (r * 1.0, h - 0.008), (r * 0.985, h), (r * 0.93, h)]
    rng = np.random.default_rng(seed); k = rng.uniform(0, TAU, 6)
    drum = lathe(prof, P['stone'], 72, wobble=lambda a, z: 0.004 * math.sin(a * 7 + k[0]) + 0.003 * math.sin(a * 17 + k[1]))
    band = lathe([(r * 0.957, 0.066), (r * 0.975, 0.069), (r * 0.975, h - 0.073), (r * 0.957, h - 0.070)], P['trim'], 72)
    def g(u, v):
        a = TAU * u; q = r * 0.935 * v
        x, y = q * math.cos(a), q * math.sin(a)
        n = noise.fractal(Vector((x * 3.1 + seed, y * 3.1, 0.3)), 1.0, 2.0, 5) * rocky * (1 - v ** 8)
        s = noise.noise(Vector((x * 9, y * 9 + seed, 1.7))) * rocky * 0.35 * (1 - v ** 8)
        return np.array([x, y, h - 0.004 + max(-0.01, n + s) * (1 - v ** 12)])
    top = sheet(g, 80, 26, P['earth'], 'ground', cyclic=True); fix(top)
    if np.mean(normals(top)[:, 2]) < 0: top.data.flip_normals()
    out = [drum, band, top]
    for i in range(7):
        a, q = rng.uniform(0, TAU), r * rng.uniform(0.55, 0.86); s = rng.uniform(0.03, 0.085)
        out.append(rock((q * math.cos(a), q * math.sin(a), h + s * 0.15), s, P['stone'], seed * 10 + i))
    return out


def rock(at, s, mat, seed):
    bm = bmesh.new(); bmesh.ops.create_icosphere(bm, subdivisions=3, radius=1)
    rng = np.random.default_rng(seed); cuts = [unit(rng.normal(size=3)) for _ in range(9)]; k = rng.uniform(0.55, 0.85, 9); q = rng.uniform(0.7, 1.2, 3)
    for v in bm.verts:
        p = np.array(v.co)
        for n, d in zip(cuts, k):
            t = np.dot(p, n) - d
            if t > 0: p = p - n * t * 0.92
        p = p * (1 + 0.10 * noise.noise(Vector(p * 2.4 + seed)))
        v.co = Vector(np.asarray(at) + p * q * s)
    me = bpy.data.meshes.new('rock'); bm.to_mesh(me); bm.free(); me.shade_smooth(); me.materials.append(mat)
    return sharpen(link('rock', me), 32)
