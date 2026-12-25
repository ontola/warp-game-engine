"""The battlefield: a stone dais in the court between two castles, under a
ring of mountains. `python court.py [board|castle|props|land]` writes
assets/court/*.glb. One unit is one board cell (about two metres of figure).

Walls and rock carry the CC0 Poly Haven photo textures that ship with
Sideways; slabs, carved stone, water, ground and mountains name a kind of
surface.wgsl instead (extras.warpSurface)."""
import sys
from kit import *
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, '..', '..', 'assets', 'court')
PHOTO = os.path.join(HERE, '..', '..', '..', 'sideways', 'assets', 'textures')
KIND = dict(slab=1, water=3, carved=4, ground=5, mountain=6, gold=7, silver=8)
TOP = 0.36
RNG = np.random.default_rng(11)


def kind_mat(name, color=(0.5, 0.5, 0.5), rough=0.8, metalness=0.0):
    """A material the game's surface shader draws."""
    if name in bpy.data.materials: return bpy.data.materials[name]
    m = bpy.data.materials.new(name); m.use_nodes = True; b = m.node_tree.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value = (*color, 1); b.inputs['Roughness'].default_value = rough; b.inputs['Metallic'].default_value = metalness
    # Land is only seen from above. Two-sided, the engine turns its smooth
    # normal over along every crest, which draws a black rim there.
    m.use_backface_culling = name in ('ground', 'mountain')
    return m


def photo_mat(name, src, tint=(1, 1, 1), size=1024, desat=0.0, gain=1.0, rough=0.9):
    if name in bpy.data.materials: return bpy.data.materials[name]
    m = bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; b = nt.nodes['Principled BSDF']; tmp = f'/tmp/court_{name}'
    a = np.asarray(Image.open(f'{PHOTO}/{src}_albedo.jpg').convert('RGB').resize((size, size), Image.LANCZOS)).astype(np.float32) / 255
    g = a.mean(2, keepdims=True); a = (a + (g - a) * desat) * np.array(tint) * gain
    Image.fromarray((a.clip(0, 1) * 255).astype(np.uint8)).save(tmp + '_a.png')
    Image.open(f'{PHOTO}/{src}_normal.jpg').convert('RGB').resize((size, size), Image.LANCZOS).save(tmp + '_n.png')
    ta, tn = nt.nodes.new('ShaderNodeTexImage'), nt.nodes.new('ShaderNodeTexImage')
    ta.image = bpy.data.images.load(tmp + '_a.png'); tn.image = bpy.data.images.load(tmp + '_n.png'); tn.image.colorspace_settings.name = 'Non-Color'
    nt.links.new(ta.outputs[0], b.inputs['Base Color']); nm = nt.nodes.new('ShaderNodeNormalMap'); nt.links.new(tn.outputs[0], nm.inputs['Color']); nt.links.new(nm.outputs[0], b.inputs['Normal'])
    b.inputs['Roughness'].default_value = rough
    return m


def boxmap(ob, scale):
    """World-size UVs from the face normal's main axis."""
    me = ob.data
    if not me.uv_layers: me.uv_layers.new(name='UVMap')
    lay = me.uv_layers.active.data
    for p in me.polygons:
        n = [abs(x) for x in p.normal]
        for li in p.loop_indices:
            c = me.vertices[me.loops[li].vertex_index].co
            uv = (c.x, c.y) if n[2] > 0.75 else ((c.y, c.z) if n[0] > n[1] else (c.x, c.z))
            lay[li].uv = (uv[0] / scale, uv[1] / scale)
    return ob


