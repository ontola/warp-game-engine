"""The figures: one function per rank. `python pieces.py knight sun --view`
renders a Cycles preview, without --view it bakes assets/pieces/KIND_TEAM.glb."""
import sys, time
from armour import *
from dragon import dragon

GROUND = 0.17


def lift(b): b.shift = np.array([0, 0, GROUND + 0.012]); b.solve()


def knight(P):
    b = Body(muscle=0.95, weight=0.55); lift(b)
    z = b.shift[2]
    b.turn('spine04', (0, 0, 1), -10); b.turn('spine03', (1, 0, 0), -4)
    b.leg('L', (-0.17, 0.27, 0.085 + z), knee=(-0.25, 1, 0), toe=(-0.25, 1)); b.leg('R', (0.19, -0.24, 0.085 + z), knee=(0.5, 1, 0), toe=(0.7, 1))
    b.look(yaw=8, pitch=-4)
    gs = b.arm('R', (0.42, 0.10, 1.62 + z), elbow=(1, -0.4, -0.5), grip=(-0.22, -0.30, 1))
    gl = b.arm('L', (-0.24, 0.40, 1.12 + z), elbow=(-1, -0.1, -0.7), grip=(0.15, 0.1, 1))
    V = b.verts(); out = []
    legs = ('upperleg', 'pelvis', 'lowerleg', 'root', 'spine05')
    out.append(shell(b, b.mass('upperarm', 'lowerarm', 'shoulder', 'clavicle', 'spine', 'breast', 'upperleg', 'pelvis', 'root', 'neck') > 0.5, P['mail'], 0.010, 0, 3, V=V, sub=0, name='mail'))
    chest = shell(b, (b.mass('spine01', 'spine02', 'spine03', 'spine04', 'breast', 'clavicle', 'shoulder') > 0.75), P['cloth'], 0.030, 0.006, 18, V=V, name='chest')
    out.append(chest); out += rim(chest, P['trim'], 0.007); thicken(chest, 0.006)
    for s in 'LR':
        out += plate_limb(b, V, ('upperleg01', 'upperleg02'), s, P['plate'], P['trim'], 0.018)
        out += plate_limb(b, V, ('lowerleg01', 'lowerleg02'), s, P['plate'], P['trim'], 0.016)
        out += sabaton(b, V, s, P['plate'])
        k = b.at(f'lowerleg01.{s}'); ax = unit(b.at(f'foot.{s}') - b.at(f'upperleg01.{s}')); fr = b.R[f'lowerleg01.{s}'] @ np.array([0, 1, 0])
        out += cop(k + fr * 0.012, ax, fr, 0.074, P['plate'], P['trim'])
        out += plate_limb(b, V, ('lowerarm01', 'lowerarm02'), s, P['plate'], P['trim'], 0.012)
        out += plate_limb(b, V, ('upperarm02',), s, P['plate'], P['trim'], 0.016, least=0.5)
        e = b.at(f'lowerarm01.{s}'); u = b.at(f'upperarm01.{s}'); w = b.at(f'wrist.{s}')
        out += cop(e, unit(w - u), unit(e - (u + w) / 2), 0.056, P['plate'], P['trim'])
        out += gauntlets(b, V, s, P['plate'], P['trim'])
        out += lames(u + np.array([0, 0, 0.012]) - unit(e - u) * 0.005, e - u, 0.098, P['plate'], P['trim'], 3, face=(0.25 * (1 if s == 'R' else -1), 0, 1), cover=235)
    col = collider(b, V)
    out.append(skirt(b, V, P['cloth'], 1.02 + z, 0.50 + z, flare=0.13, split=0.10, colliders=col, wind=(0.3, -1.4, 0)))
    out += belt(b, V, 1.035 + z, P['leather'], P['trim'], 0.052, 0.042)
    out.append(cape(b, V, P['cloth'], top=1.50 + z, length=1.20, colliders=col, wind=(1.6, -4.0, 0.6)))
    helm, c, R = great_helm(b, P); out += helm
    out.append(lathe([(0.018, 0), (0.024, 0.012), (0.014, 0.03), (0.018, 0.045)], P['trim'], 16, c + R @ np.array([0, -0.01, 0.137]), R[:, 2]))
    out += plume(c + R @ np.array([0, -0.02, 0.17]), R @ np.array([0, -1, 0]), R[:, 2], hair('plume_' + P['team'], tuple(min(1, x * 1.6 + 0.01) for x in P['T']['cloth'])))
    out.append(tube([c + np.array([0, -0.01, -0.165]) + 0.118 * np.array([math.cos(t), 1.1 * math.sin(t), 0.01 * math.sin(3 * t)]) for t in np.linspace(0, TAU, 40)[:-1]], 0.026, P['mail'], cyclic=True, res=10))
    out += sword(gs[0], gs[1], gs[2], P)
    out += shield(gl[0] + np.array([-0.03, 0.075, -0.02]), (-0.30, 1, 0.05), (0.05, 0, 1), P)
    return out + plinth(P, seed=3)


def stand(b, z, L=(-0.15, 0.20), R=(0.16, -0.16), tl=(-0.2, 1), tr=(0.6, 1)):
    b.leg('L', (*L, 0.085 + z), knee=(-0.25, 1, 0), toe=tl); b.leg('R', (*R, 0.085 + z), knee=(0.5, 1, 0), toe=tr)


def trousers(b, V, mat, off=0.012):
    return [shell(b, b.mass('upperleg', 'pelvis', 'root', 'lowerleg', 'spine05') > 0.6, mat, off, 0, 5, V=V, name='trousers')]


def tunic(b, V, mat, off=0.018, sleeves=True, smooth=12, quilt=0.0, trim=None):
    names = ['spine', 'breast', 'clavicle', 'shoulder', 'pelvis', 'root'] + (['upperarm', 'lowerarm01'] if sleeves else [])
    ob = shell(b, b.mass(*names) > 0.62, mat, off, 0, smooth, V=V, name='tunic', sub=2 if quilt else 1)
    if quilt:
        c, n = coords(ob), normals(ob); a = np.arctan2(c[:, 1] - c[:, 1].mean(), c[:, 0])
        set_coords(ob, c + n * (quilt * np.abs(np.sin(a * 13)) ** 0.6)[:, None])
    return [ob]


