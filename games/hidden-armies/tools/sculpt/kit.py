"""Sculpting vocabulary for the Hidden Armies statues, on Blender as a module
(`pip install bpy`): armour and cloth grown from a posed body, simulated
capes, weapons, helmets, procedural materials, and the bake to one low-poly
glTF with base colour, normal and occlusion/roughness/metalness maps."""
import json, math, os, struct, time
import bpy, bmesh
import numpy as np
from mathutils import Matrix, Vector, noise
from body import Body, unit, rot, frame

TAU = 2 * math.pi
TEAMS = {
    'sun': dict(cloth=(0.165, 0.007, 0.006), cloth2=(0.62, 0.33, 0.06), metal='gold', plate=(0.62, 0.56, 0.47), scale=(0.23, 0.022, 0.012), belly=(0.55, 0.30, 0.10), stone=(0.22, 0.18, 0.14)),
    'moon': dict(cloth=(0.009, 0.030, 0.150), cloth2=(0.50, 0.56, 0.66), metal='silver', plate=(0.45, 0.50, 0.58), scale=(0.016, 0.060, 0.17), belly=(0.33, 0.42, 0.50), stone=(0.135, 0.15, 0.175)),
}


def reset(seed=1):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = 'CYCLES'; s.cycles.device = 'CPU'; s.cycles.samples = 24
    noise.seed_set(seed)
    _mats.clear()


def link(name, me):
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    return ob


def mesh(name, verts, faces, mat=None, smooth=True):
    me = bpy.data.meshes.new(name)
    me.from_pydata([tuple(map(float, p)) for p in verts], [], [tuple(int(i) for i in f) for f in faces])
    me.validate(); me.update()
    if smooth: me.shade_smooth()
    ob = link(name, me)
    if mat: me.materials.append(mat)
    return ob


def active(ob):
    bpy.ops.object.select_all(action='DESELECT')
    ob.select_set(True); bpy.context.view_layer.objects.active = ob


def mod(ob, kind, **kw):
    m = ob.modifiers.new(kind.lower(), kind)
    for k, v in kw.items(): setattr(m, k, v)
    active(ob)
    bpy.ops.object.modifier_apply(modifier=m.name)
    return ob


def coords(ob):
    a = np.empty(len(ob.data.vertices) * 3, np.float32); ob.data.vertices.foreach_get('co', a)
    return a.reshape(-1, 3).astype(float)


def set_coords(ob, a):
    ob.data.vertices.foreach_set('co', np.asarray(a, np.float32).ravel()); ob.data.update()


def normals(ob):
    a = np.empty(len(ob.data.vertices) * 3, np.float32); ob.data.vertices.foreach_get('normal', a)
    return a.reshape(-1, 3).astype(float)


def sharpen(ob, angle=38):
    """Hard edges above an angle."""
    bm = bmesh.new(); bm.from_mesh(ob.data)
    for e in bm.edges:
        if len(e.link_faces) == 2 and e.calc_face_angle(0) > math.radians(angle): e.smooth = False
    bm.to_mesh(ob.data); bm.free()
    return ob


# ------------------------------------------------------------ materials

_mats = {}


def _group(name):
    g = bpy.data.node_groups.new(name, 'ShaderNodeTree')
    for n, t in [('base', 'NodeSocketColor'), ('rough', 'NodeSocketFloat'), ('metal', 'NodeSocketFloat'), ('height', 'NodeSocketFloat')]:
        g.interface.new_socket(n, in_out='OUTPUT', socket_type=t)
    return g


