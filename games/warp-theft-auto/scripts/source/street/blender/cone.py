"""Traffic cone, 70 cm: a soft orange PVC cone on a square black rubber
base with two white retroreflective sleeves. The sleeves are 2 mm proud on level 0
only; the coarser levels carry them in their baked maps.
python3 cone.py OUTDIR"""
import math, os, sys
import bpy, bmesh
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K

SEGS = [40, 20, 12]
H, R0, R1 = 0.70, 0.150, 0.026

def radius(z):
    return R0 + (R1 - R0) * (z - 0.035) / (H - 0.035)

def build(d, mats):
    parts = []
    s = SEGS[d]
    def lathe(name, prof, key, **kw):
        bm = bmesh.new(); K.lathe_along(bm, prof, s, (0, 0, 0), (0, 0, 1), **kw)
        parts.append((K.obj_from_bmesh(name, bm, 40), key))
    base = K.rounded_box('base', (0.38, 0.38, 0.035), (0, 0, 0.0175), 0.012, d)
    parts.append((base, 'rubber'))
    # The cone's foot flares into the base, then the straight taper.
    lathe('body', [(R0 + 0.022, 0.035), (R0 + 0.006, 0.05), (radius(0.06), 0.06), (radius(H - 0.012), H - 0.012), (R1 * 0.7, H)], 'orange', cap_bottom=False)
    if d == 0:
        for z0, z1 in ((0.30, 0.43), (0.50, 0.58)):
            lathe('sleeve', [(radius(z0) + 0.002, z0), (radius(z1) + 0.002, z1)], 'white', cap_top=False, cap_bottom=False)
    if mats:
        for ob, key in parts: K.paint([ob], mats[key])
    return K.join([o for o, _ in parts], 'cone')

def main(outdir):
    K.reset()
    mats = {
        'orange': K.flat_material('cone_orange', (0.80, 0.10, 0.008, 1), 0.48, 0.0, 0.12),
        'white': K.flat_material('cone_sleeve', (0.78, 0.78, 0.74, 1), 0.30, 0.0, 0.05),
        'rubber': K.flat_material('cone_rubber', (0.018, 0.018, 0.018, 1), 0.85, 0.0, 0.10),
    }
    K.bake_levels('cone', lambda d, src: build(d, mats if src else None), outdir, (512, 256, 128))

if __name__ == '__main__':
    main(sys.argv[1])