def captain(P):
    b = Body(muscle=1.0, weight=0.6, old=0.25); lift(b); z = b.shift[2]
    b.turn('spine04', (0, 0, 1), 14); b.turn('spine02', (1, 0, 0), 5)
    stand(b, z, (-0.16, 0.30), (0.20, -0.26), (-0.1, 1), (0.8, 1)); b.look(yaw=-12, pitch=2)
    gr = b.arm('R', (0.46, 0.34, 1.56 + z), elbow=(1, -0.2, -0.7), grip=(0.10, 0.62, 0.78))
    b.arm('L', (-0.34, 0.08, 1.02 + z), elbow=(-1, -0.7, 0.1), grip=(-0.2, 1, 0.2), curl=(70, 90, 60))
    V = b.verts(); out = []
    out.append(shell(b, b.mass('upperarm', 'lowerarm', 'shoulder', 'clavicle', 'spine', 'breast', 'upperleg', 'pelvis', 'root', 'neck') > 0.5, P['mail'], 0.010, 0, 3, V=V, sub=0))
    def ridge(c, n): return 0.034 + 0.020 * np.exp(-(c[:, 0] / 0.05) ** 2) * (n[:, 1] > 0.3)
    chest = shell(b, b.mass('spine01', 'spine02', 'spine03', 'spine04', 'breast', 'clavicle', 'shoulder') > 0.75, P['plate'], ridge, 0.006, 18, V=V, sub=2)
    out.append(chest); out += rim(chest, P['trim'], 0.010); thicken(chest, 0.006)
    f = b.R['spine02']; cc = b.at('spine02') + f @ np.array([0, 0.185, 0.03])
    out += emblem(P['team'], cc, np.column_stack([-f[:, 0], f[:, 2], f[:, 1]]), 0.075, P['trim'], 0.012)
    for s in 'LR':
        m = 1 if s == 'R' else -1
        out += plate_limb(b, V, ('upperleg01', 'upperleg02'), s, P['plate'], P['trim'], 0.018)
        out += plate_limb(b, V, ('lowerleg01', 'lowerleg02'), s, P['plate'], P['trim'], 0.016) + sabaton(b, V, s, P['plate'])
        k = b.at(f'lowerleg01.{s}'); fr = b.R[f'lowerleg01.{s}'] @ np.array([0, 1, 0])
        out += cop(k + fr * 0.012, unit(b.at(f'foot.{s}') - b.at(f'upperleg01.{s}')), fr, 0.076, P['trim'], P['plate'])
        out += plate_limb(b, V, ('lowerarm01', 'lowerarm02'), s, P['plate'], P['trim'], 0.012) + plate_limb(b, V, ('upperarm02',), s, P['plate'], P['trim'], 0.016, least=0.5)
        e, u, w = b.at(f'lowerarm01.{s}'), b.at(f'upperarm01.{s}'), b.at(f'wrist.{s}')
        out += cop(e, unit(w - u), unit(e - (u + w) / 2), 0.058, P['trim'], P['plate']) + gauntlets(b, V, s, P['plate'], P['trim'])
        out += lames(u + np.array([0, 0, 0.016]) - unit(e - u) * 0.01, e - u, 0.108, P['plate'], P['trim'], 4, face=(0.25 * m, 0, 1), cover=240, size=1.06)
    col = collider(b, V)
    out.append(skirt(b, V, P['cloth'], 0.95 + z, 0.54 + z, flare=0.10, gap=0.008, split=0.12, colliders=col, wind=(0, -1.0, 0)))
    T = torso_points(b, V)
    for k in range(3):   # fauld
        c, r = girth(T, 1.02 - 0.05 * k + z, n=64)
        out.append(lathe_ring(c, r + 0.048 + 0.014 * k, 1.045 + z - 0.05 * k, 0.062, P['plate'], P['trim']))
    out += belt(b, V, 1.055 + z, P['leather'], P['trim'], 0.045, 0.052)
    out.append(cape(b, V, P['cloth'], top=1.52 + z, length=1.38, width=0.50, spread=2.5, colliders=col, wind=(-2.6, -5.5, 1.0), frames=60))
    # Fur collar.
    rng = np.random.default_rng(5); fur = []; L, Rr = b.at('upperarm01.L'), b.at('upperarm01.R')
    for k in range(150):
        t = rng.uniform(0, 1); a = math.pi * (1 + t); p = (L + Rr) / 2 + np.array([0.215 * math.cos(a), 0.02 + 0.155 * math.sin(a), 0.085 - 0.03 * abs(math.cos(a)) + rng.uniform(-0.025, 0.035)])
        d = unit(np.array([math.cos(a), math.sin(a), rng.uniform(-1.3, 0.2)]) + rng.normal(0, 0.3, 3))
        fur.append(tube([p, p + d * 0.032, p + d * 0.056 - np.array([0, 0, 0.014])], [0.014, 0.011, 0.001], hair('fur', (0.075, 0.055, 0.04)), res=5))
    out.append(join(fur, 'fur'))
    out += head(b, V, P['skin']) + beard(b, hair('grey', (0.20, 0.17, 0.14)), 0.12, 60, 7)
    out += winged_helm(b, P)
    out += sword(gr[0], gr[1], (0, -0.6, 0.7), P, length=0.94, width=0.058, guard=0.27)
    sc = b.at('upperleg01.L') + np.array([-0.13, -0.02, 0.05]); d = unit((0.05, -0.55, -0.85))
    out.append(tube([sc + d * t for t in np.linspace(-0.05, 0.80, 10)], [0.030] * 9 + [0.018], P['leather'], res=10, flat_=0.45))
    out += [tube([sc + d * t for t in (-0.06, 0.0)], 0.034, P['trim'], res=10, flat_=0.5), tube([sc + d * t for t in (0.74, 0.83)], [0.028, 0.012], P['trim'], res=10, flat_=0.5)]
    return out + plinth(P, seed=5)


def lathe_ring(c, r, z, h, mat, trim):
    n = len(r); V, F = [], []
    for k in range(n):
        a = TAU * k / n
        for j, (dz, dr) in enumerate(((0, -0.004), (-0.5, 0.004), (-1, 0.012), (-1, 0.004), (0, -0.012))):
            V.append((c[0] + math.cos(a) * (r[k] + dr), c[1] + math.sin(a) * (r[k] + dr), z + dz * h))
    for k in range(n):
        for j in range(5): F.append([k * 5 + j, ((k + 1) % n) * 5 + j, ((k + 1) % n) * 5 + (j + 1) % 5, k * 5 + (j + 1) % 5])
    ob = mesh('fauld', V, F, mat); fix(ob); return sharpen(ob)