class Nodes:
    """Terse maths on shader sockets."""
    def __init__(self, g): self.g = g
    def new(self, kind, **kw):
        n = self.g.nodes.new(kind)
        for k, v in kw.items(): setattr(n, k, v)
        return n
    def put(self, sock, v):
        if isinstance(v, bpy.types.NodeSocket): self.g.links.new(v, sock)
        elif isinstance(v, tuple) and len(v) == 3 and sock.type == 'RGBA': sock.default_value = (*v, 1)
        else: sock.default_value = v
    def math(self, op, a, b=0.0, c=0.0, clamp=False):
        n = self.new('ShaderNodeMath', operation=op, use_clamp=clamp)
        for s, v in zip(n.inputs, (a, b, c)): self.put(s, v)
        return n.outputs[0]
    def mix(self, f, a, b):
        n = self.new('ShaderNodeMix', data_type='RGBA', clamp_factor=True)
        self.put(n.inputs[0], f); self.put(n.inputs[6], a); self.put(n.inputs[7], b)
        return n.outputs[2]
    def ramp(self, x, lo, hi, a=0.0, b=1.0):
        n = self.new('ShaderNodeMapRange', interpolation_type='SMOOTHSTEP')
        for s, v in zip(n.inputs, (x, lo, hi, a, b)): self.put(s, v)
        return n.outputs[0]
    def pos(self): return self.new('ShaderNodeTexCoord').outputs['Object']
    def noise(self, scale, detail=4, stretch=None, rough=0.55):
        n = self.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = scale
        n.inputs['Detail'].default_value = detail; n.inputs['Roughness'].default_value = rough
        p = self.pos()
        if stretch:
            m = self.new('ShaderNodeMapping'); m.inputs['Scale'].default_value = stretch; self.put(m.inputs[0], p); p = m.outputs[0]
        self.put(n.inputs['Vector'], p)
        return n.outputs[0]
    def voronoi(self, scale, feature='F1', stretch=None, out='Distance'):
        n = self.new('ShaderNodeTexVoronoi', feature=feature); n.inputs['Scale'].default_value = scale
        p = self.pos()
        if stretch:
            m = self.new('ShaderNodeMapping'); m.inputs['Scale'].default_value = stretch; self.put(m.inputs[0], p); p = m.outputs[0]
        self.put(n.inputs['Vector'], p)
        return n.outputs[out]
    def cavity(self, dist=0.05):
        n = self.new('ShaderNodeAmbientOcclusion', samples=8); n.inputs['Distance'].default_value = dist
        return n.outputs['AO']
    def edge(self, radius=0.006):
        """0..1 on convex edges: how far a bevelled normal leaves the true one."""
        b = self.new('ShaderNodeBevel', samples=6); b.inputs['Radius'].default_value = radius
        geo = self.new('ShaderNodeNewGeometry')
        d = self.new('ShaderNodeVectorMath', operation='DOT_PRODUCT')
        self.put(d.inputs[0], b.outputs[0]); self.put(d.inputs[1], geo.outputs['True Normal'])
        return self.ramp(d.outputs['Value'], 0.985, 0.90)


def material(name, build, bump=0.004):
    if name in _mats: return _mats[name]
    m = bpy.data.materials.new(name); m.use_nodes = True
    nt = m.node_tree
    g = _group(name + '_channels'); out = g.nodes.new('NodeGroupOutput'); N = Nodes(g)
    base, rough, metal, height = build(N)
    for s, v in zip(out.inputs, (base, rough, metal, height)): N.put(s, v)
    ch = nt.nodes.new('ShaderNodeGroup'); ch.node_tree = g; ch.name = 'channels'
    b = nt.nodes['Principled BSDF']
    nt.links.new(ch.outputs['base'], b.inputs['Base Color'])
    nt.links.new(ch.outputs['rough'], b.inputs['Roughness'])
    nt.links.new(ch.outputs['metal'], b.inputs['Metallic'])
    bn = nt.nodes.new('ShaderNodeBump'); bn.inputs['Strength'].default_value = 1.0; bn.inputs['Distance'].default_value = bump
    nt.links.new(ch.outputs['height'], bn.inputs['Height']); nt.links.new(bn.outputs[0], b.inputs['Normal'])
    _mats[name] = m
    return m


def metal(name, color, rough=0.3, dirt=0.75, hammered=0.35, tarnish=(0.05, 0.035, 0.02)):
    """Worn plate: hammered, scratched, dark in the recesses, bright on edges."""
    def f(N):
        cav = N.ramp(N.cavity(0.05), 0.30, 0.95)
        spots = N.ramp(N.noise(9, 6), 0.50, 0.72)
        dirty = N.math('MULTIPLY', N.math('MAXIMUM', N.math('SUBTRACT', 1.0, cav), N.math('MULTIPLY', spots, 0.45)), dirt)
        edge = N.edge(0.005)
        dirty = N.math('MULTIPLY', dirty, N.math('SUBTRACT', 1.0, N.math('MULTIPLY', edge, 0.8)))
        col = N.mix(edge, color, tuple(min(1, c * 1.35 + 0.05) for c in color))
        col = N.mix(dirty, col, tuple(t + 0.12 * c for t, c in zip(tarnish, color)))
        scr = N.ramp(N.noise(60, 3, (1, 1, 14)), 0.55, 0.75)
        r = N.math('ADD', N.math('MULTIPLY_ADD', dirty, 0.45, rough), N.math('MULTIPLY', scr, 0.12))
        h = N.math('ADD', N.math('MULTIPLY', N.voronoi(26, 'SMOOTH_F1'), hammered), N.math('MULTIPLY', scr, -0.05))
        return col, r, N.math('SUBTRACT', 1.0, N.math('MULTIPLY', dirty, 0.55)), h
    return material(name, f)


