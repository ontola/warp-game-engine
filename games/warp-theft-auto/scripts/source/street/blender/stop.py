"""US stop sign, MUTCD R1-1 30 in, on a galvanized U-channel post (after
CC BY-SA photos of stop signs in Florida and Louisiana on Commons). The
face is printed sheeting: a label in the bake source, so the legend lives
in every level's texture instead of geometry that cluster LOD would drop.
Three detail levels from one recipe.  python3 stop.py OUTDIR (writes stop-sign_lod0..2.glb)"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import labels as LB

FLAT = 0.381          # centre to flat (30 in across flats)
CZ = 2.45             # sign centre: bottom edge 7 ft above the pavement
PLATE = (-0.0045, -0.0015)   # plate back..front is y in this range (front -Y)
TOP = CZ + 0.30       # post top, behind the sign

def octagon_prism(bm, r_flat, y0, y1, corner=0.0, corner_segs=0):
    """Octagonal plate in the XZ plane between y0 (front) and y1 (back),
    optionally with rounded corners."""
    R = r_flat / math.cos(math.pi / 8)
    pts = []
    for k in range(8):
        a = math.pi / 8 + k * math.pi / 4
        if corner_segs == 0:
            pts.append((R * math.cos(a), R * math.sin(a)))
        else:
            # Pull the corner in along its bisector and sweep an arc there.
            rc = corner / math.cos(math.pi / 8)
            cx, cz = (R - rc) * math.cos(a), (R - rc) * math.sin(a)
            for j in range(corner_segs + 1):
                b = a - math.pi / 8 + (math.pi / 4) * j / corner_segs
                pts.append((cx + corner * math.cos(b), cz + corner * math.sin(b)))
    front = [bm.verts.new((x, y0, CZ + z)) for x, z in pts]
    back = [bm.verts.new((x, y1, CZ + z)) for x, z in pts]
    n = len(pts)
    bm.faces.new(front)                          # faces -Y (CCW seen from front)
    bm.faces.new(list(reversed(back)))
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((front[j], front[i], back[i], back[j]))

def extrude_loop(bm, loop, z0, z1):
    """Prism from a closed XY polygon (counter-clockwise seen from +Z)."""
    lo = [bm.verts.new((x, y, z0)) for x, y in loop]
    hi = [bm.verts.new((x, y, z1)) for x, y in loop]
    n = len(loop)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((lo[i], lo[j], hi[j], hi[i]))
    return lo, hi

def channel_loop(d):
    """U-channel post section: web at y=0 facing the sign, legs and lips
    toward +Y. Thick polyline as one closed loop."""
    t = 0.0045
    if d == 0:
        c = [(-0.052, 0.036), (-0.040, 0.034), (-0.027, 0.0), (0.027, 0.0), (0.040, 0.034), (0.052, 0.036)]
    else:
        c = [(-0.040, 0.034), (-0.027, 0.0), (0.027, 0.0), (0.040, 0.034)]
    inner = [(x * (1 - t / 0.05), y + t) for x, y in reversed(c)]
    return list(reversed(c + inner))

def build(d, mats=None, source=False):
    parts = []
    def add(ob, key): parts.append((ob, key))
    bm = bmesh.new()
    if d == 0: octagon_prism(bm, FLAT, PLATE[0], PLATE[1], 0.02, 3)
    elif d == 1: octagon_prism(bm, FLAT, PLATE[0], PLATE[1], 0.02, 1)
    else: octagon_prism(bm, FLAT, PLATE[0], PLATE[1])
    add(K.obj_from_bmesh('plate', bm, 30), 'alu')
    bm = bmesh.new()
    lo, hi = extrude_loop(bm, channel_loop(0), 0.0, TOP)   # the lips set the post's width
    bm.faces.new(hi)
    bm.normal_update()
    add(K.obj_from_bmesh('post', bm, 30), 'post')
    if d == 0:
        # Two bolts through the face into the web, with nylon washers.
        for z in (CZ - 0.31, CZ + 0.31):
            b = bmesh.new()
            K.lathe_along(b, [(0.016, 0.0), (0.016, 0.0015)], 16, (0, PLATE[0], z), (0, -1, 0))
            add(K.obj_from_bmesh('washer', b, 40), 'washer')
            b = bmesh.new()
            K.lathe_along(b, [(0.0085, 0.0015), (0.0085, 0.006), (0.005, 0.008)], 12, (0, PLATE[0], z), (0, -1, 0))
            add(K.obj_from_bmesh('bolt', b, 40), 'steel')
            b = bmesh.new()
            K.lathe_along(b, [(0.009, 0.0045), (0.009, 0.012)], 6, (0, 0.0, z), (0, 1, 0))
            add(K.obj_from_bmesh('nut', b, 40), 'steel')
    if source:
        y = PLATE[0] - 0.0012
        add(K.quad('face', [(-FLAT, y, CZ - FLAT), (FLAT, y, CZ - FLAT), (FLAT, y, CZ + FLAT), (-FLAT, y, CZ + FLAT)]), 'face')
    if mats:
        for ob, key in parts:
            ob.data.materials.clear(); ob.data.materials.append(mats[key])
    return K.join([o for o, _ in parts], f'stop-sign_lod{d}')

def post_material():
    """Hot-dip galvanized steel: spangled grey, darker toward the ground,
    3/8 in holes on 1 in centres punched through the web."""
    m = K.flat_material('stop_post', (0.42, 0.43, 0.44, 1), 0.42, 0.85, 0.25)
    g = m.node_tree.nodes['channels'].node_tree
    N, L = g.nodes, g.links
    out = next(n for n in N if n.type == 'GROUP_OUTPUT')
    base_src = out.inputs['base'].links[0].from_socket
    tc = N.new('ShaderNodeTexCoord'); sep = N.new('ShaderNodeSeparateXYZ'); L.new(tc.outputs['Object'], sep.inputs[0])
    def mth(op, a, b=None):
        n = N.new('ShaderNodeMath'); n.operation = op
        for i, x in enumerate((a, b)):
            if x is None: continue
            if isinstance(x, (int, float)): n.inputs[i].default_value = x
            else: L.new(x, n.inputs[i])
        return n.outputs[0]
    pitch = 0.0254
    fz = mth('SUBTRACT', mth('FRACT', mth('DIVIDE', sep.outputs['Z'], pitch)), 0.5)
    dz = mth('MULTIPLY', fz, pitch)
    r2 = mth('ADD', mth('MULTIPLY', sep.outputs['X'], sep.outputs['X']), mth('MULTIPLY', dz, dz))
    hole = mth('LESS_THAN', r2, 0.0048 ** 2)
    hole = mth('MULTIPLY', hole, mth('LESS_THAN', sep.outputs['Y'], 0.006))   # web only
    mix = N.new('ShaderNodeMix'); mix.data_type = 'RGBA'
    L.new(hole, mix.inputs['Factor']); L.new(base_src, mix.inputs[6]); mix.inputs[7].default_value = (0.01, 0.01, 0.01, 1)
    # Grime splashed up from the gutter.
    low = mth('SUBTRACT', 1.0, mth('MULTIPLY', sep.outputs['Z'], 2.5)); low.node.use_clamp = True
    mix2 = N.new('ShaderNodeMix'); mix2.data_type = 'RGBA'
    L.new(mth('MULTIPLY', low, 0.6), mix2.inputs['Factor']); L.new(mix.outputs[2], mix2.inputs[6]); mix2.inputs[7].default_value = (0.08, 0.07, 0.055, 1)
    L.new(mix2.outputs[2], out.inputs['base'])
    return m

def front(c, n):
    return n.y < -0.9 and c.z > CZ - FLAT - 0.01 and c.y < PLATE[0] + 0.0005

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    tmp = os.path.join(outdir, 'src'); os.makedirs(tmp, exist_ok=True)
    LB.stop_face(f'{tmp}/face.png', 11)
    K.reset()
    mats = {
        'alu': K.flat_material('stop_alu', (0.50, 0.51, 0.52, 1), 0.45, 0.9, 0.2),
        'post': post_material(),
        'steel': K.flat_material('stop_steel', (0.35, 0.34, 0.33, 1), 0.5, 0.9, 0.3),
        'washer': K.flat_material('stop_washer', (0.75, 0.74, 0.70, 1), 0.5, 0.0, 0.1),
        'face': K.image_material('stop_face', f'{tmp}/face.png', 0.38),
    }
    hi = build(0, mats, source=True); hi.name = 'stop_source'
    sizes = [1024, 512, 256]
    for d in range(3):
        lo = build(d)
        K.uv_hero(lo, front, 0.6, (-FLAT, 0, CZ - FLAT), (1, 0, 0), (0, 0, 1), (2 * FLAT, 2 * FLAT))
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'stop-sign_lod{d}')
        K.export_glb(lo, os.path.join(outdir, f'stop-sign_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        lo.hide_render = True; lo.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