def winged_helm(b, P):
    c = b.at('head') + b.R['head'] @ np.array([0, 0.012, 0.085]); R = b.R['head']; out = []
    def f(u, v):
        a = TAU * u; t = v * math.pi / 2; q = 0.112 * math.sin(max(t, 0.01)) ** 0.85; zz = 0.135 * math.cos(t)
        front = max(0, math.sin(a)) ** 6
        return c + R @ np.array([q * math.cos(a) * 0.93, q * math.sin(a) * 1.13, zz + 0.012 * front * v])
    dome = sheet(f, 56, 20, P['plate'], 'dome', cyclic=True); fix(dome)
    if np.einsum('ij,ij->', normals(dome), coords(dome) - c) < 0: dome.data.flip_normals()
    out.append(dome)
    def neck(u, v):
        a = math.radians(205) * (u - 0.5) - math.pi / 2; q = 0.112 + 0.028 * v ** 2
        return c + R @ np.array([q * math.cos(a) * 0.93, q * math.sin(a) * 1.13, 0.002 - v * 0.135])
    nk = sheet(neck, 40, 12, P['plate'], 'neck'); out += rim(nk, P['trim'], 0.0055); thicken(nk, 0.005); out.append(nk)
    for s in (-1, 1):   # cheek plates
        def ck(u, v, s=s):
            a = math.pi / 2 - s * (math.radians(42) + math.radians(50) * u * (1 - 0.35 * v)); q = 0.113
            return c + R @ np.array([q * math.cos(a) * 0.93, q * math.sin(a) * 1.12, 0.004 - v * 0.125])
        ob = sheet(ck, 14, 14, P['plate'], 'cheek'); fix(ob)
        if np.einsum('ij,ij->', normals(ob), coords(ob) - c) < 0: ob.data.flip_normals()
        out += rim(ob, P['trim'], 0.005); thicken(ob, 0.005); out.append(ob)
        # A wing of five feathers.
        for k in range(6):
            root = c + R @ np.array([s * 0.108, 0.030 - 0.010 * k, 0.030]); d = R @ unit(np.array([s * (0.20 + 0.03 * k), -0.18 - 0.20 * k, 1.0 - 0.10 * k])); L = 0.27 - 0.030 * k
            sd = unit(np.cross(d, R @ np.array([s, 0, 0]))); nn = np.cross(sd, d)
            pts = [(-0.010, 0), (0.012, 0), (0.022, L * 0.5), (0.016, L * 0.85), (0.0, L), (-0.018, L * 0.7), (-0.018, L * 0.3)]
            out.append(extrude_outline(pts, 0.006, P['trim'], root + nn * 0.002 * k, np.column_stack([sd, d, nn]), 0.0015))
        out.append(ball(c + R @ np.array([s * 0.108, 0.012, 0.034]), (0.012, 0.030, 0.030), P['trim'], 16, R))
    out.append(tube([c + R @ np.array([0.1135 * math.cos(t) * 0.93, 0.1135 * math.sin(t) * 1.13, 0.004 + 0.012 * max(0, math.sin(t)) ** 6]) for t in np.linspace(0, TAU, 49)[:-1]], 0.0095, P['trim'], cyclic=True))
    out.append(tube([c + R @ np.array([0, 0.128, z_]) for z_ in np.linspace(0.02, -0.062, 6)], [0.011, 0.010, 0.0095, 0.0095, 0.011, 0.012], P['trim'], res=10, flat_=0.5))
    out.append(tube([c + R @ np.array([0, 0.126 * math.cos(t), 0.142 * math.sin(t)]) for t in np.linspace(0.1, math.pi - 0.1, 20)], 0.010, P['trim'], res=8))
    for o in out: o['keep'] = 1.6
    out += plume(c + R @ np.array([0, 0.0, 0.145]), R @ np.array([0, -1, 0]), R[:, 2], hair('plume_' + P['team'], tuple(min(1, x * 1.6 + 0.01) for x in P['T']['cloth'])), 0.50, 40, 0.17, 0.045, 9, 0.014)
    return out


def soldier(P):
    b = Body(muscle=0.75, weight=0.5); lift(b); z = b.shift[2]
    b.turn('spine04', (0, 0, 1), 12); stand(b, z, (-0.13, 0.24), (0.17, -0.20)); b.look(yaw=-8, pitch=2)
    gr = b.arm('R', (0.36, 0.20, 1.12 + z), elbow=(1, -0.8, -0.3), grip=(-0.04, 0.10, 1))
    gl = b.arm('L', (-0.20, 0.37, 1.14 + z), elbow=(-1, -0.1, -0.7), grip=(0.9, 0.1, 0.25))
    V = b.verts(); out = trousers(b, V, P['linen'])
    out += tunic(b, V, P['cloth2'] if P['team'] == 'sun' else P['linen'], 0.020, True, 10, 0.008)
    col = collider(b, V)
    out.append(skirt(b, V, P['cloth'], 1.03 + z, 0.62 + z, flare=0.12, colliders=col, pleats=11))
    j = shell(b, b.mass('spine01', 'spine02', 'spine03', 'spine04', 'breast', 'clavicle') > 0.7, P['mail'], 0.036, 0, 14, V=V); out.append(j); out += rim(j, P['leather'], 0.009)
    out += belt(b, V, 1.045 + z, P['leather'], P['iron'], 0.055, 0.038)
    st = b.at('spine02'); 
    out += mantle(b, V, P['cloth'], 0.045, 0.55, P['leather'])
    for s in 'LR':
        out += boot(b, V, s, P['leather'], P['leather']) + [hands(b, V, P['skin'], s)]
        br = shell(b, b.region(f'lowerarm01.{s}', f'lowerarm02.{s}', least=0.6), P['leather'], 0.020, 0, 8, V=V); out += rim(br, P['iron'], 0.006); thicken(br, 0.005); out.append(br)
    out += head(b, V, P['skin']); R = b.R['head']; c = b.at('head') + R @ np.array([0, 0.010, 0.10])
    out.append(lathe([(0.190, -0.052), (0.192, -0.048), (0.160, -0.030), (0.122, -0.012), (0.117, 0.004), (0.117, 0.03), (0.108, 0.066), (0.082, 0.095), (0.045, 0.114), (0.012, 0.122), (0.010, 0.140), (0.002, 0.146)], P['plate'], 56, c, R[:, 2], 1.10, hard=40))
    out[-1]['keep'] = 1.8
    out.append(tube([c + R @ np.array([0.191 * math.cos(t), 0.191 * 1.10 * math.sin(t), -0.050]) for t in np.linspace(0, TAU, 57)[:-1]], 0.0055, P['trim'], cyclic=True))
    out.append(tube([c + R @ np.array([0.119 * math.cos(t), 0.119 * 1.10 * math.sin(t), 0.006]) for t in np.linspace(0, TAU, 57)[:-1]], 0.007, P['trim'], cyclic=True))
    cowl = shell(b, b.mass('neck', 'clavicle') > 0.4, P['mail'], 0.022, 0, 8, V=V); out.append(cowl)
    out += spear(gr[0], gr[1], P, 2.30, 1.10)
    out += shield(gl[0] + np.array([0.0, 0.085, 0.0]), (-0.22, 1, 0.04), (0, 0, 1), P, w=0.66, h=0.66, bulge=0.09, kind='round')
    return out + plinth(P, seed=7)


