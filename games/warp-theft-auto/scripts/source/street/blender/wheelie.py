"""Two-wheeled 240 litre wheelie bin in green HDPE: a tapered body with a rim, a
hinged lid with an overhanging grip, a moulded handle bar at the back
and two wheels on a steel axle. Front (lid grip) faces -Y.
python3 wheelie.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K

BW, BD = 0.46, 0.52   # bottom
TW, TD = 0.56, 0.70   # top
H = 0.98

def body(d):
    bm = bmesh.new(); r = bmesh.ops.create_cube(bm, size=1.0)
    for v in r['verts']:
        top = v.co.z > 0
        w, dd = (TW, TD) if top else (BW, BD)
        v.co = Vector((v.co.x * w, v.co.y * dd + (0.03 if top else 0.0), (v.co.z + 0.5) * (H - 0.10) + 0.10))
    ob = K.obj_from_bmesh('body', bm, 30)
    K.bevel(ob, 0.035, [3, 2, 1][d], 30)
    return ob

def build(d, mats):
    parts = [(body(d), 'green')]
    add = lambda ob, key: parts.append((ob, key))
    # Rim under the lid and the lid itself, overhanging at the front.
    add(K.rounded_box('rim', (TW + 0.03, TD + 0.03, 0.04), (0, 0.03, H - 0.01), 0.01, d), 'green')
    add(K.rounded_box('lid', (TW + 0.05, TD + 0.08, 0.035), (0, 0.0, H + 0.03), 0.012, d), 'green')
    if d < 2:
        add(K.rounded_box('grip', (0.30, 0.04, 0.05), (0, -TD / 2 - 0.06, H + 0.01), 0.01, d), 'green')
        # Vertical ribs at the corners of the body.
        for sx in (-1, 1):
            add(K.rounded_box('rib', (0.03, 0.03, 0.70), (sx * 0.25, -0.30, 0.50), 0.008, d), 'green')
    # Handle bar at the back top and the wheel housing.
    add(K.tube('handle', [(-0.25, TD / 2 + 0.07, H - 0.06), (0.25, TD / 2 + 0.07, H - 0.06)], 0.018, d), 'green')
    for sx in (-1, 1):
        add(K.rounded_box('hinge', (0.05, 0.08, 0.06), (sx * 0.22, TD / 2 + 0.04, H - 0.04), 0.01, d), 'green')
    add(K.tube('axle', [(-0.30, 0.25, 0.10), (0.30, 0.25, 0.10)], 0.012, d), 'steel')
    for sx in (-1, 1):
        bm = bmesh.new()
        K.lathe_along(bm, [(0.0, -0.03), (0.09, -0.03), (0.10, -0.02), (0.10, 0.02), (0.09, 0.03), (0.0, 0.03)], [24, 14, 8][d],
                      (sx * 0.31, 0.25, 0.10), (1, 0, 0))
        add(K.obj_from_bmesh('wheel', bm, 40), 'tyre')
    if mats:
        for ob, key in parts: K.paint([ob], mats[key])
    return K.join([o for o, _ in parts], 'wheelie')

def main(outdir):
    K.reset()
    mats = {
        'green': K.flat_material('wheelie_green', (0.018, 0.10, 0.035, 1), 0.55, 0.0, 0.10),
        'steel': K.flat_material('wheelie_steel', (0.30, 0.30, 0.30, 1), 0.4, 1.0),
        'tyre': K.flat_material('wheelie_tyre', (0.02, 0.02, 0.02, 1), 0.85, 0.0, 0.08),
    }
    K.bake_levels('wheelie', lambda d, src: build(d, mats if src else None), outdir, (1024, 512, 256))

if __name__ == '__main__':
    main(sys.argv[1])
