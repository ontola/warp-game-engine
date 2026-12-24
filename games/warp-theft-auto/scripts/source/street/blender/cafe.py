"""Bistro furniture for café terraces: a round 60 cm marble-topped table
on a cast pedestal, and a bent steel chair with a woven rattan seat and
back. python3 cafe.py OUTDIR -> cafe-table_lod*, cafe-chair_lod*"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K

def table(d, mats):
    s = [40, 20, 12][d]
    top, iron = [], []
    bm = bmesh.new(); K.lathe_along(bm, [(0.0, 0.725), (0.30, 0.725), (0.30, 0.75), (0.0, 0.75)], s, (0, 0, 0), (0, 0, 1))
    top.append(K.obj_from_bmesh('top', bm, 40))
    bm = bmesh.new(); K.lathe_along(bm, [(0.302, 0.72), (0.306, 0.722), (0.306, 0.752), (0.302, 0.755)], s, (0, 0, 0), (0, 0, 1), cap_top=False, cap_bottom=False)
    iron.append(K.obj_from_bmesh('band', bm, 40))
    bm = bmesh.new(); K.lathe_along(bm, [(0.0, 0.0), (0.21, 0.0), (0.21, 0.015), (0.06, 0.05), (0.028, 0.10), (0.024, 0.70), (0.08, 0.725)], max(8, s // 2), (0, 0, 0), (0, 0, 1))
    iron.append(K.obj_from_bmesh('pedestal', bm, 40))
    if mats: K.paint(top, mats['marble']); K.paint(iron, mats['iron'])
    return K.join(top + iron, 'cafe-table')

def chair(d, mats):
    iron, weave = [], []
    r = 0.011
    # Front legs straight, back legs rising into the back frame.
    for sx in (-1, 1):
        iron.append(K.tube('front', [(sx * 0.19, -0.19, 0.0), (sx * 0.19, -0.19, 0.45)], r, d))
        iron.append(K.tube('back', [(sx * 0.18, 0.22, 0.0), (sx * 0.18, 0.17, 0.45), (sx * 0.17, 0.21, 0.70), (sx * 0.15, 0.24, 0.86)], r, d))
    iron.append(K.tube('rim', [(-0.19, -0.19, 0.45), (0.19, -0.19, 0.45), (0.18, 0.17, 0.45), (-0.18, 0.17, 0.45)], r, d, cyclic=True))
    iron.append(K.tube('crest', [(-0.15, 0.24, 0.86), (0.0, 0.27, 0.875), (0.15, 0.24, 0.86)], r, d))
    if d < 2:
        for sx in (-1, 1):
            iron.append(K.tube('stretcher', [(sx * 0.19, -0.19, 0.16), (sx * 0.18, 0.21, 0.16)], r * 0.7, d))
    weave.append(K.rounded_box('seat', (0.38, 0.36, 0.025), (0, -0.01, 0.46), 0.008, d))
    back = K.rounded_box('backrest', (0.31, 0.02, 0.17), (0, 0.235, 0.76), 0.006, d)
    back.rotation_euler = (math.radians(-10), 0, 0)
    weave.append(back)
    if mats: K.paint(iron, mats['iron']); K.paint(weave, mats['weave'])
    return K.join(iron + weave, 'cafe-chair')

def main(outdir):
    for name, build, sizes in (('cafe-table', table, (512, 256, 128)), ('cafe-chair', chair, (512, 256, 128))):
        K.reset()
        mats = {
            'marble': K.flat_material('cafe_marble', (0.62, 0.60, 0.56, 1), 0.22, 0.0, 0.10),
            'iron': K.flat_material('cafe_iron', (0.02, 0.02, 0.022, 1), 0.45, 0.8, 0.05),
            'weave': K.flat_material('cafe_weave', (0.38, 0.22, 0.09, 1), 0.7, 0.0, 0.25),
        }
        K.bake_levels(name, lambda d, src: build(d, mats if src else None), outdir, sizes)

if __name__ == '__main__':
    main(sys.argv[1])