def cloth(name, color, weave=420, fade=0.22, rough=0.90):
    def f(N):
        cav = N.ramp(N.cavity(0.10), 0.25, 1.0)
        big = N.noise(5, 5)
        col = N.mix(N.math('MULTIPLY', N.ramp(big, 0.35, 0.75), fade), color, tuple(min(1, c * 1.5 + 0.035) for c in color))
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, cav), 0.75), col, tuple(c * 0.25 for c in color))
        # Dust climbs from the hem.
        sep = N.new('ShaderNodeSeparateXYZ'); N.put(sep.inputs[0], N.pos())
        hem = N.math('MULTIPLY', N.ramp(sep.outputs['Z'], 0.75, 0.15), N.ramp(big, 0.3, 0.7))
        col = N.mix(N.math('MULTIPLY', hem, 0.45), col, (0.16, 0.12, 0.08))
        h = N.math('ADD', N.math('MULTIPLY', N.noise(weave, 1), 0.10), N.math('MULTIPLY', N.noise(22, 4), 0.55))
        return col, rough, 0.0, h
    return material(name, f)


def leather(name='leather', color=(0.12, 0.055, 0.025)):
    def f(N):
        edge = N.edge(0.006); n = N.noise(30, 6)
        col = N.mix(N.ramp(n, 0.35, 0.7), color, tuple(c * 1.9 for c in color))
        col = N.mix(N.math('MULTIPLY', edge, 0.6), col, tuple(min(1, c * 3.2 + 0.03) for c in color))
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, N.ramp(N.cavity(0.04), 0.3, 1.0)), 0.8), col, tuple(c * 0.2 for c in color))
        h = N.math('ADD', N.math('MULTIPLY', N.voronoi(170, 'DISTANCE_TO_EDGE'), 0.25), N.math('MULTIPLY', n, 0.4))
        return col, N.math('MULTIPLY_ADD', n, 0.25, 0.42), 0.0, h
    return material(name, f)


def wood(name='wood', color=(0.17, 0.085, 0.038), stretch=(9, 9, 0.8)):
    def f(N):
        g = N.noise(7, 8, stretch, 0.65); cr = N.ramp(N.noise(14, 4, stretch), 0.62, 0.70)
        col = N.mix(N.ramp(g, 0.35, 0.65), tuple(c * 0.55 for c in color), tuple(c * 1.6 for c in color))
        col = N.mix(N.math('MULTIPLY', cr, 0.8), col, tuple(c * 0.12 for c in color))
        col = N.mix(N.math('MULTIPLY', N.edge(0.008), 0.5), col, tuple(c * 2.4 for c in color))
        return col, N.math('MULTIPLY_ADD', g, 0.2, 0.52), 0.0, N.math('SUBTRACT', N.math('MULTIPLY', g, 0.6), cr)
    return material(name, f)


def skin(name='skin', color=(0.47, 0.26, 0.17)):
    def f(N):
        n = N.noise(14, 5)
        col = N.mix(N.ramp(n, 0.35, 0.7), color, (color[0] * 1.05, color[1] * 0.74, color[2] * 0.68))
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, N.ramp(N.cavity(0.025), 0.25, 0.95)), 0.75), col, tuple(c * 0.30 for c in color))
        return col, N.math('MULTIPLY_ADD', n, 0.15, 0.42), 0.0, N.math('MULTIPLY', N.noise(260, 3), 0.10)
    return material(name, f)


def hair(name, color):
    def f(N):
        n = N.noise(60, 4, (1, 1, 0.12))
        col = N.mix(N.ramp(n, 0.35, 0.65), tuple(c * 0.4 for c in color), color)
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, N.ramp(N.cavity(0.03), 0.2, 1.0)), 0.7), col, tuple(c * 0.2 for c in color))
        return col, 0.55, 0.0, N.math('MULTIPLY', n, 0.9)
    return material(name, f)


def stone(name, color, rough=0.82, scale=1.0, moss=0.25):
    def f(N):
        n = N.noise(6 * scale, 9, rough=0.68); fine = N.noise(70 * scale, 4)
        crack = N.ramp(N.voronoi(4.2 * scale, 'DISTANCE_TO_EDGE'), 0.012, 0.0)
        col = N.mix(N.ramp(n, 0.33, 0.68), tuple(c * 0.55 for c in color), tuple(c * 1.35 for c in color))
        col = N.mix(N.math('MULTIPLY', N.edge(0.012), 0.55), col, tuple(min(1, c * 1.9) for c in color))
        cav = N.math('SUBTRACT', 1.0, N.ramp(N.cavity(0.07), 0.3, 1.0))
        col = N.mix(N.math('MULTIPLY', cav, 0.85), col, tuple(c * 0.16 for c in color))
        geo = N.new('ShaderNodeSeparateXYZ'); N.put(geo.inputs[0], N.new('ShaderNodeNewGeometry').outputs['Normal'])
        mo = N.math('MULTIPLY', N.math('MULTIPLY', N.ramp(N.noise(4 * scale, 5), 0.5, 0.62), N.ramp(geo.outputs['Z'], 0.2, 0.9)), moss)
        col = N.mix(mo, col, (0.06, 0.085, 0.022))
        h = N.math('SUBTRACT', N.math('MULTIPLY_ADD', n, 1.6, N.math('MULTIPLY', fine, 0.35)), N.math('MULTIPLY', crack, 0.9))
        return col, N.math('MULTIPLY_ADD', fine, 0.15, rough - 0.07), 0.0, h
    return material(name, f, bump=0.012)