def wizard(P):
    b = Body(muscle=0.45, weight=0.45, old=1.0); lift(b); z = b.shift[2]
    b.turn('spine03', (1, 0, 0), -4); stand(b, z, (-0.12, 0.10), (0.13, -0.08)); b.look(yaw=6, pitch=-3)
    gr = b.arm('R', (0.40, 0.30, 1.36 + z), elbow=(1, -0.3, -0.8), grip=(-0.02, -0.03, 1))
    b.arm('L', (-0.38, 0.40, 1.34 + z), elbow=(-1, 0, -0.9), hand=(-0.35, 0.75, 0.55), curl=(12, 22, 16), thumb=(8, 8, 8))
    V = b.verts(); robe = cloth('robe_' + P['team'], (0.085, 0.022, 0.030) if P['team'] == 'sun' else (0.020, 0.028, 0.085))
    out = tunic(b, V, robe, 0.026, True, 16)
    col = collider(b, V)
    out.append(skirt(b, V, robe, 1.06 + z, 0.035 + z, flare=0.20, colliders=col, rows=64, frames=50, pleats=9, wind=(0, -0.8, 0)))
    # A stole down the front with gold borders.
    T = torso_points(b, V)
    for s in (-1, 1):
        pts = []
        for t in np.linspace(0, 1, 26):
            zz = 1.44 - 0.33 * t; c, r = girth(T, zz + z, n=64)
            pts.append(np.array([c[0] + s * (0.050 + 0.028 * t), c[1] + r[16] + 0.082 - 0.016 * t, zz + z]))
        def f(u, v, pts=pts):
            i = v * 25; a = pts[int(i)]; bb = pts[min(25, int(i) + 1)]; p = a + (bb - a) * (i - int(i)); return p + np.array([(u - 0.5) * 0.075, -0.010 * abs(u - 0.5), 0])
        ob = sheet(f, 9, 40, P['cloth2'], 'stole'); out += rim(ob, P['trim'], 0.006); mod(ob, 'SOLIDIFY', thickness=0.008); out.append(ob)
    out += belt(b, V, 1.065 + z, P['leather'], P['trim'], 0.05, 0.040)
    out += mantle(b, V, P['cloth'], 0.046, 0.45, P['trim'])
    for s in 'LR': out += sleeve(b, s, robe, 0.15, 0.30, P['trim'], 3 if s == 'L' else 0) + [hands(b, V, P['skin'], s)] + sabaton(b, V, s, P['leather'], plated=False)
    white = hair('white', (0.62, 0.60, 0.56))
    out += head(b, V, P['skin']) + beard(b, white, 0.44, 110, 4)
    c = b.at('head') + b.R['head'] @ np.array([0, 0.012, 0.075])
    out += hood(b, P['cloth'], drop=0.22, deep=0.045, peak=0.10, r=0.140)
    # The staff: gnarled wood that opens into claws around a crystal.
    g, up = gr[0], gr[1]; base = g - up * 1.42; n = 40
    pts = [base + up * (2.10 * t) + np.array([0.012 * math.sin(t * 17), 0.012 * math.cos(t * 13), 0]) * (0 if abs(t - 0.676) < 0.05 else 1) for t in np.linspace(0, 1, n)]
    out.append(tube(pts, [0.0165 + 0.004 * math.sin(i * 1.3) + 0.006 * (i / n) ** 6 for i in range(n)], P['wood'], res=12))
    top = pts[-1]; cr = top + up * 0.115
    for k in range(5):
        a = TAU * k / 5; o = np.array([math.cos(a), math.sin(a), 0])
        out.append(tube([top - up * 0.03 + o * 0.012, top + o * 0.055 + up * 0.03, top + o * 0.078 + up * 0.10, top + o * 0.055 + up * 0.18, top + o * 0.018 + up * 0.225], [0.013, 0.013, 0.011, 0.008, 0.002], P['trim'], res=8))
    out.append(crystal(cr, 0.055, 0.095, up, (0.95, 0.42, 0.08) if P['team'] == 'sun' else (0.20, 0.45, 1.0)))
    return out + plinth(P, seed=9)


def crystal(at, r, h, up, color, seed=2):
    mat = flat('crystal%s' % (color,), color, 0.08); z = unit(up); x = unit(np.cross(z, (0.3, 1, 0))); y = np.cross(z, x); V, F = [], []
    for q, t in ((r * 0.62, -0.62), (r, -0.15), (r * 0.92, 0.35)):
        for k in range(6): a = TAU * k / 6 + 0.3; V.append(np.asarray(at) + x * q * math.cos(a) + y * q * math.sin(a) + z * h * t)
    V += [np.asarray(at) - z * h, np.asarray(at) + z * h * 1.05]
    for j in range(2):
        for k in range(6): F.append([j * 6 + k, j * 6 + (k + 1) % 6, j * 6 + 6 + (k + 1) % 6, j * 6 + 6 + k])
    for k in range(6): F += [[18, (k + 1) % 6, k], [19, 12 + k, 12 + (k + 1) % 6]]
    ob = mesh('crystal', V, F, mat, smooth=False); fix(ob); ob['keep'] = 3.0
    return ob


