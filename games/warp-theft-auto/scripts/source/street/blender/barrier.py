"""Roadworks sawhorse: a 1.2 m plank in red and white diagonal stripes on
two folding steel A-frames. The stripes are an image on the plank in the bake source;
every level carries them in its texture. python3 barrier.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
from PIL import Image, ImageDraw
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K

L, PH, PZ = 1.20, 0.20, 0.92   # plank length, height, centre height

def stripes(path):
    w, h = 1200, 200
    im = Image.new('RGB', (w, h), (232, 232, 226)); dr = ImageDraw.Draw(im)
    step = 200
    for x in range(-h, w + h, step):
        dr.polygon([(x, h), (x + h, 0), (x + h + step / 2, 0), (x + step / 2, h)], fill=(196, 22, 20))
    dr.rectangle([0, 0, w - 1, h - 1], outline=(196, 22, 20), width=6)
    im.save(path)

def build(d, mats, label):
    plank = K.rounded_box('plank', (L, 0.03, PH), (0, 0, PZ), 0.006, d, (2, 1, 0))
    K.planar_uv(plank, (-L / 2, 0, PZ - PH / 2), (1, 0, 0), (0, 0, 1), (L, PH))
    steel = []
    for sx in (-1, 1):
        x = sx * 0.48
        for sy in (-1, 1):
            steel.append(K.tube('leg', [(x, sy * 0.32, 0.0), (x, sy * 0.02, PZ + 0.06)], 0.016, d))
        steel.append(K.tube('spreader', [(x, -0.24, 0.24), (x, 0.24, 0.24)], 0.008, d))
        steel.append(K.box_mesh('bracket', (0.06, 0.07, 0.10), (x, 0, PZ)))
        if d < 2:
            for sy in (-1, 1):
                steel.append(K.box_mesh('foot', (0.05, 0.08, 0.012), (x, sy * 0.32, 0.006)))
    if mats:
        K.paint([plank], mats['plank']); K.paint(steel, mats['steel'])
    return K.join([plank] + steel, 'barrier')

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    K.reset()
    label = os.path.join(outdir, 'barrier_stripes.png'); stripes(label)
    mats = {
        'plank': K.image_material('barrier_plank', label, 0.42),
        'steel': K.flat_material('barrier_steel', (0.38, 0.38, 0.36, 1), 0.45, 1.0, 0.1),
    }
    K.bake_levels('barrier', lambda d, src: build(d, mats if src else None, label), outdir, (1024, 512, 256))
    os.remove(label)

if __name__ == '__main__':
    main(sys.argv[1])