def flat(name, color, rough=0.5, metalness=0.0):
    return material(name, lambda N: (color, rough, metalness, 0.0))


def palette(team):
    """The materials every figure of a team shares."""
    T = TEAMS[team]
    trim = metal('trim_' + team, (0.95, 0.58, 0.20), 0.26, 0.6, 0.1) if T['metal'] == 'gold' else metal('trim_' + team, (0.86, 0.90, 0.96), 0.24, 0.6, 0.1)
    return dict(
        plate=metal('plate_' + team, T['plate'], 0.30), trim=trim, iron=metal('iron', (0.22, 0.215, 0.21), 0.46, 0.8, 0.5),
        cloth=cloth('cloth_' + team, T['cloth']), cloth2=cloth('cloth2_' + team, T['cloth2']),
        linen=cloth('linen', (0.42, 0.36, 0.27)), leather=leather(), dark=flat('dark', (0.004, 0.004, 0.005), 0.9),
        wood=wood(), skin=skin(), stone=stone('stone_' + team, T['stone']), earth=stone('earth', (0.13, 0.10, 0.07), 0.93, 2.2, 0.55),
        mail=mail(), T=T, team=team)


def mail():
    def f(N):
        v = N.voronoi(150)
        ring = N.ramp(N.math('ABSOLUTE', N.math('SUBTRACT', v, 0.33)), 0.16, 0.04)
        col = N.mix(ring, (0.02, 0.02, 0.022), (0.46, 0.46, 0.47))
        col = N.mix(N.math('MULTIPLY', N.math('SUBTRACT', 1.0, N.ramp(N.cavity(0.05), 0.25, 1.0)), 0.7), col, (0.02, 0.017, 0.013))
        return col, 0.42, N.math('MULTIPLY_ADD', ring, 0.7, 0.25), ring
    return material('mail', f, bump=0.004)


# ------------------------------------------------------------ from the body

def shell(body, mask, mat, offset=0.012, thick=0.006, smooth=6, groups=('body',), sub=1, name='shell', V=None):
    """A garment or plate: the body faces whose vertices are all in `mask`,
    evened out, pushed off the skin and given thickness."""
    V = body.verts() if V is None else V
    fs = [f for f in body.faces(*groups) if all(mask[i] for i in f)]
    used = sorted({i for f in fs for i in f}); idx = {i: k for k, i in enumerate(used)}
    ob = mesh(name, V[used], [[idx[i] for i in f] for f in fs], mat)
    if smooth: mod(ob, 'SMOOTH', iterations=smooth, factor=0.5)
    c, n = coords(ob), normals(ob)
    off = offset(c, n) if callable(offset) else offset
    set_coords(ob, c + n * (off if np.isscalar(off) else off[:, None]))
    if sub: mod(ob, 'SUBSURF', levels=sub, subdivision_type='CATMULL_CLARK')
    ob['open'] = True
    return ob


def thicken(ob, t=0.006, bevel=0.0):
    mod(ob, 'SOLIDIFY', thickness=t, offset=1.0, use_even_offset=False)
    if bevel: mod(ob, 'BEVEL', width=bevel, segments=2, limit_method='ANGLE', angle_limit=math.radians(50))
    return ob


def rim(ob, mat, r=0.006, pick=None, res=6, name='rim'):
    """A rolled edge along an open mesh's boundary loops."""
    bm = bmesh.new(); bm.from_mesh(ob.data)
    left = {e for e in bm.edges if e.is_boundary}
    out = []
    while left:
        e = left.pop(); a, b = e.verts; loop = [a, b]
        while True:
            nx = next((x for x in loop[-1].link_edges if x in left), None)
            if not nx: break
            left.discard(nx); loop.append(nx.other_vert(loop[-1]))
            if loop[-1] is loop[0]: break
        cyc = loop[-1] is loop[0]
        pts = [np.array(v.co) for v in (loop[:-1] if cyc else loop)]
        if len(pts) < 6 or (pick and not pick(np.mean(pts, 0))): continue
        for _ in range(3):
            q = [(pts[i - 1] + 2 * pts[i] + pts[(i + 1) % len(pts)]) / 4 for i in range(len(pts))]
            if not cyc: q[0], q[-1] = pts[0], pts[-1]
            pts = q
        out.append(tube(pts, r, mat, cyclic=cyc, res=res, name=name))
    bm.free()
    return out


