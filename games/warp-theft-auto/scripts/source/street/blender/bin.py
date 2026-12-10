"""Slatted steel litter receptacle with a lid (after a CC BY-SA photo of a
New Orleans sidewalk can on Commons). Level 0 has every bar; level 1 has
fewer; level 2 is a closed shell that carries the bars only in its baked
maps (a test of the pipeline's "small detail goes into textures" rule).
python3 bin.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import hydrant as H

SEGS = [48, 24, 16]
BARS = [40, 20, 0]
R = 0.30

def build(d, mats=None):
    s = SEGS[d]
    parts = []
    def add(ob, key): parts.append((ob, key))
    def lathe(name, prof, key, segs=s, **kw):
        bm = bmesh.new(); K.lathe_along(bm, prof, segs, (0, 0, 0), (0, 0, 1), **kw)
        add(K.obj_from_bmesh(name, bm, 40), key)
    # Foot band and middle band (flat steel straps).
    lathe('foot', [(R + 0.004, 0.0), (R + 0.006, 0.06), (R - 0.004, 0.065), (R - 0.006, 0.0)], 'steel', cap_top=False, cap_bottom=False)
    lathe('band', [(R - 0.002, 0.66), (R + 0.008, 0.665), (R + 0.008, 0.745), (R - 0.002, 0.75)], 'steel', cap_top=False, cap_bottom=False)
    # Liner inside: dark plastic, open at the top.
    lathe('liner', [(0.0, 0.03), (R - 0.03, 0.03), (R - 0.03, 0.86), (R - 0.022, 0.87)], 'liner', cap_bottom=False, cap_top=False)
    n = BARS[d]
    if n:
        for i in range(n):
            a = 2 * math.pi * i / n
            bm = bmesh.new(); res = bmesh.ops.create_cube(bm, size=1.0)
            K.transform(bm, res['verts'], Matrix.Rotation(a, 4, 'Z') @ Matrix.Translation((R, 0, 0.365)) @ Matrix.Diagonal((0.008, 0.026, 0.60, 1)))
            add(K.obj_from_bmesh('bar', bm, 30), 'steel')
            # Flared upper bar: from the band out to the rim.
            pts = [(R * math.cos(a), R * math.sin(a), 0.745)]
            for t in (0.4, 0.75, 1.0):
                rr = R + 0.065 * t * t; z = 0.745 + 0.17 * t
                pts.append((rr * math.cos(a), rr * math.sin(a), z))
            add(K.tube('flare', pts, 0.007, d, res=(3, 2, 1), ring=(6, 4, 4)), 'steel')
    else:
        # A closed shell standing in for the bars (and its flare), baked from level 0.
        lathe('shell', [(R, 0.06), (R, 0.665)], 'steel', cap_top=False, cap_bottom=False)
        lathe('shell_flare', [(R, 0.745), (R + 0.0104, 0.813), (R + 0.0366, 0.873), (R + 0.065, 0.915)], 'steel', cap_top=False, cap_bottom=False)
    # Rim: a round bar ring at the top of the flare.
    bm = bmesh.new()
    ring_pts = 4 * s // 4
    add(K.tube('rim', [((R + 0.065) * math.cos(2 * math.pi * i / ring_pts), (R + 0.065) * math.sin(2 * math.pi * i / ring_pts), 0.915) for i in range(ring_pts)], 0.011, d, res=(2, 1, 1), ring=(8, 6, 4), cyclic=True), 'steel')
    # Lid: a flat disc on a centre post.
    lathe('post', [(0.03, 0.40), (0.03, 0.96)], 'steel', segs=max(8, s // 4))
    lathe('lid', [(0.0, 0.955), (0.25, 0.955), (0.255, 0.962), (0.25, 0.975), (0.0, 0.978)], 'steel')
    if d == 0:
        # Side bracket for a bag hook.
        add(K.tube('hook', [(0.0, -R - 0.005, 0.60), (0.0, -R - 0.03, 0.60), (0.0, -R - 0.03, 0.56), (0.0, -R - 0.005, 0.56)], 0.006, d), 'steel')
    if mats:
        for ob, key in parts:
            ob.data.materials.clear(); ob.data.materials.append(mats[key])
    return K.join([o for o, _ in parts], f'bin_lod{d}')

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    K.reset()
    mats = {
        'steel': H.material((0.018, 0.019, 0.02, 1), (0.03, 0.031, 0.032, 1), 'bin_steel'),
        'liner': K.flat_material('bin_liner', (0.012, 0.012, 0.013, 1), 0.6, 0.0, 0.05),
    }
    hi = build(0, mats); hi.name = 'bin_source'
    sizes = [1024, 512, 256]
    for d in range(3):
        lo = build(d)
        K.uv_unwrap(lo, 0.006)
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'bin_lod{d}')
        K.export_glb(lo, os.path.join(outdir, f'bin_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        lo.hide_render = True; lo.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