def sapper(P):
    b = Body(muscle=0.95, weight=0.85, old=0.3); lift(b); z = b.shift[2]
    b.turn('spine03', (1, 0, 0), -9); stand(b, z, (-0.17, 0.22), (0.19, -0.18)); b.look(yaw=-6, pitch=8)
    gr = b.arm('R', (0.33, 0.24, 1.22 + z), elbow=(1, -0.5, -0.7), grip=(-0.10, -0.62, 0.62))
    b.arm('L', (-0.30, 0.33, 1.02 + z), elbow=(-1, -0.4, -0.5), grip=(0.0, 0.0, 1))
    V = b.verts(); out = trousers(b, V, P['linen'], 0.016) + tunic(b, V, P['cloth'], 0.020, True, 10)
    col = collider(b, V)
    out.append(skirt(b, V, P['cloth'], 1.02 + z, 0.70 + z, flare=0.10, colliders=col, frames=30))
    T = torso_points(b, V)
    def apron(u, v):
        zz = 1.40 - 0.98 * v; a = math.pi / 2 + (u - 0.5) * (1.5 if v < 0.38 else 2.5) * (0.8 + 0.2 * v); c, r = girths[min(39, int(v * 39))]
        k = (a % TAU) / TAU * 64; q = r[int(k) % 64] + 0.050 + 0.05 * max(0, v - 0.4)
        return np.array([c[0] + math.cos(a) * q, c[1] + math.sin(a) * q, zz + z])
    girths = [girth(T, max(1.40 - 0.98 * v, 0.80) + z, n=64) for v in np.linspace(0, 1, 40)]
    ap = sheet(apron, 30, 40, P['leather'], 'apron'); mod(ap, 'SMOOTH', iterations=4, factor=0.5); out += rim(ap, P['leather'], 0.008); mod(ap, 'SOLIDIFY', thickness=0.010); out.append(ap)
    out += belt(b, V, 1.03 + z, leather('dark leather', (0.045, 0.024, 0.014)), P['iron'], 0.06, 0.064)
    out += mantle(b, V, P['linen'], 0.034, 0.7)
    for s in 'LR':
        out += boot(b, V, s, P['leather'], P['leather']) + [shell(b, (b.mass(f'wrist.{s}', 'metacarpal', 'finger') > 0.5) & (np.sign(b.rest[:, 0]) == (-1 if s == 'L' else 1)), P['leather'], 0.005, 0, 1, V=V)]
        br = shell(b, b.region(f'lowerarm01.{s}', f'lowerarm02.{s}', least=0.6), P['leather'], 0.022, 0, 8, V=V); out += rim(br, P['iron'], 0.007); thicken(br, 0.005); out.append(br)
    out += head(b, V, P['skin']) + beard(b, hair('brown', (0.11, 0.05, 0.022)), 0.17, 80, 6)
    R = b.R['head']; c = b.at('head') + R @ np.array([0, 0.006, 0.092])
    cap = lathe([(0.116, -0.03), (0.121, -0.02), (0.121, 0.012), (0.113, 0.03), (0.100, 0.068), (0.070, 0.098), (0.03, 0.114), (0.002, 0.118)], P['iron'], 48, c, R[:, 2], 1.12); cap['keep'] = 1.6; out.append(cap)
    out.append(tube([c + R @ np.array([0.123 * math.cos(t), 0.123 * 1.12 * math.sin(t), -0.004]) for t in np.linspace(0, TAU, 49)[:-1]], 0.009, P['trim'], cyclic=True))
    # The pickaxe over the shoulder.
    g, up = gr[0], gr[1]; out.append(tube([g + up * t for t in np.linspace(-0.22, 0.72, 14)], [0.018] * 13 + [0.022], P['wood'], res=10))
    h = g + up * 0.68; sd = unit(np.cross(up, (1, 0, 0.0)))
    pk = tube([h + sd * s * 0.34 - up * (0.10 * s * s) for s in np.linspace(-1, 1, 17)], [0.004 + 0.020 * (1 - abs(s)) ** 0.6 for s in np.linspace(-1, 1, 17)], P['iron'], res=8); pk['keep'] = 1.8
    out += [pk, box((0.062, 0.062, 0.075), P['iron'], h, np.column_stack([unit(np.cross(sd, up)), sd, up]), 0.008)]
    # A powder keg on the back, a coil of fuse on the belt.
    bk = b.at('spine02') + b.R['spine02'] @ np.array([0, -0.275, -0.05]); up2 = b.R['spine02'][:, 2]
    out += keg(bk, up2, 0.135, 0.34, P, straps=False)
    for s in (-1, 1): out.append(tube([bk + b.R['spine02'] @ np.array(q) for q in ((s * 0.11, 0.06, 0.12), (s * 0.13, 0.20, 0.235), (s * 0.135, 0.33, 0.20), (s * 0.135, 0.405, 0.08), (s * 0.12, 0.40, -0.03))], 0.019, P['leather'], res=8, flat_=0.4))
    fc = b.at('upperleg01.L') + np.array([-0.155, 0.05, 0.03])
    for k in range(4): out.append(tube([fc + np.array([0.008 * k - 0.012, (0.055 + 0.004 * (k % 2)) * math.cos(t), 0.075 * math.sin(t)]) for t in np.linspace(0, TAU, 25)[:-1]], 0.0085, P['linen'], cyclic=True, res=6))
    return out + plinth(P, seed=11)


def keg(at, up, r, h, P, straps=True, bung=False):
    z = unit(up); prof = [(r * 0.80, -h / 2), (r * 0.84, -h / 2 + 0.002)] + [(r * (0.84 + 0.18 * math.sin(math.pi * t)), -h / 2 + h * t) for t in np.linspace(0.04, 0.96, 13)] + [(r * 0.84, h / 2 - 0.002), (r * 0.80, h / 2), (r * 0.77, h / 2 - 0.012)]
    ob = lathe(prof, wood('keg wood', (0.17, 0.085, 0.038), (6, 6, 0.8)), 60, at, z, wobble=lambda a, q: -0.018 * max(0, math.cos(a * 15)) ** 24)
    out = [ob]
    for t in (0.06, 0.24, 0.76, 0.94):
        q = r * (0.84 + 0.18 * math.sin(math.pi * t)) + 0.003; hh = -h / 2 + h * t; w = h * 0.045
        out.append(lathe([(q - 0.004, -w), (q + 0.004, -w), (q + 0.0045, w), (q - 0.004, w)], P['iron'], 60, np.asarray(at) + z * hh, z))
    return out


def scout(P):
    b = Body(sex='female', muscle=0.7, weight=0.42); lift(b); z = b.shift[2] - 0.0
    b.turn('spine04', (0, 0, 1), -28); b.turn('spine03', (1, 0, 0), -6)
    b.shift[2] -= 0.05; b.leg('L', (-0.13, 0.36, 0.085 + z), knee=(-0.2, 1, 0.2), toe=(-0.15, 1)); b.leg('R', (0.15, -0.30, 0.095 + z), knee=(0.5, 1, 0), toe=(0.8, 1)); b.look(yaw=26, pitch=0)
    gl = b.arm('L', (-0.20, 0.60, 1.30 + z), elbow=(-1, 0, -0.6), grip=(0.10, 0.08, 1))
    b.arm('R', (0.12, 0.19, 1.40 + z), elbow=(1, -0.6, 0.3), grip=(-0.2, 0.2, 1), hand=(-0.8, 0.6, 0.0), curl=(45, 75, 45))
    V = b.verts(); green = cloth('ranger', (0.040, 0.050, 0.022) if P['team'] == 'sun' else (0.030, 0.045, 0.052))
    out = trousers(b, V, P['leather'], 0.008) + tunic(b, V, P['linen'], 0.014, True, 6)
    j = shell(b, b.mass('spine', 'breast', 'clavicle') > 0.75, P['leather'], 0.024, 0, 8, V=V); out.append(j); out += rim(j, P['leather'], 0.007)
    col = collider(b, V)
    hem = shell(b, b.mass('pelvis', 'root', 'spine05', 'upperleg01') > 0.55, P['cloth'], 0.026, 0, 14, V=V); out.append(hem); out += rim(hem, P['trim'], 0.006); thicken(hem, 0.006)
    out += belt(b, V, 1.0 + z - 0.05, P['leather'], P['trim'], 0.045, 0.036)
    out.append(cape(b, V, P['cloth'], top=1.40 + z, length=0.92, width=0.42, spread=2.2, colliders=col, wind=(1.0, -8.0, 2.0), frames=50))
    out += mantle(b, V, P['cloth'], 0.038, 0.55, P['trim'])
    for s in 'LR':
        out += boot(b, V, s, P['leather'], P['leather'], 0.46) + [hands(b, V, P['skin'], s)]
        br = shell(b, b.region(f'lowerarm01.{s}', f'lowerarm02.{s}', least=0.6), P['leather'], 0.018, 0, 6, V=V); out += rim(br, P['trim'], 0.005); thicken(br, 0.004); out.append(br)
    out += head(b, V, P['skin'])
    R = b.R['head']; c = b.at('head') + R @ np.array([0, 0.012, 0.075]); hr = hair('chestnut', (0.10, 0.038, 0.016)); rng = np.random.default_rng(2); ls = []
    for k in range(46):
        a = rng.uniform(-1.25, 1.25); st = c + R @ np.array([0.088 * math.sin(a), 0.070 * math.cos(a) + 0.02, 0.075]); s = np.sign(a) if a else 1
        ls.append(tube([st, st + R @ np.array([s * 0.018, 0.012, -0.035]), st + R @ np.array([s * 0.026, 0.0, -0.10]), st + R @ np.array([s * 0.020, 0.004, -0.17])], [0.008, 0.009, 0.007, 0.001], hr, res=5))
    out.append(join(ls, 'hair'))
    out += hood(b, P['cloth'], drop=0.20, deep=0.05, peak=0.06, r=0.132)
    # A recurve bow, half drawn, with the arrow on the string.
    g, up = gl[0], gl[1]; fw = unit(np.array([-0.20, 0.60, 0]) - np.array([0.12, 0.19, 0])); fw = unit(fw - np.dot(fw, up) * up); L = 0.74
    limb = lambda t: g + up * t * L + fw * (0.05 - 0.36 * abs(t) ** 1.8 + 0.20 * max(0, abs(t) - 0.72) * 2.2)
    ts = np.linspace(-1, 1, 41); bow = tube([limb(t) for t in ts], [0.016 - 0.0095 * abs(t) for t in ts], P['wood'], res=10); bow['keep'] = 1.5; out.append(bow)
    nock = np.array([0.075, 0.235, 0.0]) + np.array([0, 0, g[2]]); 
    for s in (-1, 1): out.append(tube([limb(s * 0.985), nock], 0.0028, P['linen'], res=5))
    out += arrow(nock, unit(g + fw * 0.08 + up * 0.03 - nock), P, 0.80)
    q = b.at('spine02') + b.R['spine02'] @ np.array([0.07, -0.20, -0.02]); qd = unit(b.R['spine02'] @ np.array([0.38, -0.05, 1]))
    out += [lathe([(0.046, -0.30), (0.055, -0.29), (0.062, 0.16), (0.066, 0.17), (0.058, 0.17)], P['leather'], 28, q, qd), lathe([(0.066, 0.13), (0.070, 0.135), (0.070, 0.16), (0.066, 0.165)], P['trim'], 28, q, qd)]
    for k in range(7):
        a = TAU * k / 7; o = np.array([math.cos(a), math.sin(a), 0]) * 0.034; out += arrow(q + qd * 0.30 + o, -qd, P, 0.30, head_=False)
    return out + plinth(P, seed=13)