def tube(points, r, mat, cyclic=False, res=8, name='tube', taper=None, flat_=1.0):
    """A bar swept through points; r may be a list along it."""
    P = [np.asarray(p, float) for p in points]; n = len(P)
    rs = [r] * n if np.isscalar(r) else list(r)
    V, F = [], []
    t0 = None; nrm = None
    for i in range(n):
        a = P[(i - 1) % n] if cyclic or i else P[0]; b = P[(i + 1) % n] if cyclic or i < n - 1 else P[-1]
        t = unit(b - a)
        if nrm is None:
            nrm = unit(np.cross(t, (0, 0, 1) if abs(t[2]) < 0.9 else (1, 0, 0)))
        else:
            nrm = unit(nrm - np.dot(nrm, t) * t)
        bi = np.cross(t, nrm)
        for k in range(res):
            w = TAU * k / res
            V.append(P[i] + rs[i] * (math.cos(w) * nrm + math.sin(w) * flat_ * bi))
    for i in range(n if cyclic else n - 1):
        j = (i + 1) % n
        for k in range(res):
            l = (k + 1) % res
            F.append([i * res + k, i * res + l, j * res + l, j * res + k])
    if not cyclic:
        F.append(list(range(res))[::-1]); F.append([(n - 1) * res + k for k in range(res)])
    ob = mesh(name, V, F, mat)
    fix(ob)
    return ob


def fix(ob):
    bm = bmesh.new(); bm.from_mesh(ob.data); bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bm.to_mesh(ob.data); bm.free()
    return ob


def lathe(profile, mat, segs=32, at=(0, 0, 0), axis=(0, 0, 1), squash=1.0, name='lathe', hard=38, wobble=None):
    """Rings of (radius, height) turned about an axis; closed at both ends."""
    V, F = [], []
    ax = unit(axis); x = unit(np.cross((0, 1, 0) if abs(ax[1]) < 0.9 else (1, 0, 0), ax)); y = np.cross(ax, x)
    for r, h in profile:
        for i in range(segs):
            a = TAU * i / segs
            k = r * (1 + (wobble(a, h) if wobble else 0))
            V.append(np.asarray(at) + ax * h + k * (math.cos(a) * x + math.sin(a) * squash * y))
    for j in range(len(profile) - 1):
        for i in range(segs):
            l = (i + 1) % segs
            F.append([j * segs + i, j * segs + l, (j + 1) * segs + l, (j + 1) * segs + i])
    F.append(list(range(segs))[::-1]); F.append([(len(profile) - 1) * segs + i for i in range(segs)])
    ob = mesh(name, V, F, mat); fix(ob)
    return sharpen(ob, hard)


def box(size, mat, at=(0, 0, 0), R=None, bevel=0.004, name='box', segs=2):
    bm = bmesh.new(); r = bmesh.ops.create_cube(bm, size=1.0)
    M = Matrix.Translation(Vector(at)) @ (Matrix(R.tolist()).to_4x4() if R is not None else Matrix.Identity(4)) @ Matrix.Diagonal((*size, 1))
    bmesh.ops.transform(bm, matrix=M, verts=r['verts'])
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free(); me.shade_smooth()
    ob = link(name, me); me.materials.append(mat)
    if bevel: mod(ob, 'BEVEL', width=bevel, segments=segs, limit_method='ANGLE')
    return sharpen(ob, 50)


