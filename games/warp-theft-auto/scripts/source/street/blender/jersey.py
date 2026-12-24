"""Water-filled plastic road barrier, 1.2 m long and 0.8 m high: the
New Jersey profile in blow-moulded HDPE with a filler cap and interlock
lugs.
Red and white versions alternate in a line. python3 jersey.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K

L = 1.20
PROFILE = [(-0.225, 0.0), (0.225, 0.0), (0.225, 0.09), (0.13, 0.30), (0.08, 0.80), (-0.08, 0.80), (-0.13, 0.30), (-0.225, 0.09)]

def shell(d):
    bm = bmesh.new()
    ends = []
    for x in (-L / 2, L / 2):
        ends.append([bm.verts.new((x, y, z)) for y, z in PROFILE])
    a, b = ends
    n = len(PROFILE)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((a[i], a[j], b[j], b[i]))
    bm.faces.new(list(reversed(a))); bm.faces.new(b)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    ob = K.obj_from_bmesh('shell', bm, 20)
    K.bevel(ob, 0.03, [3, 2, 1][d], 20)
    return ob

def build(d, mats):
    parts = [shell(d)]
    bm = bmesh.new(); K.lathe_along(bm, [(0.06, 0.0), (0.06, 0.03), (0.05, 0.04)], [20, 10, 6][d], (-0.3, 0, 0.795), (0, 0, 1))
    parts.append(K.obj_from_bmesh('cap', bm, 40))
    if d < 2:
        for sx in (-1, 1):
            parts.append(K.rounded_box('lug', (0.06, 0.10, 0.16), (sx * (L / 2 + 0.02), 0, 0.62 if sx > 0 else 0.42), 0.015, d))
        # Fork slots near the foot.
        for sx in (-1, 1):
            for sy in (-1, 1):
                parts.append(K.box_mesh('slot', (0.22, 0.004, 0.06), (sx * 0.3, sy * 0.2265, 0.05)))
    if mats:
        K.paint(parts[:-4] if d < 2 else parts, mats['shell'])
        if d < 2: K.paint(parts[-4:], mats['slot'])
    return K.join(parts, 'jersey')

def main(outdir):
    for colour, rgb in (('red', (0.55, 0.018, 0.012, 1)), ('white', (0.70, 0.70, 0.66, 1))):
        K.reset()
        mats = {
            'shell': K.flat_material('jersey_' + colour, rgb, 0.55, 0.0, 0.08),
            'slot': K.flat_material('jersey_slot', (0.03, 0.03, 0.03, 1), 0.8),
        }
        K.bake_levels('jersey-' + colour, lambda d, src: build(d, mats if src else None), outdir, (1024, 512, 256))

if __name__ == '__main__':
    main(sys.argv[1])