def arrow(nock, d, P, L=0.78, head_=True):
    d = unit(d); out = [tube([nock, nock + d * L], 0.0048, P['wood'], res=6)]; x = unit(np.cross(d, (0.2, 0.1, 1))); y = np.cross(d, x)
    for k in range(3):
        a = TAU * k / 3; o = math.cos(a) * x + math.sin(a) * y; n = np.cross(d, o)
        out.append(extrude_outline([(0.004, 0.015), (0.024, 0.02), (0.022, 0.09), (0.004, 0.12)], 0.0022, P['cloth'], nock, np.column_stack([o, d, n]) if np.linalg.det(np.column_stack([o, d, n])) > 0 else np.column_stack([o, d, -n]), 0))
    if head_: out.append(lathe([(0.005, 0), (0.013, 0.012), (0.006, 0.04), (0.001, 0.06)], P['iron'], 8, nock + d * L, d))
    return out


def spy(P):
    b = Body(muscle=0.7, weight=0.35); b.shift = np.array([0, 0.0, GROUND + 0.012 - 0.20]); b.solve(); z = GROUND + 0.012
    b.turn('spine05', (1, 0, 0), -16); b.turn('spine03', (1, 0, 0), -16); b.turn('spine04', (0, 0, 1), 18)
    b.leg('L', (-0.20, 0.32, 0.085 + z), knee=(-0.6, 1, 0.2), toe=(-0.4, 1)); b.leg('R', (0.24, -0.26, 0.095 + z), knee=(0.8, 1, 0), toe=(0.9, 1)); b.look(yaw=-16, pitch=26)
    g1 = b.arm('R', (0.32, 0.50, 0.98 + z), elbow=(1, -0.4, -0.2), grip=(-0.25, 0.85, 0.30))
    g2 = b.arm('L', (-0.44, 0.24, 1.10 + z), elbow=(-1, -0.6, 0.1), grip=(0.5, -0.85, 0.15))
    V = b.verts(); black = cloth('black_' + P['team'], (0.026, 0.017, 0.017) if P['team'] == 'sun' else (0.013, 0.017, 0.030)); dl = leather('dark leather', (0.045, 0.024, 0.014))
    out = trousers(b, V, black, 0.010) + tunic(b, V, black, 0.014, True, 6)
    j = shell(b, b.mass('spine', 'breast', 'clavicle') > 0.75, dl, 0.024, 0, 8, V=V); out.append(j); out += rim(j, dl, 0.007)
    col = collider(b, V)
    out.append(cape(b, V, P['cloth'], top=1.17 + z, length=1.02, width=0.46, spread=2.4, colliders=col, wind=(-3.0, -7.0, 1.5), frames=55))
    out += mantle(b, V, P['cloth'], 0.036, 0.5, dl)
    for s in 'LR':
        out += boot(b, V, s, dl, dl, 0.46) + [shell(b, (b.mass(f'wrist.{s}', 'metacarpal', 'finger') > 0.5) & (np.sign(b.rest[:, 0]) == (-1 if s == 'L' else 1)), dl, 0.004, 0, 1, V=V)]
        br = shell(b, b.region(f'lowerarm01.{s}', f'lowerarm02.{s}', least=0.6), dl, 0.018, 0, 6, V=V); out += rim(br, P['trim'], 0.005); thicken(br, 0.004); out.append(br)
    # Two crossed belts with throwing knives.
    f = b.R['spine02']; o = b.at('spine02')
    pts = [o + f @ np.array(q) for q in ((0.17, 0.03, 0.17), (0.10, 0.15, 0.11), (0.0, 0.175, 0.0), (-0.10, 0.150, -0.11), (-0.17, 0.05, -0.20))]
    out.append(tube(pts, 0.022, dl, res=8, flat_=0.35))
    out += head(b, V, P['skin']); R = b.R['head']; c = b.at('head') + R @ np.array([0, 0.012, 0.075])
    mask = shell(b, (b.mass('jaw', 'oris', 'neck', 'head', 'special', 'risorius', 'levator') > 0.5) & (b.rest[:, 2] < b.head['head'][2] + 0.052), black, 0.007, 0, 6, V=V); out.append(mask)
    out += hood(b, P['cloth'], drop=0.19, deep=0.075, peak=0.05, r=0.134)
    for g, e in ((g1, (0, 0, 1)), (g2, (0, 0, 1))): out += sword(g[0], g[1], e, P, length=0.34, width=0.040, grip_len=0.13, guard=0.11, pommel=0.017, curve=0.03)
    return out + plinth(P, seed=15)


