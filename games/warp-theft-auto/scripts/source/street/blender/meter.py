"""US double-head parking meter on a pole (after a CC0 photo of a pair of
mechanical meters on Commons). Three detail levels from one recipe.
python3 meter.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import hydrant as H

SEGS = [24, 12, 8]
YOKE_Z = 0.95          # top of the pole / yoke
HEAD_X = 0.125
HEAD_SCALE = 1.3         # heads left and right of the pole

def head(x, d, mats):
    """One meter head facing -Y (the kerb side is +Y). Returns (obj, material key) pairs."""
    s = SEGS[d]
    out = []
    z0 = YOKE_Z + 0.02
    # Lower vault: narrower, rounded at the bottom.
    out.append((K.rounded_box('vault', (0.130, 0.120, 0.20), (x, 0, z0 + 0.10), 0.03, d), 'body'))
    # Upper housing: wider, with an arched top (a half cylinder along Y).
    out.append((K.rounded_box('housing', (0.140, 0.140, 0.15), (x, 0, z0 + 0.255), 0.012, d), 'body'))
    bm = bmesh.new()
    rings = K.lathe_along(bm, [(0.070, -0.07), (0.070, 0.07)], s, (x, 0, z0 + 0.33), (0, 1, 0))
    # Keep the upper half: squash the lower half flat onto the housing top.
    for r in rings:
        for v in r:
            if v.co.z < z0 + 0.33: v.co.z = z0 + 0.33
    out.append((K.obj_from_bmesh('dome', bm, 40), 'body'))
    # Display window on the dome's front, dark glass.
    out.append((K.rounded_box('window', (0.085, 0.012, 0.055), (x, -0.066, z0 + 0.36), 0.006, d), 'glass'))
    # Coin vault door: a round boss on the vault front with a keyhole hub.
    bm = bmesh.new(); K.lathe_along(bm, [(0.058, 0.0), (0.058, 0.012), (0.050, 0.018)], s, (x, -0.058, z0 + 0.09), (0, -1, 0))
    out.append((K.obj_from_bmesh('door', bm, 40), 'body'))
    bm = bmesh.new(); K.lathe_along(bm, [(0.014, 0.016), (0.014, 0.026), (0.010, 0.030)], max(8, s // 2), (x, -0.058, z0 + 0.09), (0, -1, 0))
    out.append((K.obj_from_bmesh('hub', bm, 40), 'dark'))
    # Instruction plate and the red "repair" sticker on the housing front.
    out.append((K.rounded_box('plate', (0.10, 0.004, 0.10), (x, -0.071, z0 + 0.24), 0.002, d, (1, 0, 0)), 'dark'))
    out.append((K.rounded_box('sticker', (0.07, 0.002, 0.045), (x, -0.0735, z0 + 0.225), 0.0, d, (0, 0, 0)), 'red'))
    if d == 0:
        # Coin slot and keypad buttons above the plate.
        out.append((K.rounded_box('slot', (0.03, 0.006, 0.006), (x, -0.072, z0 + 0.305), 0.0015, d, (1, 0, 0)), 'dark'))
        for i in range(3):
            out.append((K.rounded_box('btn', (0.012, 0.006, 0.009), (x + 0.025 + 0.015 * i - 0.015, -0.072, z0 + 0.318), 0.002, d, (1, 0, 0)), 'red' if i == 0 else 'dark'))
    # Scale the head about its foot (the recipe above is in a 1:1.3 sketch scale).
    for ob, _ in out:
        ob.data.transform(Matrix.Translation((x, 0, z0)) @ Matrix.Scale(HEAD_SCALE, 4) @ Matrix.Translation((-x, 0, -z0)))
    return out

def build(d, mats=None):
    s = SEGS[d]
    parts = []
    bm = bmesh.new(); K.lathe_along(bm, [(0.030, 0.0), (0.030, YOKE_Z - 0.03)], s, (0, 0, 0), (0, 0, 1))
    parts.append((K.obj_from_bmesh('pole', bm, 40), 'pole'))
    # Yoke: a rounded bar across under both heads, with a collar on the pole.
    parts.append((K.rounded_box('yoke', (2 * HEAD_X + 0.08, 0.075, 0.05), (0, 0, YOKE_Z - 0.005), 0.015, d), 'pole'))
    bm = bmesh.new(); K.lathe_along(bm, [(0.040, YOKE_Z - 0.08), (0.040, YOKE_Z - 0.03), (0.032, YOKE_Z - 0.02)], s, (0, 0, 0), (0, 0, 1))
    parts.append((K.obj_from_bmesh('collar', bm, 40), 'pole'))
    for x in (-HEAD_X, HEAD_X):
        parts += head(x, d, mats)
    if mats:
        for ob, key in parts:
            ob.data.materials.clear(); ob.data.materials.append(mats[key])
    return K.join([o for o, _ in parts], f'meter_lod{d}')

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    K.reset()
    mats = {
        'body': H.material((0.10, 0.105, 0.11, 1), (0.16, 0.165, 0.17, 1), 'meter_body'),
        'pole': H.material((0.20, 0.21, 0.22, 1), (0.26, 0.27, 0.28, 1), 'meter_pole'),
        'glass': K.flat_material('meter_glass', (0.02, 0.025, 0.03, 1), 0.08),
        'dark': K.flat_material('meter_dark', (0.03, 0.03, 0.032, 1), 0.45, 0.0, 0.1),
        'red': K.flat_material('meter_red', (0.55, 0.02, 0.025, 1), 0.5, 0.0, 0.05),
    }
    hi = build(0, mats); hi.name = 'meter_source'
    sizes = [512, 256, 128]
    for d in range(3):
        lo = build(d)
        K.uv_unwrap(lo, 0.008)
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'meter_lod{d}')
        K.export_glb(lo, os.path.join(outdir, f'meter_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        lo.hide_render = True; lo.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