def roundmap(ob, centre, r, scale):
    """UVs wrapped round an upright axis (towers, columns)."""
    me = ob.data
    if not me.uv_layers: me.uv_layers.new(name='UVMap')
    lay = me.uv_layers.active.data; reps = max(1, round(TAU * r / scale))
    for p in me.polygons:
        flat_ = abs(p.normal.z) > 0.8; a0 = math.atan2(p.center.y - centre[1], p.center.x - centre[0])
        for li in p.loop_indices:
            c = me.vertices[me.loops[li].vertex_index].co
            if flat_: lay[li].uv = (c.x / scale, c.y / scale); continue
            a = math.atan2(c.y - centre[1], c.x - centre[0])
            while a - a0 > math.pi: a -= TAU
            while a - a0 < -math.pi: a += TAU
            lay[li].uv = (a / TAU * reps, c.z / scale)
    return ob


def write(objs, name):
    os.makedirs(OUT, exist_ok=True); path = f'{OUT}/{name}.glb'; ob = join(objs, name); export([ob], path, 84)
    b = open(path, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n])
    for m in j['materials']:
        k = m['name'].split('.')[0]
        if k in KIND: m['extras'] = {'warpSurface': KIND[k]}
    js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); rest = b[20 + n:]
    open(path, 'wb').write(struct.pack('<III', 0x46546C67, 2, 20 + len(js) + len(rest)) + struct.pack('<I', len(js)) + b'JSON' + js + rest)
    print(name, tris(ob), 'triangles', os.path.getsize(path) // 1024, 'KB', flush=True)


def slab(size, at, mat, bevel, tilt=0.0, turn=0.0):
    R = rot((1, 0, 0), RNG.normal(0, tilt)) @ rot((0, 1, 0), RNG.normal(0, tilt)) @ rot((0, 0, 1), turn)
    return box(size, mat, at, R, bevel, segs=2)


def board():
    reset(); out = []; sl, cv = kind_mat('slab'), kind_mat('carved'); gold, silver = kind_mat('gold', metalness=1.0), kind_mat('silver', metalness=1.0)
    lakes = {(x, y) for x in (2, 5) for y in (3, 4)}
    for y in range(8):
        for x in range(8):
            if (x, y) in lakes: continue
            out.append(slab((0.965, 0.965, 0.16), (x - 3.5, y - 3.5, TOP - 0.08 + RNG.uniform(-0.007, 0.0)), sl, 0.020, 0.16))
    bed = kind_mat('carved')
    out.append(box((8.1, 8.1, 0.10), bed, (0, 0, TOP - 0.115), bevel=0))
    for x in (2, 5):   # a carved kerb round each pool, the bottom below the water
        cx = x - 3.5
        for s in (-1, 1):
            out.append(box((0.10, 2.0, 0.24), cv, (cx + s * 0.455, 0, TOP - 0.03), bevel=0.022)); out.append(box((0.82, 0.10, 0.24), cv, (cx, s * 0.950, TOP - 0.03), bevel=0.022))
            for t in (-1, 1): out.append(box((0.155, 0.155, 0.30), cv, (cx + s * 0.44, t * 0.935, TOP - 0.02), bevel=0.026))
    # The dais: border blocks, a metal inlay on each army's half, three steps.
    for s in (-1, 1):
        n = 9
        for k in range(n):
            t = -4.55 + 9.1 * (k + 0.5) / n; L = 9.1 / n - 0.025
            out.append(slab((L, 0.50, 0.30), (t, s * 4.29, TOP - 0.10), cv, 0.028, 0.10)); 
            t2 = -4.02 + 8.04 * (k + 0.5) / n; L2 = 8.04 / n - 0.025
            out.append(slab((0.50, L2, 0.30), (s * 4.29, t2, TOP - 0.10), cv, 0.028, 0.10))
        out.append(box((8.25, 0.045, 0.02), gold if s < 0 else silver, (0, s * 4.17, TOP + 0.052), bevel=0.006))
        for h in (-1, 1): out.append(box((0.045, 4.10, 0.02), gold if h < 0 else silver, (s * 4.17, h * 2.10, TOP + 0.052), bevel=0.006))
        for t in (-1, 1):   # corner piers
            m = gold if s < 0 else silver
            out.append(box((0.74, 0.74, 0.50), cv, (t * 4.34, s * 4.34, 0.22), bevel=0.04)); out.append(box((0.62, 0.62, 0.07), cv, (t * 4.34, s * 4.34, 0.50), bevel=0.025))
            R = np.array([[1, 0, 0], [0, 1, 0], [0, 0, 1.0]]); out += emblem_at('sun' if s < 0 else 'moon', (t * 4.34, s * 4.34, 0.537), R, 0.19, m)
    for k in range(3):
        w = 4.62 + 0.34 * (k + 1); z = 0.23 - 0.095 * k
        for s in (-1, 1):
            m = int(2 * w / 1.1)
            for i in range(m):
                L = 2 * w / m; t = -w + L * (i + 0.5)
                out.append(slab((L - 0.02, 0.40, 0.12), (t, s * (w - 0.17), z - 0.06), cv, 0.018, 0.12)); 
                if abs(t) < w - 0.34: out.append(slab((0.40, L - 0.02, 0.12), (s * (w - 0.17), t, z - 0.06), cv, 0.018, 0.12))
    write(out, 'board')


def emblem_at(team, at, R, r, mat):
    import armour
    return armour.emblem(team, np.asarray(at, float), np.asarray(R, float), r, mat, 0.030)


def merlons(line, h, mat, w=0.5, gap=0.38, d=0.30):
    """Battlements from a to b at height z."""
    a, b = np.asarray(line[0], float), np.asarray(line[1], float); L = np.linalg.norm(b - a); n = int(L / (w + gap)); out = []; t = unit(b - a); R = np.column_stack([t, np.cross((0, 0, 1), t), (0, 0, 1)])
    for i in range(n):
        p = a + t * (L * (i + 0.5) / n); out.append(box((w, d, h), mat, p + np.array([0, 0, h / 2]), R, 0.02, segs=1)); out.append(box((w + 0.07, d + 0.09, 0.07), mat, p + np.array([0, 0, h + 0.02]), R, 0.015, segs=1))
    return out


def tower(c, r, h, wall, trim, roof, wood_, slits=True, cap='cone'):
    out = []; ring = lambda prof, m, segs=32: roundmap(lathe(prof, m, segs, (c[0], c[1], 0), hard=30), c, r, 2.2)
    out.append(ring([(r * 1.16, -0.4), (r * 1.13, 0.5), (r * 1.02, 1.1), (r, 1.3), (r * 0.97, h), (r * 1.0, h + 0.02)], wall))
    out.append(ring([(r * 1.0, h - 0.10), (r * 1.10, h), (r * 1.22, h + 0.28), (r * 1.22, h + 0.62), (r * 1.08, h + 0.62), (r * 1.08, h + 0.40)], wall))
    n = max(10, int(TAU * r / 0.42))
    for k in range(n):   # corbels
        a = TAU * k / n; o = np.array([math.cos(a), math.sin(a), 0]); R = np.column_stack([o, np.cross((0, 0, 1), o), (0, 0, 1)])
        out.append(box((0.20, 0.13, 0.24), trim, np.array([c[0], c[1], h + 0.02]) + o * r * 1.10, R, 0.02, segs=1))
    m = max(7, int(TAU * r * 1.15 / 0.85))
    for k in range(m):
        a = TAU * (k + 0.5) / m; o = np.array([math.cos(a), math.sin(a), 0]); R = np.column_stack([o, np.cross((0, 0, 1), o), (0, 0, 1)])
        out.append(box((0.22, TAU * r * 1.15 / m * 0.56, 0.42), wall, np.array([c[0], c[1], h + 0.80]) + o * r * 1.14, R, 0.02, segs=1))
    if slits:
        for k in range(7):
            a = TAU * k / 7 + 0.3; o = np.array([math.cos(a), math.sin(a), 0]); R = np.column_stack([o, np.cross((0, 0, 1), o), (0, 0, 1)]); zz = h * (0.42 + 0.30 * (k % 2)); p = np.array([c[0], c[1], zz]) + o * r * 0.985
            out.append(box((0.06, 0.30, 0.86), trim, p, R, 0.03, segs=1)); out.append(box((0.08, 0.10, 0.62), kind_dark(), p + o * 0.005, R, 0))
    if cap == 'cone':
        q = r * 1.18; H = r * 2.5
        out.append(ring([(q * 0.98, h + 0.95), (q * 1.10, h + 0.86), (q * 1.02, h + 1.02), (q * 0.55, h + 0.95 + H * 0.46), (q * 0.05, h + 0.95 + H), (0.01, h + 0.98 + H)], roof, 28))
        out.append(tube([(c[0], c[1], h + 0.9 + H), (c[0], c[1], h + 1.9 + H)], 0.035, wood_, res=6))
    return out


def kind_dark(): return flat('dark', (0.004, 0.004, 0.005), 0.95)


def cloth_flag(p, w, h, team, mat, trim, face=(0, 1, 0), waves=1.0):
    from armour import emblem
    n = unit(face); x = np.cross((0, 0, 1), n); p = np.asarray(p, float)
    def surf(a, b): return 0.05 * waves * (math.sin(a * 4.2 / w + b * 1.4) * 0.6 + math.sin(b * 3.1)) * min(1, b / h + 0.12)
    f = lambda u, v: p + x * (u - 0.5) * w - np.array([0, 0, 1]) * (v * h * (1 - 0.16 * (1 - abs(2 * u - 1)))) + n * surf((u - 0.5) * w, v * h)
    ob = sheet(f, 17, 25, mat, 'flag'); mod(ob, 'SOLIDIFY', thickness=0.02, offset=0)
    R = np.column_stack([x, (0, 0, 1), n]); return [ob] + emblem(team, p - np.array([0, 0, h * 0.42]) + n * (surf(0, h * 0.42) + 0.045), R, w * 0.30, trim, 0.05) + [tube([p + x * s * (w / 2 + 0.12) + np.array([0, 0, 0.02]) for s in (-1, 0, 1)], 0.045, trim, res=8)]


def castle(team):
    """Faces +Y (towards the board, which lies in front of it)."""
    reset(); T = TEAMS[team]; warm = team == 'sun'
    wall = photo_mat('wall', 'stone_wall_04', (1.10, 1.0, 0.86) if warm else (0.88, 0.97, 1.08), 1024, 0.15, 1.0); trim = photo_mat('dressed', 'rock_face_03', (1.0, 0.95, 0.86) if warm else (0.86, 0.94, 1.0), 512, 0.80, 1.25)
    c_ = T['cloth']; roof = kind_mat('roof', tuple(0.30 * x + 0.035 for x in c_), 0.75); wd = kind_mat('timber', (0.055, 0.032, 0.018), 0.8); fl = kind_mat('flag', c_, 0.9); metal_ = kind_mat('goldleaf' if warm else 'silverleaf', (0.95, 0.60, 0.22) if warm else (0.80, 0.85, 0.92), 0.28, 1.0); dk = kind_dark(); out = []
    B = lambda s, p, m=wall, b=0.03: out.append(boxmap(box(s, m, p, None, b, segs=1), 2.2 if m is wall else 1.6))
    H = 4.3
    for s in (-1, 1):   # curtain wall with a sloped foot, string course and battlements
        B((7.6, 1.2, H + 0.4), (s * 6.2, 0, H / 2 - 0.2)); B((7.6, 0.14, 0.16), (s * 6.2, 0.64, H - 0.35), trim)
        foot = mesh('foot', [(s * 6.2 - 3.8, 0.6, 1.3), (s * 6.2 + 3.8, 0.6, 1.3), (s * 6.2 + 3.8, 1.05, -0.3), (s * 6.2 - 3.8, 1.05, -0.3)], [[3, 2, 1, 0]], wall); out.append(boxmap(foot, 2.2))
        for m in merlons(((s * 6.2 - 3.8, 0.45, H), (s * 6.2 + 3.8, 0.45, H)), 0.52, wall): out.append(boxmap(m, 2.2))
        for k in range(17): out.append(box((0.16, 0.34, 0.26), trim, (s * 6.2 - 3.6 + k * 0.45, 0.70, H - 0.12), None, 0.02, segs=1))
        for k in range(3): x = s * 6.2 - 2.4 + 2.4 * k; out.append(box((0.30, 0.06, 1.0), trim, (x, 0.60, 2.55), None, 0.02, segs=1)); out.append(box((0.10, 0.08, 0.72), dk, (x, 0.612, 2.55), None, 0))
        out += tower((s * 3.0, 0.25), 1.25, 6.3, wall, trim, roof, wd); out += tower((s * 10.4, 0.1), 1.75, 7.4, wall, trim, roof, wd)
        out += cloth_flag((s * 6.2, 0.86, 3.75), 1.15, 2.7, team, fl, metal_)
        out += cloth_flag((s * 3.0, 1.56, 5.3), 0.72, 2.2, team, fl, metal_)
    # The gatehouse: a deep pointed arch, portcullis and doors ajar.
    arch = lambda w, h: [(-w, 0), (-w, h * 0.55)] + [(-w * math.cos(t) ** 0.8, h * 0.55 + h * 0.45 * math.sin(t)) for t in np.linspace(0.12, math.pi / 2, 9)] + [(w * math.cos(t) ** 0.8, h * 0.55 + h * 0.45 * math.sin(t)) for t in np.linspace(math.pi / 2, 0.12, 9)][1:] + [(w, h * 0.55), (w, 0)]
    R = np.column_stack([(1, 0, 0), (0, 0, 1), (0, -1, 0)]).astype(float)
    B((1.05, 1.9, 5.6), (-1.52, 0, 2.6)); B((1.05, 1.9, 5.6), (1.52, 0, 2.6)); B((2.2, 1.9, 1.9), (0, 0, 4.45))
    a_in = arch(1.02, 3.6); 
    V = [(p[0], 0.95, p[1]) for p in a_in] + [(-1.05, 0.95, 3.7), (1.05, 0.95, 3.7)]; n = len(a_in)   # spandrels over the arch
    half = n // 2
    F = [[i, i + 1, n] for i in range(1, half)] + [[i, i + 1, n + 1] for i in range(half, n - 2)] + [[half, n + 1, n]]
    sp = mesh('spandrel', V, F, wall); fix(sp); 
    if np.mean(normals(sp)[:, 1]) < 0: sp.data.flip_normals()
    out.append(boxmap(sp, 2.2))
    for w, d, r in ((1.02, 0.98, 0.13), (1.24, 0.92, 0.11)): out.append(tube([(p[0] * w / 1.02, d, p[1] * (1 + (w - 1.02) * 0.10)) for p in a_in], r, trim, res=8))
    out.append(box((2.1, 0.05, 3.7), dk, (0, -0.4, 1.8), None, 0))
    for x in np.linspace(-0.9, 0.9, 7): out.append(tube([(x, 0.45, 1.25), (x, 0.45, 3.65)], [0.045, 0.045], wd, res=6)); out.append(lathe([(0.05, 0), (0.05, -0.04), (0.004, -0.22)], metal_, 6, (x, 0.45, 1.27)))
    for z in (1.6, 2.3, 3.0): out.append(tube([(-1, 0.45, z), (1, 0.45, z)], 0.04, wd, res=6))
    B((3.7, 0.16, 0.18), (0, 1.02, 5.18), trim)
    for m in merlons(((-2.0, 0.85, 5.4), (2.0, 0.85, 5.4)), 0.52, wall): out.append(boxmap(m, 2.2))
    from armour import emblem
    out += emblem(team, np.array([0, 1.0, 4.52]), np.column_stack([(-1, 0, 0), (0, 0, 1), (0, 1, 0)]).astype(float), 0.44, metal_, 0.09)
    # The keep and its towers rising behind.
    B((5.2, 4.2, 9.0), (0, -5.0, 4.5)); B((5.6, 4.6, 0.25), (0, -5.0, 8.9), trim)
    for a, b in (((-2.75, -2.75, 9.0), (2.75, -2.75, 9.0)), ((-2.7, -7.2, 9.0), (-2.7, -2.8, 9.0)), ((2.7, -7.2, 9.0), (2.7, -2.8, 9.0))):
        for m in merlons((a, b), 0.55, wall): out.append(boxmap(m, 2.2))
    for x in (-1.4, 0, 1.4):
        for z in (5.6, 7.4): out.append(box((0.46, 0.10, 1.1), trim, (x, -2.90, z), None, 0.05, segs=1)); out.append(box((0.24, 0.12, 0.84), dk, (x, -2.89, z), None, 0.04, segs=1))
    out += tower((-3.0, -7.2), 1.35, 11.5, wall, trim, roof, wd, False); out += tower((3.0, -7.2), 1.2, 10.2, wall, trim, roof, wd, False); out += tower((-5.8, -4.0), 1.0, 7.6, wall, trim, roof, wd, False); out += tower((6.4, -5.0), 1.1, 8.2, wall, trim, roof, wd, False)
    for o in out:
        if not o.data.uv_layers: boxmap(o, 1.6)
    write(out, f'castle_{team}')


def column(x, y, h, mat, base, broken=False, seed=0):
    prof = [(0.30, 0.42), (0.285, 0.50), (0.262, 0.62), (0.255, h * 0.6), (0.235, h - 0.02)] + ([] if broken else [(0.25, h), (0.27, h + 0.05), (0.25, h + 0.08), (0.34, h + 0.30)])
    c = lathe([(r, z) for r, z in prof for _ in (0,)], mat, 64, (x, y, 0), wobble=lambda a, z: -0.055 * max(0, math.cos(a * 16)) ** 2 if 0.5 < z < h else 0, hard=50)
    if broken:
        P = coords(c); m = P[:, 2] > h - 0.05; P[m, 2] += 0.16 * np.sin(np.arctan2(P[m, 1] - y, P[m, 0] - x) * 1.0 + seed) + 0.05 * np.sin(np.arctan2(P[m, 1] - y, P[m, 0] - x) * 5 + seed); set_coords(c, P)
    out = [roundmap(c, (x, y), 0.3, 1.4), lathe([(0.40, 0.18), (0.42, 0.24), (0.40, 0.30), (0.33, 0.34), (0.35, 0.39), (0.32, 0.43)], base, 40, (x, y, 0)), box((0.92, 0.92, 0.30), base, (x, y, 0.04), None, 0.03)]
    if not broken: out.append(box((0.80, 0.80, 0.15), base, (x, y, h + 0.37), None, 0.03))
    return out


def shards():
    """Bits of a fallen figure, about a metre across: the game scales them."""
    from armour import rock
    for k, name in enumerate(('shard_a', 'shard_b')):
        reset(); r = rock((0, 0, 0), 0.5, kind_mat('carved'), 40 + k); mod(r, 'DECIMATE', ratio=160 / tris(r), use_collapse_triangulate=True); write([r], name)
    for metal in ('gold', 'silver'):
        reset(); bm = bmesh.new(); bmesh.ops.create_grid(bm, x_segments=7, y_segments=6, size=0.5); rng = np.random.default_rng(9)
        for v in bm.verts:
            x, y, _ = v.co; edge = max(abs(x), abs(y)) > 0.45
            # A plate torn along its edge and bent.
            v.co = (x + (rng.normal(0, 0.07) if edge else 0), y * 0.8 + (rng.normal(0, 0.07) if edge else 0), 0.34 * math.cos(x * 2.6) + 0.10 * math.sin(y * 5 + x * 3))
        me = bpy.data.meshes.new('plate'); bm.to_mesh(me); bm.free(); me.materials.append(kind_mat(metal)); o = link('plate', me); mod(o, 'SOLIDIFY', thickness=0.05); mod(o, 'TRIANGULATE'); write([o], f'shard_{metal}')


def props():
    """Side colonnades (one long ruin per side), rubble and bronze braziers."""
    reset(); marble = photo_mat('column', 'rock_face_03', (1.0, 0.96, 0.88), 512, 0.85, 1.45); cv = kind_mat('carved'); out = []; hs = [4.4, 4.4, 2.3, 4.4, 1.3, 4.4, 4.4]
    for s in (-1, 1):
        for k, h in enumerate(hs if s < 0 else hs[::-1]):
            y = -7.2 + 2.4 * k; x = s * 7.4; out += column(x, y, h, marble, cv, h < 4, k + s)
        order = hs if s < 0 else hs[::-1]
        for k in range(6):
            if order[k] > 4 and order[k + 1] > 4:
                y = -7.2 + 2.4 * k + 1.2; out.append(boxmap(box((0.72, 2.42, 0.42), marble, (s * 7.4, y, 5.06), None, 0.03), 1.6)); out.append(boxmap(box((0.95, 2.44, 0.16), marble, (s * 7.4, y, 5.36), None, 0.04), 1.6))
    from armour import rock
    for k in range(46):
        s = RNG.choice([-1, 1]); x = s * RNG.uniform(6.6, 10.5); y = RNG.uniform(-9, 9); q = RNG.uniform(0.08, 0.34) if k > 8 else RNG.uniform(0.5, 1.0); out.append(boxmap(rock((x if k > 8 else s * RNG.uniform(9.0, 11.5), y, q * 0.25), q, marble, 200 + k), 1.2))
    for (x, y, a) in ((-6.7, -0.9, 0.5), (6.6, 1.6, -0.7)):   # fallen drums
        d = np.array([math.cos(a), math.sin(a), 0]); out.append(boxmap(lathe([(0.24, 0), (0.25, 0.02), (0.25, 0.8), (0.24, 0.82)], marble, 48, (x, y, 0.24), d, wobble=lambda t, z: -0.05 * max(0, math.cos(t * 16)) ** 2), 1.4))
    for o in out:
        if not o.data.uv_layers: boxmap(o, 1.4)
    write(out, 'ruin')
    reset(); br = kind_mat('bronze', (0.20, 0.115, 0.05), 0.42, 1.0); coal = kind_mat('coal', (0.02, 0.015, 0.012), 0.95); cv = kind_mat('carved'); out = []
    out += [box((0.62, 0.62, 0.34), cv, (0, 0, 0.15), None, 0.04), lathe([(0.20, 0.32), (0.21, 0.37), (0.09, 0.44), (0.055, 0.60), (0.075, 0.74), (0.055, 0.88), (0.06, 1.12), (0.15, 1.20), (0.34, 1.32), (0.41, 1.47), (0.43, 1.50), (0.39, 1.50), (0.32, 1.38)], br, 40)]
    for k in range(3):
        a = TAU * k / 3; o = np.array([math.cos(a), math.sin(a), 0]); out.append(tube([o * 0.05 + np.array([0, 0, 0.72]), o * 0.20 + np.array([0, 0, 0.62]), o * 0.27 + np.array([0, 0, 0.42]), o * 0.33 + np.array([0, 0, 0.35])], [0.025, 0.03, 0.026, 0.035], br, res=8))
    for k in range(16):
        a, q = RNG.uniform(0, TAU), RNG.uniform(0, 0.26); out.append(rock((q * math.cos(a), q * math.sin(a), 1.45), RNG.uniform(0.06, 0.10), coal, 400 + k))
    write(out, 'brazier')


def land():
    """Court paving to meadow, then a ring of peaks; the castles stand at y = +-13."""
    reset(); g = kind_mat('ground'); m = kind_mat('mountain'); out = []
    def gh(x, y):
        d = max(abs(x) / 19.5, abs(y) / 16.0); far = max(0, math.hypot(x, y) - 24)
        return (0 if d < 1 else 0.6 * noise.noise(Vector((x * 0.09, y * 0.09, 3))) * min(1, (d - 1) * 2)) + 0.045 * far * (0.5 + noise.noise(Vector((x * 0.035, y * 0.035, 9)))) - 0.02
    rs = np.concatenate([np.linspace(0, 16, 24), np.geomspace(17, 74, 26)]); n = 120
    V = [(r * math.cos(TAU * k / n), r * math.sin(TAU * k / n), gh(r * math.cos(TAU * k / n), r * math.sin(TAU * k / n))) for r in rs for k in range(n)]
    F = [[j * n + k, j * n + (k + 1) % n, (j + 1) * n + (k + 1) % n, (j + 1) * n + k] for j in range(len(rs) - 1) for k in range(n)]
    ob = mesh('ground', V, F, g); bm = bmesh.new(); bm.from_mesh(ob.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4); bm.to_mesh(ob.data); bm.free(); fix(ob)
    if np.mean(normals(ob)[:, 2]) < 0: ob.data.flip_normals()
    ob.data.shade_smooth(); out.append(ob)
    # Peaks: ridged noise, highest behind the castles.
    n, rows = 420, 74; V = []
    for j in range(rows):
        r = 62 + 190 * (j / (rows - 1)) ** 1.25
        for k in range(n):
            a = TAU * k / n; x, y = r * math.cos(a), r * math.sin(a); t = (r - 62) / 190
            rid, amp, fq = 0.0, 1.0, 0.0135
            wx, wy = x + 9 * noise.noise(Vector((x * 0.02, y * 0.02, 4))), y + 9 * noise.noise(Vector((x * 0.02, y * 0.02, 8)))
            w = 1.0
            for o in range(7):
                q = (1 - abs(noise.noise(Vector((wx * fq, wy * fq, 1.3 + o))) * 1.7)); q = max(0, q) ** 2 * w; w = min(1, q * 1.6); rid += q * amp; amp *= 0.5; fq *= 2.05
            up = min(1, t * 2.6) ** 1.2 * (1 - 0.25 * max(0, t - 0.6)); base = 0.045 * 45 * 0.5
            V.append((x, y, base * (1 - min(1, t * 6)) - 1.5 * min(1, t * 6) + up * (rid * 30 + 6) * (0.75 + 0.35 * abs(math.sin(a)))))
    F = [[j * n + k, j * n + (k + 1) % n, (j + 1) * n + (k + 1) % n, (j + 1) * n + k] for j in range(rows - 1) for k in range(n)]
    pk = mesh('peaks', V, F, m); fix(pk)
    if np.mean(normals(pk)[:, 2]) < 0: pk.data.flip_normals()
    out.append(pk); write([out[0]], 'ground'); write([pk], 'peaks')
    # Where the woods on the lower slopes stand, for lib/board.
    C, N = np.array(V), normals(pk); rng = np.random.default_rng(11); spots = []
    while len(spots) < 520:
        k = rng.integers(n * 34); q = C[k]; h = q[2] + 7 * noise.noise(Vector((q[0] * 0.05, q[1] * 0.05, 5)))
        if q[2] < 0.4 or rng.uniform() < (h - 4) / 12 or N[k][2] < 0.42: continue
        p = q + np.array([*rng.uniform(-1.2, 1.2, 2), 0])
        if all((p[0] - o[0]) ** 2 + (p[1] - o[1]) ** 2 > 5 for o in spots): spots.append(p)
    with open(os.path.join(HERE, '../../lib/woods_data.module.luau'), 'w') as f:
        f.write('--!strict\n-- Made by tools/sculpt/court.py land: the feet of the trees on the mountains\'\n-- lower slopes, x y z in metres.\nreturn {\n')
        for i in range(0, len(spots), 6): f.write('\t' + ' '.join('%.1f, %.1f, %.1f,' % (p[0], p[2], -p[1]) for p in spots[i:i + 6]) + '\n')
        f.write('} :: { number }\n')


if __name__ == '__main__':
    for w in sys.argv[1:] or ['board', 'castle', 'props', 'shards', 'land']:
        if w == 'castle': castle('sun'); castle('moon')
        else: globals()[w]()