def bearer(P):
    """The secret look all sixteen wear: a shrouded standard bearer."""
    b = Body(muscle=0.8, weight=0.6); lift(b); z = b.shift[2]
    stand(b, z, (-0.14, 0.08), (0.14, -0.02)); b.look(pitch=-10)
    gr = b.arm('R', (0.37, 0.33, 1.24 + z), elbow=(1, -0.1, -0.8), grip=(0, 0.0, 1))
    b.arm('L', (-0.02, 0.30, 1.06 + z), elbow=(-1, 0, -0.7), grip=(-0.2, 0, 1))
    V = b.verts(); black = cloth('black_' + P['team'], (0.026, 0.017, 0.017) if P['team'] == 'sun' else (0.013, 0.017, 0.030))
    out = tunic(b, V, black, 0.016, True, 8); col = collider(b, V); robe = skirt(b, V, black, 1.04 + z, 0.10 + z, flare=0.05, colliders=col, rows=44); out.append(robe)
    # Behind, the cloak hides the robe: cut it there, or it shows through the folds.
    bm = bmesh.new(); bm.from_mesh(robe.data); bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.calc_center_median().y < 0.02], context='FACES'); bm.to_mesh(robe.data); bm.free()
    T = V[(b.mass('spine', 'clavicle', 'shoulder', 'upperarm') > 0.5)]
    # The cloak: a bell from the neck over the arms to the ground.
    n, rows = 120, 84; cen = np.array([0, 0.03])
    def f(u, v):
        a = math.pi / 2 + 0.10 + u * (TAU - 0.20); top = 1.52; zz = top - 1.47 * v
        q = 0.10 + 0.30 * min(1, v * 3.4) ** 0.7 + 0.13 * v + 0.012 * math.sin(a * 12) * min(1, v * 4)
        return np.array([cen[0] + q * math.cos(a) * 1.08, cen[1] + q * math.sin(a) * 1.0, zz + z])
    ob = sheet(f, n, rows, P['cloth'], 'cloak')
    drape(ob, col, [1.0 if j < 3 else 0.0 for j in range(rows) for _ in range(n)], frames=52, wind=(0.4, -1.0, 0), bend=0.5)
    out.append(outward(ob, (0, 0, 0), 0.010))
    out += mantle(b, V, P['cloth'], 0.062, 0.45, P['trim'])
    out += hood(b, P['cloth'], drop=0.24, deep=0.085, peak=0.07, r=0.146)
    c = b.at('head') + b.R['head'] @ np.array([0, 0.0, 0.06]); out.append(ball(c, (0.105, 0.115, 0.135), P['dark'], 24))
    out.append(lathe([(0.03, -0.006), (0.036, 0.0), (0.030, 0.008), (0.004, 0.011)], P['trim'], 24, b.at('spine01') + np.array([0, 0.19, 0.03]), (0, 1, 0.25)))
    out += [gauntlets(b, V, 'R', P['plate'], P['trim'])[k] for k in range(3)]
    for s in 'LR': out += sabaton(b, V, s, P['plate'])
    pole = gr[0]; out.append(tube([pole + np.array([0, 0, t]) for t in np.linspace(-1.24, 1.32, 10)], 0.0165, P['wood'], res=10))
    tip = pole + np.array([0, 0, 1.32]); out.append(lathe([(0.018, -0.03), (0.026, -0.02), (0.020, 0), (0.012, 0.02), (0.030, 0.07), (0.018, 0.13), (0.001, 0.19)], P['trim'], 20, tip))
    out += banner(tip + np.array([0, 0.022, -0.06]), (0, 0, 1), (0, 1, 0), P, 0.46, 0.74)
    return out + plinth(P, seed=17)


def trap(P):
    """Powder kegs, spikes and chain."""
    z = GROUND; out = plinth(P, seed=19)
    out += keg((0.0, -0.16, z + 0.40), (0, 0, 1), 0.29, 0.72, P)
    out += keg((-0.30, 0.17, z + 0.26), (0.03, 0.02, 1), 0.19, 0.46, P) + keg((0.29, 0.20, z + 0.21), (1, 0.30, 0.0), 0.185, 0.46, P)
    top = np.array([0.0, -0.16, z + 0.76]); out.append(lathe([(0.05, 0), (0.055, 0.004), (0.05, 0.03), (0.03, 0.034)], P['iron'], 20, top - np.array([0, 0, 0.012])))
    fuse = tube([top + np.array(q) for q in ((0, 0, 0.0), (0.01, 0.02, 0.10), (0.06, 0.05, 0.17), (0.12, 0.03, 0.20), (0.15, -0.02, 0.27), (0.13, -0.03, 0.33))], 0.013, P['linen'], res=8); fuse['keep'] = 3; out.append(fuse)
    # The skull-and-flame warning in the army's metal.
    out += emblem(P['team'], np.array([0.0, -0.16 + 0.293, z + 0.44]), np.column_stack([(-1, 0, 0), (0, 0, 1), (0, 1, 0)]).astype(float), 0.10, P['trim'], 0.014)
    rng = np.random.default_rng(3)
    for k in range(11):   # sharpened stakes round the front
        a = math.radians(-25 + 230 * k / 10); o = np.array([math.cos(a), math.sin(a), 0]); p = o * 0.50 + np.array([0, 0, z - 0.02]); d = unit(o * rng.uniform(0.45, 0.7) + np.array([rng.normal(0, 0.1), 0, 1])); L = rng.uniform(0.34, 0.46)
        out.append(tube([p, p + d * L * 0.72, p + d * L], [0.028, 0.025, 0.002], P['wood'], res=8))
        out.append(tube([p + d * L * 0.40, p + d * L * 0.47], 0.030, P['iron'], res=8))
    ch = []
    for k in range(46):   # a chain wound round the big keg
        t = k / 45; a = 0.4 + t * TAU * 1.45; zz = z + 0.20 + 0.42 * t; q = 0.29 * (0.84 + 0.18 * math.sin(math.pi * (zz - z - 0.04) / 0.72)) + 0.016
        c = np.array([q * math.cos(a), -0.16 + q * math.sin(a), zz]); tn = unit(np.array([-math.sin(a), math.cos(a), 0.16])); no = np.array([math.cos(a), math.sin(a), 0]); up = np.cross(tn, no); s = no if k % 2 else up
        ch.append(tube([c + tn * 0.034 * math.cos(w) + s * 0.019 * math.sin(w) for w in np.linspace(0, TAU, 13)[:-1]], 0.0068, P['iron'], cyclic=True, res=6))
    out.append(join(ch, 'chain')); out[-1]['keep'] = 1.5
    return out


