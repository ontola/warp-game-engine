"""Slatted wooden produce crate, 60 x 40 x 30 cm: three slats a side, solid end
boards, corner posts. `crate` is empty; `crate-oranges` and
`crate-apples` are heaped with fruit (spheres on level 0 and 1, a lumpy
cap on level 2). python3 crate.py OUTDIR"""
import math, os, random, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import bench as B

W, D, H = 0.60, 0.40, 0.30

def crate(d):
    obs = []
    box = lambda size, at: obs.append(K.box_mesh('slat', size, at))
    for sy in (-1, 1):
        for i in range(3 if d < 2 else 1):
            if d < 2:
                box((W, 0.012, 0.075), (0, sy * (D / 2 - 0.006), 0.045 + i * 0.105))
            else:
                box((W, 0.012, H - 0.01), (0, sy * (D / 2 - 0.006), H / 2))
    for sx in (-1, 1):
        box((0.018, D - 0.024, H - 0.02), (sx * (W / 2 - 0.009), 0, H / 2))
        if d < 2:
            for sy in (-1, 1):
                box((0.03, 0.03, H), (sx * (W / 2 - 0.03), sy * (D / 2 - 0.027), H / 2))
    for i in range(4 if d < 2 else 1):
        if d < 2: box((W - 0.04, 0.07, 0.01), (0, -0.15 + i * 0.1, 0.012))
        else: box((W - 0.04, D - 0.03, 0.01), (0, 0, 0.012))
    return obs

def fruit(d, kind, seed=7):
    rnd = random.Random(seed)
    obs = []
    r = 0.040 if kind == 'oranges' else 0.038
    if d == 2:
        bm = bmesh.new(); res = bmesh.ops.create_grid(bm, x_segments=6, y_segments=4, size=0.5)
        for v in res['verts']:
            v.co = Vector((v.co.x * (W - 0.05), v.co.y * (D - 0.05), H - 0.005 + 0.02 * (1 - abs(v.co.x) * 2) + 0.01))
        return [K.obj_from_bmesh('cap', bm, 60)]
    n = (7, 5)
    for layer in range(2):
        for i in range(n[0] - layer):
            for j in range(n[1] - layer):
                x = -W / 2 + 0.07 + (i + 0.5 * layer) * 0.078 + rnd.uniform(-0.006, 0.006)
                y = -D / 2 + 0.06 + (j + 0.5 * layer) * 0.07 + rnd.uniform(-0.006, 0.006)
                z = H - 0.05 + layer * 0.045
                bm = bmesh.new()
                bmesh.ops.create_uvsphere(bm, u_segments=[12, 6][d], v_segments=[8, 4][d], radius=r * rnd.uniform(0.92, 1.05))
                for v in bm.verts: v.co = Vector((v.co.x + x, v.co.y + y, v.co.z * 0.94 + z))
                obs.append(K.obj_from_bmesh('fruit', bm, 80))
    return obs

def build(d, mats, kind):
    wood = crate(d)
    produce = fruit(d, kind) if kind else []
    if mats:
        K.paint(wood, mats['wood'])
        if kind: K.paint(produce, mats[kind])
    return K.join(wood + produce, 'crate')

def main(outdir):
    for kind in (None, 'oranges', 'apples'):
        K.reset()
        mats = {
            'wood': B.wood_material(),
            'oranges': K.flat_material('crate_oranges', (0.75, 0.22, 0.01, 1), 0.45, 0.0, 0.15),
            'apples': K.flat_material('crate_apples', (0.42, 0.025, 0.02, 1), 0.38, 0.0, 0.12),
        }
        name = 'crate' + (f'-{kind}' if kind else '')
        K.bake_levels(name, lambda d, src: build(d, mats if src else None, kind), outdir, (512, 256, 128))

if __name__ == '__main__':
    main(sys.argv[1])
