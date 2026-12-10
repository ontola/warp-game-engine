"""Free-paper news box (after a CC BY-SA photo of a row of New York City
vending boxes on Commons): painted steel body on a plinth, a drop-down
door with a window showing today's front page, a printed masthead card.
Printed graphics are label quads in the bake source only, so every level
carries them in its texture. Three detail levels from one recipe.
python3 newsbox.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import hydrant as H
import labels as LB

W = 0.44            # body width (x)
FRONT = -0.19       # body front (the door and panels sit proud of it)
PANEL = -0.21       # front of the door, header and lower panel
WIN = (-0.165, 0.165, 0.51, 0.885)   # window opening x0, x1, z0, z1
PAPER_Y = -0.1935

def build(d, mats=None, source=False):
    parts = []
    def add(ob, key): parts.append((ob, key))
    rb = lambda name, size, at, r, key, segs=(3, 2, 1): add(K.rounded_box(name, size, at, r, d, segs), key)
    rb('plinth', (W + 0.03, 0.43, 0.035), (0, 0.005, 0.0175), 0.008, 'paint')
    rb('body', (W, 0.39, 0.90), (0, 0.005, 0.485), 0.012, 'paint')
    rb('header', (W + 0.02, 0.42, 0.09), (0, 0.0, 0.98), 0.03, 'paint', (4, 2, 1))
    # Lower panel: the masthead card's frame.
    rb('lower', (0.41, 0.015, 0.335), (0, -0.1975, 0.2175), 0.005, 'paint', (2, 1, 0))
    rb('band', (0.43, 0.02, 0.05), (0, (PANEL + FRONT) / 2, 0.425), 0.006, 'paint', (2, 1, 0))
    x0, x1, z0, z1 = WIN
    if d < 2:
        # Door frame around the window (opens down on its bottom hinge).
        t = 0.02; yc = (PANEL + FRONT) / 2
        rb('rail_top', (0.41, t, 0.93 - z1), (0, yc, (z1 + 0.93) / 2), 0.004, 'paint', (2, 1, 0))
        rb('rail_bot', (0.41, t, z0 - 0.465), (0, yc, (z0 + 0.465) / 2), 0.004, 'paint', (2, 1, 0))
        rb('rail_l', (x0 + 0.205, t, z1 - z0), ((x0 - 0.205) / 2, yc, (z0 + z1) / 2), 0.003, 'paint', (2, 1, 0))
        rb('rail_r', (0.205 - x1, t, z1 - z0), ((x1 + 0.205) / 2, yc, (z0 + z1) / 2), 0.003, 'paint', (2, 1, 0))
        # The paper behind the window (in the source 1 mm proud, like a label:
        # a hit exactly on the low-poly face is missed by the bake rays).
        py = PAPER_Y - (0.001 if source else 0.0)
        add(K.quad('paper', [(x0 - 0.005, py, z0 - 0.005), (x1 + 0.005, py, z0 - 0.005), (x1 + 0.005, py, z1 + 0.005), (x0 - 0.005, py, z1 + 0.005)]), 'paper')
        # Pull handle on the right rail.
        add(K.tube('handle', [(0.185, PANEL + 0.002, 0.62), (0.185, PANEL - 0.018, 0.635), (0.185, PANEL - 0.018, 0.735), (0.185, PANEL + 0.002, 0.75)], 0.0065, d), 'steel')
    else:
        rb('door', (0.41, 0.02, 0.465), (0, (PANEL + FRONT) / 2, 0.6975), 0.0, 'paint', (0, 0, 0))
    if d == 0:
        # Hinge barrel along the door's bottom, lock cylinder, rivets.
        add(K.tube('hinge', [(-0.19, PANEL - 0.004, 0.467), (0.19, PANEL - 0.004, 0.467)], 0.007, d), 'steel')
        bm = bmesh.new(); K.lathe_along(bm, [(0.011, 0.0), (0.011, 0.008), (0.008, 0.011)], 16, (0.185, PANEL, 0.86), (0, -1, 0))
        add(K.obj_from_bmesh('lock', bm, 40), 'steel')
        for x in (-0.19, 0.19):
            for z in (0.07, 0.365):
                bm = bmesh.new(); K.lathe_along(bm, [(0.0055, 0.0), (0.0055, 0.002), (0.004, 0.0035)], 8, (x, FRONT - 0.015, z), (0, -1, 0))
                add(K.obj_from_bmesh('rivet', bm, 40), 'steel')
    if source:
        L = 0.0012  # labels float just proud of the paint
        def label(name, x0_, x1_, z0_, z1_, y, key):
            add(K.quad(name, [(x0_, y - L, z0_), (x1_, y - L, z0_), (x1_, y - L, z1_), (x0_, y - L, z1_)]), key)
        label('mast', -0.18, 0.18, 0.085, 0.355, -0.205, 'mast')
        label('url', -0.19, 0.19, 0.408, 0.442, PANEL, 'url')
        label('free', -0.10, 0.10, 0.957, 1.0, PANEL, 'free')
        # A sticker on the side, slapped on crooked.
        bm = bmesh.new()
        add(K.quad('sticker', [(W / 2 + L, -0.05, 0.62), (W / 2 + L, 0.04, 0.64), (W / 2 + L, 0.035, 0.73), (W / 2 + L, -0.055, 0.71)]), 'sticker')
    if mats:
        for ob, key in parts:
            ob.data.materials.clear(); ob.data.materials.append(mats[key])
    return K.join([o for o, _ in parts], f'newsbox_lod{d}')

def glass(d, mat):
    x0, x1, z0, z1 = WIN
    y = PANEL + 0.006
    ob = K.quad(f'newsbox_glass{d}', [(x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1)])
    ob.data.materials.append(mat)
    return ob

def front(c, n):
    return n.y < -0.9 and (c.y < -0.195 or abs(c.y - PAPER_Y) < 0.002)

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    tmp = os.path.join(outdir, 'src'); os.makedirs(tmp, exist_ok=True)
    LB.newspaper(f'{tmp}/paper.png', 7, title='The Courier')
    LB.masthead(f'{tmp}/mast.png', 'MERIDIAN COURIER', 'meridiancourier.com', (238, 206, 40), (20, 20, 20), 2)
    LB.strip(f'{tmp}/url.png', 'www.meridiancourier.com', (20, 20, 20), (238, 206, 40), 3)
    LB.strip(f'{tmp}/free.png', 'FREE', (30, 26, 14), (240, 214, 60), 5, (400, 120), LB.SANS)
    LB.sticker(f'{tmp}/sticker.png', 'VOTE', (235, 235, 230), (170, 20, 30), 9)
    K.reset()
    mats = {
        'paint': H.material((0.010, 0.17, 0.045, 1), (0.016, 0.23, 0.065, 1), 'newsbox_paint'),
        'steel': K.flat_material('newsbox_steel', (0.30, 0.30, 0.29, 1), 0.35, 0.9, 0.15),
        'dark': K.flat_material('newsbox_dark', (0.012, 0.012, 0.012, 1), 0.7),
        'paper': K.image_material('newsbox_paper', f'{tmp}/paper.png', 0.85),
        'mast': K.image_material('newsbox_mast', f'{tmp}/mast.png', 0.45, 0.0, 0.3),
        'url': K.image_material('newsbox_url', f'{tmp}/url.png', 0.4),
        'free': K.image_material('newsbox_free', f'{tmp}/free.png', 0.4),
        'sticker': K.image_material('newsbox_sticker', f'{tmp}/sticker.png', 0.5),
    }
    gmat = K.glass_material('newsbox_glass', (0.85, 0.9, 0.9, 1), 0.10)
    hi = build(0, mats, source=True); hi.name = 'newsbox_source'
    sizes = [1024, 512, 256]
    for d in range(3):
        lo = build(d)
        K.uv_hero(lo, front, 0.5, (-0.235, 0, 0), (1, 0, 0), (0, 0, 1), (0.47, 1.03))
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'newsbox_lod{d}')
        extra = [glass(d, gmat)] if d < 2 else []
        K.export_with(lo, extra, os.path.join(outdir, f'newsbox_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        for o in [lo] + extra: o.hide_render = True; o.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