def crown(P):
    """The crown on its cushion, on a carved pedestal."""
    z = GROUND; out = plinth(P, seed=21)
    out.append(lathe([(0.34, 0), (0.34, 0.05), (0.30, 0.07), (0.24, 0.12), (0.215, 0.20), (0.205, 0.45), (0.215, 0.58), (0.26, 0.64), (0.31, 0.67), (0.32, 0.72), (0.30, 0.73)], P['stone'], 64, (0, 0, z), wobble=lambda a, h: -0.05 * (max(0, math.cos(a * 12)) ** 4) * (1 if 0.15 < h < 0.56 else 0)))
    out.append(lathe([(0.300, 0.655), (0.318, 0.66), (0.330, 0.69), (0.322, 0.70), (0.300, 0.70)], P['trim'], 64, (0, 0, z)))
    def cushion(u, v):
        a = TAU * u; t = (v - 0.5) * math.pi; s, c = math.sin(a), math.cos(a); q = (abs(s) ** 3.4 + abs(c) ** 3.4) ** (-1 / 3.4)
        h = 0.085 * math.sin(t) * (1 - 0.30 * abs(math.sin(2 * a)) ** 2) - (0.030 * math.exp(-(math.cos(t) / 0.55) ** 2) if v > 0.5 else 0)
        return np.array([0.27 * q * c * math.cos(t) ** 0.45, 0.27 * q * s * math.cos(t) ** 0.45, z + 0.80 + h])
    cu = sheet(cushion, 96, 40, P['cloth'], 'cushion', cyclic=True); fix(cu); out.append(cu)
    out.append(tube([cushion(k / 96, 0.5) for k in range(96)], 0.012, P['trim'], cyclic=True))
    for k in range(4):
        a = math.pi / 4 + k * math.pi / 2; p = cushion(((a % TAU) / TAU), 0.5); d = np.array([math.cos(a), math.sin(a), 0])
        out.append(lathe([(0.004, 0), (0.020, 0.012), (0.016, 0.03), (0.026, 0.05), (0.030, 0.11), (0.024, 0.115)], P['trim'], 14, p + d * 0.02, unit(d * 0.35 + np.array([0, 0, -1]))))
    gold = P['trim']; base = z + 0.855; r = 0.175
    def band(u, v):
        a = TAU * u; q = r * (1 + 0.10 * v ** 2)
        return np.array([q * math.cos(a), q * math.sin(a), base + 0.075 * v])
    bd = sheet(band, 96, 8, gold, 'band', cyclic=True); fix(bd); mod(bd, 'SOLIDIFY', thickness=0.012); out.append(bd)
    for v in (0.05, 0.95): out.append(tube([band(k / 64, v) * np.array([1.02, 1.02, 1]) for k in range(64)], 0.0095, gold, cyclic=True))
    for k in range(8):
        a = TAU * k / 8 + math.pi / 2; o = np.array([math.cos(a), math.sin(a), 0]); t = np.array([-math.sin(a), math.cos(a), 0]); up = unit(np.array([0, 0, 1]) + o * 0.22); tall = 0.20 if k % 2 == 0 else 0.13; p = o * r * 1.09 + np.array([0, 0, base + 0.065])
        shape = [(-0.050, 0), (0.050, 0), (0.028, tall * 0.35), (0.012, tall * 0.52), (0.036, tall * 0.66), (0.030, tall * 0.80), (0.0, tall * 1.02), (-0.030, tall * 0.80), (-0.036, tall * 0.66), (-0.012, tall * 0.52), (-0.028, tall * 0.35)]
        out.append(extrude_outline(shape, 0.012, gold, p, np.column_stack([t, up, np.cross(t, up)]), 0.003))
        out.append(ball(p + up * tall * 1.05, 0.013, flat('pearl', (0.75, 0.70, 0.62), 0.15), 14))
        gem = flat('ruby', (0.45, 0.004, 0.012), 0.06) if (k % 2 == 0) == (P['team'] == 'sun') else flat('sapphire', (0.006, 0.05, 0.42), 0.06)
        g = o * r * 1.085 + np.array([0, 0, base + 0.038]); out.append(ball(g, (0.012, 0.024, 0.024), gem, 12, np.column_stack([o, t, (0, 0, 1)]))); out[-1]['keep'] = 2
        out.append(tube([g + o * 0.004 + (t * math.cos(w) + np.array([0, 0, 1]) * math.sin(w)) * 0.026 for w in np.linspace(0, TAU, 17)[:-1]], 0.0045, gold, cyclic=True, res=6))
    velvet = ball((0, 0, base + 0.05), (0.160, 0.160, 0.115), P['cloth'], 40); out.append(velvet)
    for k in range(4):
        a = TAU * k / 8 + math.pi / 2; o = np.array([math.cos(a), math.sin(a), 0])
        out.append(tube([o * 0.185 * math.cos(w) * (1 - 0.05 * math.sin(2 * w)) + np.array([0, 0, base + 0.10 + 0.135 * math.sin(w)]) for w in np.linspace(0, math.pi, 25)], 0.0095, gold))
    out.append(ball((0, 0, base + 0.262), 0.030, gold, 20)); out += emblem(P['team'], np.array([0, 0.0, base + 0.335]), np.column_stack([(-1, 0, 0), (0, 0, 1), (0, 1, 0)]).astype(float), 0.040, gold, 0.014)
    for o in out[-60:]: o['keep'] = max(1.4, o.get('keep', 1))
    return out


KINDS = dict(dragon=dragon, knight=knight, captain=captain, soldier=soldier, wizard=wizard, sapper=sapper, scout=scout, spy=spy, bearer=bearer, trap=trap, crown=crown)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    kind, team = args[0], args[1]
    here = os.path.dirname(os.path.abspath(__file__)); out = os.path.join(here, '..', '..', 'assets', 'pieces')
    os.makedirs(out, exist_ok=True)
    t = time.time(); reset(sum(map(ord, kind)))
    P = palette(team); P['paint'] = paint(team)
    parts = [o for o in KINDS[kind](P) if o]
    print(f'{kind} {team}: {len(parts)} parts, {sum(map(tris, parts))} triangles, {time.time() - t:.1f} s', flush=True)
    if '--view' in sys.argv:
        big = {'bearer': 3.1}.get(kind, 2.45)
        preview(parts, f'/tmp/view_{kind}_{team}.png', cam=(1.6, 4.4, 1.9), look=(0, 0, big / 2 - 0.1), size=(480, 720), samples=12, fov=math.degrees(2 * math.atan(big / 2 / 4.6)) * 1.05)
        print(f'{time.time() - t:.1f} s'); return
    size = 1024
    lo = unseen(low(parts, {'dragon': 17000}.get(kind, 17000), f'{kind}_{team}'))
    print(f'  low {time.time() - t:.0f} s, {tris(lo)} triangles', flush=True)
    hi = join(parts, 'hi')
    path = os.path.join(out, f'{kind}_{team}.glb')
    bake(hi, lo, size, path)
    print(f'{path}: {tris(lo)} triangles, {os.path.getsize(path) // 1024} KB, {time.time() - t:.1f} s')


if __name__ == '__main__': main()