def ball(at, r, mat, segs=24, R=None, name='ball'):
    bm = bmesh.new(); bmesh.ops.create_uvsphere(bm, u_segments=segs, v_segments=segs // 2, radius=1)
    rr = (r, r, r) if np.isscalar(r) else r
    M = Matrix.Translation(Vector(at)) @ (Matrix(R.tolist()).to_4x4() if R is not None else Matrix.Identity(4)) @ Matrix.Diagonal((*rr, 1))
    bmesh.ops.transform(bm, matrix=M, verts=bm.verts)
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free(); me.shade_smooth(); me.materials.append(mat)
    return link(name, me)


def extrude_outline(pts, thick, mat, at, R, bevel=0.003, name='plate'):
    """A flat shape from a 2D outline (x, y) with thickness along its z."""
    n = len(pts)
    V = [np.asarray(at) + R @ np.array([p[0], p[1], s * thick / 2]) for s in (-1, 1) for p in pts]
    F = [list(range(n))[::-1], [n + i for i in range(n)]] + [[i, (i + 1) % n, n + (i + 1) % n, n + i] for i in range(n)]
    ob = mesh(name, V, F, mat); fix(ob)
    if bevel: mod(ob, 'BEVEL', width=bevel, segments=2, limit_method='ANGLE', angle_limit=math.radians(60))
    return sharpen(ob, 45)


# ------------------------------------------------------------ cloth

def drape(ob, colliders, pins, frames=45, stiff=4.0, mass=0.3, wind=None, gap=0.012, self_=True, bend=0.8):
    """Let an open mesh fall as cloth. pins: vertex weights 0..1."""
    g = ob.vertex_groups.new(name='pin')
    for i, w in enumerate(pins):
        if w > 0: g.add([i], float(w), 'REPLACE')
    for c in colliders:
        m = c.modifiers.new('coll', 'COLLISION')
        c.collision.thickness_outer = gap; c.collision.cloth_friction = 12
    m = ob.modifiers.new('cloth', 'CLOTH'); s = m.settings
    s.quality = 8; s.mass = mass; s.tension_stiffness = s.compression_stiffness = 18 * stiff / 4; s.shear_stiffness = 6; s.bending_stiffness = bend
    s.air_damping = 1.5; s.vertex_group_mass = 'pin'
    m.collision_settings.collision_quality = 4; m.collision_settings.distance_min = gap
    m.collision_settings.use_self_collision = self_; m.collision_settings.self_distance_min = 0.006
    m.point_cache.frame_start = 1; m.point_cache.frame_end = frames
    f = None
    if wind is not None:
        bpy.ops.object.effector_add(type='WIND', location=(0, 0, 0)); f = bpy.context.object
        f.rotation_mode = 'QUATERNION'; f.rotation_quaternion = Vector((0, 0, 1)).rotation_difference(Vector(unit(wind)))
        f.field.strength = float(np.linalg.norm(wind)); f.field.noise = 1.5
    sc = bpy.context.scene; sc.frame_end = frames
    for k in range(1, frames + 1): sc.frame_set(k)
    dg = bpy.context.evaluated_depsgraph_get()
    me = bpy.data.meshes.new_from_object(ob.evaluated_get(dg))
    mats = list(ob.data.materials)
    ob.modifiers.clear(); ob.data = me
    if not me.materials:
        for x in mats: me.materials.append(x)
    me.shade_smooth()
    for c in colliders:
        for x in [x for x in c.modifiers if x.type == 'COLLISION']: c.modifiers.remove(x)
    if f: bpy.data.objects.remove(f)
    sc.frame_set(1)
    return ob


def sheet(fn, nu, nv, mat, name='sheet', cyclic=False):
    """A grid surface fn(u, v) with u, v in 0..1."""
    V = [fn(i / (nu if cyclic else nu - 1), j / (nv - 1)) for j in range(nv) for i in range(nu)]
    F = []
    for j in range(nv - 1):
        for i in range(nu if cyclic else nu - 1):
            l = (i + 1) % nu
            F.append([j * nu + i, j * nu + l, (j + 1) * nu + l, (j + 1) * nu + i])
    return mesh(name, V, F, mat)


# ------------------------------------------------------------ output

def join(objs, name):
    for o in objs:
        if not o.data.uv_layers: o.data.uv_layers.new(name='UVMap')
        elif o.data.uv_layers[0].name != 'UVMap': o.data.uv_layers[0].name = 'UVMap'
    bpy.ops.object.select_all(action='DESELECT')
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    if len(objs) > 1: bpy.ops.object.join()
    ob = bpy.context.view_layer.objects.active; ob.name = name
    return ob


def tris(ob): return sum(len(p.vertices) - 2 for p in ob.data.polygons)


def low(objs, budget, name):
    """A low-poly copy: each part gets a share of the budget by area and detail."""
    copies = []
    for o in objs:
        c = o.copy(); c.data = o.data.copy(); bpy.context.scene.collection.objects.link(c); copies.append(c)
    def weight(o):
        area = sum(p.area for p in o.data.polygons)
        return (area ** 0.6) * (tris(o) ** 0.25) * o.get('keep', 1.0)
    w = [weight(c) for c in copies]; t = sum(w)
    for c, x in zip(copies, w):
        want = max(budget * x / t, 12); have = tris(c)
        if have > want: mod(c, 'DECIMATE', ratio=want / have, use_collapse_triangulate=True)
    ob = join(copies, name)
    ob.data.materials.clear()
    for p in ob.data.polygons: p.material_index = 0
    ob.data.shade_smooth()
    return sharpen(ob, 62)


def unseen(ob, reach=0.5, rays=20):
    """Delete the faces no eye can meet: insides of plates, sleeves and boots.
    A face goes when no ray from it gets `reach` metres away."""
    from mathutils.bvhtree import BVHTree
    bm = bmesh.new(); bm.from_mesh(ob.data); bm.normal_update(); tree = BVHTree.FromBMesh(bm)
    rng = np.random.default_rng(5); d = rng.normal(size=(rays, 3)); d /= np.linalg.norm(d, axis=1)[:, None]; dirs = [Vector(x) for x in d]
    gone = []
    for f in bm.faces:
        c = f.calc_center_median(); n = f.normal
        spots = [c] + [c.lerp(v.co, 0.7) for v in f.verts]; seen = False
        for x in dirs:
            r = (x + n * 1.02).normalized()
            if any(tree.ray_cast(p + n * 0.003, r, reach)[0] is None for p in spots): seen = True; break
        if not seen: gone.append(f)
    k = len(gone); bmesh.ops.delete(bm, geom=gone, context='FACES'); bm.to_mesh(ob.data); bm.free()
    print(f'  {k} unseen faces dropped', flush=True)
    return ob


def favour(ob, share):
    """Give uv islands more of the picture: share(centre) is how much larger."""
    bm = bmesh.new(); bm.from_mesh(ob.data); lay = bm.loops.layers.uv.active; done = set()
    for f in bm.faces:
        if f in done: continue
        isle, todo = [], [f]; done.add(f)
        while todo:
            g = todo.pop(); isle.append(g)
            for l in g.loops:
                for m in l.edge.link_loops:
                    o = m.face
                    if o in done: continue
                    same = [k for k in o.loops if k.vert == l.vert]
                    if same and (same[0][lay].uv - l[lay].uv).length < 1e-6: done.add(o); todo.append(o)
        k = share(sum((g.calc_center_median() for g in isle), Vector()) / len(isle))
        if k == 1: continue
        ls = [l for g in isle for l in g.loops]; c = sum((l[lay].uv for l in ls), Vector((0, 0))) / len(ls)
        for l in ls: l[lay].uv = c + (l[lay].uv - c) * k
    bm.to_mesh(ob.data); bm.free()


def bake(hi, lo, size, path, base_scale=1.0, cage=0.009, share=None):
    """Bake hi's materials onto lo and write path (.glb). share: see favour."""
    sc = bpy.context.scene
    t1 = time.time()
    bm = bmesh.new(); bm.from_mesh(lo.data)
    # The underside stands on the board: no texture for it.
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if all(v.co.z < 0.004 for v in f.verts)], context='FACES'); bm.to_mesh(lo.data); bm.free()
    active(lo)
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=0.0, scale_to_bounds=False)
    bpy.ops.uv.average_islands_scale()
    if share: bpy.ops.object.mode_set(mode='OBJECT'); favour(lo, share); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.pack_islands(margin=3.0 / size, rotate=True)
    bpy.ops.object.mode_set(mode='OBJECT')
    print(f'  uv {time.time() - t1:.0f} s', flush=True)
    bm = bpy.data.materials.new('bake'); bm.use_nodes = True; lo.data.materials.clear(); lo.data.materials.append(bm)
    srcs = {s.material for s in hi.material_slots if s.material}
    imgs = {}
    for ch in ('base', 'orm', 'normal'):
        img = bpy.data.images.new(f'{lo.name}_{ch}', size, size, alpha=False)
        if ch != 'base': img.colorspace_settings.name = 'Non-Color'
        n = bm.node_tree.nodes.new('ShaderNodeTexImage'); n.image = img; bm.node_tree.nodes.active = n
        saved = []
        if ch != 'normal':
            for m in srcs:
                nt = m.node_tree; out = next(x for x in nt.nodes if x.type == 'OUTPUT_MATERIAL')
                saved.append((m, out.inputs['Surface'].links[0].from_socket))
                em = nt.nodes.new('ShaderNodeEmission'); em.name = 'zz'
                c = nt.nodes['channels']
                if ch == 'base': nt.links.new(c.outputs['base'], em.inputs['Color'])
                else:
                    cb = nt.nodes.new('ShaderNodeCombineColor'); cb.name = 'zc'
                    ao = nt.nodes.new('ShaderNodeAmbientOcclusion'); ao.name = 'za'; ao.samples = 4; ao.inputs['Distance'].default_value = 0.35
                    ao.only_local = True  # not the low mesh, which lies on the same surface
                    nt.links.new(ao.outputs['AO'], cb.inputs[0]); nt.links.new(c.outputs['rough'], cb.inputs[1]); nt.links.new(c.outputs['metal'], cb.inputs[2])
                    nt.links.new(cb.outputs[0], em.inputs['Color'])
                nt.links.new(em.outputs[0], out.inputs['Surface'])
        bpy.ops.object.select_all(action='DESELECT'); hi.select_set(True); lo.select_set(True)
        bpy.context.view_layer.objects.active = lo
        b = sc.render.bake; b.use_selected_to_active = True; b.cage_extrusion = cage; b.max_ray_distance = cage * 2.5
        sc.cycles.samples = 4 if ch == 'normal' else 8
        t0 = time.time()
        bpy.ops.object.bake(type='NORMAL' if ch == 'normal' else 'EMIT', use_clear=True, margin=size // 32)
        print(f'  {ch} {time.time() - t0:.0f} s', flush=True)
        for m, sock in saved:
            nt = m.node_tree; out = next(x for x in nt.nodes if x.type == 'OUTPUT_MATERIAL')
            nt.links.new(sock, out.inputs['Surface'])
            for z in ('zz', 'zc', 'za'):
                if z in nt.nodes: nt.nodes.remove(nt.nodes[z])
        bm.node_tree.nodes.remove(n)
        imgs[ch] = img
    lo.data.materials.clear()
    lo.data.materials.append(textured(lo.name, imgs))
    export([lo], path)
    return lo


def textured(name, imgs):
    mat = bpy.data.materials.new(name); mat.use_nodes = True
    nt = mat.node_tree; b = nt.nodes['Principled BSDF']
    tb, tn, to = (nt.nodes.new('ShaderNodeTexImage') for _ in range(3))
    tb.image, tn.image, to.image = imgs['base'], imgs['normal'], imgs['orm']
    nt.links.new(tb.outputs['Color'], b.inputs['Base Color'])
    nm = nt.nodes.new('ShaderNodeNormalMap'); nt.links.new(tn.outputs['Color'], nm.inputs['Color']); nt.links.new(nm.outputs[0], b.inputs['Normal'])
    sep = nt.nodes.new('ShaderNodeSeparateColor'); nt.links.new(to.outputs['Color'], sep.inputs['Color'])
    nt.links.new(sep.outputs['Green'], b.inputs['Roughness']); nt.links.new(sep.outputs['Blue'], b.inputs['Metallic'])
    g = bpy.data.node_groups.get('glTF Material Output')
    if g is None:
        g = bpy.data.node_groups.new('glTF Material Output', 'ShaderNodeTree')
        g.interface.new_socket('Occlusion', in_out='INPUT', socket_type='NodeSocketFloat')
    gn = nt.nodes.new('ShaderNodeGroup'); gn.node_tree = g; nt.links.new(sep.outputs['Red'], gn.inputs['Occlusion'])
    return mat


def export(objs, path, quality=86):
    bpy.ops.object.select_all(action='DESELECT')
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    bpy.ops.export_scene.gltf(filepath=path, use_selection=True, export_format='GLB', export_yup=True, export_apply=True,
        export_texcoords=True, export_normals=True, export_tangents=False, export_image_format='JPEG', export_jpeg_quality=quality)
    b = open(path, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n])
    # Keep UV seams while Warp's cluster detail levels simplify the mesh.
    for m in j.get('materials', []): m.setdefault('extras', {})['warpPreserveShading'] = True
    js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); rest = b[20 + n:]
    open(path, 'wb').write(struct.pack('<III', 0x46546C67, 2, 20 + len(js) + len(rest)) + struct.pack('<I', len(js)) + b'JSON' + js + rest)


