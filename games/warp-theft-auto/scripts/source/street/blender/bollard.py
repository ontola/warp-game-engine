"""Amsterdam-style cast-iron bollard ("Amsterdammertje"): tapered post,
domed cap on a collar, three raised St Andrew's crosses. Three detail
levels from one recipe; the crosses are geometry on level 0 only and
reach the coarser levels through the baked normal map.
python3 bollard.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import hydrant as H

SEGS = [40, 20, 10]

def cross(bm, z, d):
    """A raised X on the post's -Y face at height z (two crossed bars, 4 mm proud)."""
    r = 0.064 - 0.0255 * z / 0.85  # post radius at z (taper below)
    for a in (45, -45):
        res = bmesh.ops.create_cube(bm, size=1.0)
        K.transform(bm, res['verts'], Matrix.Translation((0, -r - 0.001, z)) @ Matrix.Rotation(math.radians(a), 4, 'Y') @ Matrix.Diagonal((0.018, 0.012, 0.078, 1)))

def build(d):
    s = SEGS[d]
    objs = []
    # Post: 0.85 m, 0.128 m across at the foot tapering to 0.095 under the collar.
    prof = [(0.064, 0.0), (0.0605, 0.15), (0.050, 0.55), (0.0475, 0.70)]
    bm = bmesh.new(); K.lathe_along(bm, prof, s, (0, 0, 0), (0, 0, 1), cap_bottom=False)
    objs.append(K.obj_from_bmesh('post', bm))
    # Collar: a rounded bead and a ring, then the dome.
    dome = [(0.0475, 0.698), (0.056, 0.705), (0.059, 0.718), (0.057, 0.735), (0.050, 0.742), (0.046, 0.745)]
    dome += [(0.046 * math.cos(t), 0.745 + 0.050 * math.sin(t)) for t in (math.radians(a) for a in (15, 32, 50, 66, 80))] + [(0.0, 0.797)]
    bm = bmesh.new(); K.lathe_along(bm, dome, s, (0, 0, 0), (0, 0, 1))
    objs.append(K.obj_from_bmesh('cap', bm))
    if d == 0:
        bm = bmesh.new()
        for z in (0.36, 0.465, 0.57):
            cross(bm, z, d)
        ob = K.obj_from_bmesh('crosses', bm, 30)
        K.bevel(ob, 0.002, 1, 30)
        objs.append(ob)
    return K.join(objs, f'bollard_lod{d}')

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    K.reset()
    mat = H.material((0.055, 0.011, 0.009, 1), (0.075, 0.016, 0.012, 1), 'bollard_paint')
    hi = build(0); hi.name = 'bollard_source'; hi.data.materials.append(mat)
    sizes = [512, 256, 128]
    for d in range(3):
        lo = build(d)
        K.uv_unwrap(lo, 0.008)
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'bollard_lod{d}')
        K.export_glb(lo, os.path.join(outdir, f'bollard_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        lo.hide_render = True; lo.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