def preview(objs, path, cam=(1.7, 4.2, 1.9), look=(0, 0, 0.95), size=(640, 800), samples=32, fov=32):
    """A quick Cycles picture under a warm low sun and a cool sky."""
    s = bpy.context.scene
    for o in s.collection.objects: o.hide_render = o not in objs
    c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); s.collection.objects.link(c); s.camera = c
    c.data.angle = math.radians(fov); c.location = cam
    c.rotation_euler = (Vector(look) - Vector(cam)).to_track_quat('-Z', 'Y').to_euler()
    for e, col, d in ((4.5, (1, 0.82, 0.6), (-0.7, -0.75, -0.55)), (1.6, (0.55, 0.7, 1), (0.8, 0.4, -0.3))):
        l = bpy.data.objects.new('l', bpy.data.lights.new('l', 'SUN')); l.data.energy = e; l.data.color = col; l.data.angle = 0.05
        l.rotation_euler = Vector(d).to_track_quat('-Z', 'Y').to_euler(); s.collection.objects.link(l)
    w = bpy.data.worlds.new('w'); s.world = w; w.use_nodes = True
    nt = w.node_tree; g = nt.nodes.new('ShaderNodeTexGradient'); t = nt.nodes.new('ShaderNodeTexCoord'); m = nt.nodes.new('ShaderNodeMapping')
    m.inputs['Rotation'].default_value = (0, math.pi / 2, 0); r = nt.nodes.new('ShaderNodeValToRGB')
    r.color_ramp.elements[0].color = (0.75, 0.55, 0.38, 1); r.color_ramp.elements[1].color = (0.14, 0.24, 0.46, 1)
    nt.links.new(t.outputs['Generated'], m.inputs[0]); nt.links.new(m.outputs[0], g.inputs[0]); nt.links.new(g.outputs[0], r.inputs[0])
    nt.links.new(r.outputs[0], nt.nodes['Background'].inputs[0]); nt.nodes['Background'].inputs[1].default_value = 0.8
    s.cycles.samples = samples; s.cycles.use_denoising = False
    s.render.resolution_x, s.render.resolution_y = size; s.render.filepath = path; s.view_settings.view_transform = 'AgX'
    bpy.ops.render.render(write_still=True)
    s.collection.objects.unlink(c)
    for o in [o for o in s.collection.objects if o.type == 'LIGHT']: bpy.data.objects.remove(o)
    for o in s.collection.objects: o.hide_render = False
