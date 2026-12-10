"""Glass bus shelter (after CC0 photos of steel-and-glass shelters on
Commons): three charcoal steel posts along the back, tapered roof beams
cantilevered over the kerb, a flat roof in a fascia that carries the stop
name, framed glass back and one end panel, a steel slat bench. 4.95 m
long along X, open towards the road (-Y). Glass is a see-through glTF
material on every level. Three detail levels from one recipe.
python3 shelter.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import hydrant as H
import labels as LB

L = 4.95
BACK = 0.45            # post centre line
FRONT = -0.95          # fascia front
POSTS = (-2.15, 0.0, 2.15)
TOP = 2.48             # post top / beam underside
ROOF = (2.585, 2.60)   # roof sheet
FASCIA = (2.47, 2.63)
GLASS_Z = (0.17, 2.27)

def beam(bm, x, w, y0, y1, z0, h0, h1):
    """A roof beam from the back (y0, height h0) to the tip (y1, height h1),
    top flat at z0 + h0."""
    top = z0 + h0
    pts = [(y0, top - h0), (y1, top - h1), (y1, top), (y0, top)]
    a = [bm.verts.new((x - w / 2, y, z)) for y, z in pts]
    b = [bm.verts.new((x + w / 2, y, z)) for y, z in pts]
    bm.faces.new(a[::-1]); bm.faces.new(b)
    for i in range(4):
        j = (i + 1) % 4
        bm.faces.new((a[i], a[j], b[j], b[i]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])

def build(d, mats=None, source=False):
    parts = []
    def add(ob, key): parts.append((ob, key))
    rb = lambda name, size, at, r, key, segs=(2, 1, 0): add(K.rounded_box(name, size, at, r, d, segs), key)
    for x in POSTS:
        b = bmesh.new(); K.lathe_along(b, [(0.055, 0.0), (0.055, TOP)], (24, 12, 8)[d], (x, BACK, 0), (0, 0, 1))
        add(K.obj_from_bmesh('post', b, 40), 'frame')
        if d < 2:
            rb('base', (0.22, 0.22, 0.015), (x, BACK, 0.0075), 0.004, 'frame', (1, 0, 0))
        if d == 0:
            for sx in (-1, 1):
                for sy in (-1, 1):
                    b = bmesh.new(); K.lathe_along(b, [(0.012, 0.0), (0.012, 0.012), (0.009, 0.015)], 6, (x + sx * 0.08, BACK + sy * 0.08, 0.015), (0, 0, 1))
                    add(K.obj_from_bmesh('anchor', b, 40), 'frame')
        bm = bmesh.new()
        if d < 2: beam(bm, x, 0.08, BACK + 0.12, FRONT + 0.04, TOP, ROOF[0] - TOP, 0.05)
        else: beam(bm, x, 0.08, BACK + 0.12, FRONT + 0.04, TOP, ROOF[0] - TOP, ROOF[0] - TOP)
        add(K.obj_from_bmesh('beam', bm, 30), 'frame')
    # Roof: fascia ring and the sheet inside it.
    fz = (FASCIA[0] + FASCIA[1]) / 2; fh = FASCIA[1] - FASCIA[0]
    yb = BACK + 0.17
    if d < 2:
        rb('fascia_f', (L, 0.04, fh), (0, FRONT + 0.02, fz), 0.006, 'frame')
        rb('fascia_b', (L, 0.04, fh), (0, yb - 0.02, fz), 0.006, 'frame')
        for sx in (-1, 1):
            rb('fascia_s', (0.04, yb - FRONT - 0.08, fh), (sx * (L / 2 - 0.02), (yb + FRONT) / 2, fz), 0.006, 'frame')
        rb('roof', (L - 0.08, yb - FRONT - 0.08, ROOF[1] - ROOF[0]), (0, (yb + FRONT) / 2, (ROOF[0] + ROOF[1]) / 2), 0.0, 'roof', (0, 0, 0))
    else:
        # One slab, its top at the roof sheet so the bake finds the sheet.
        rb('roof', (L, yb - FRONT, ROOF[1] - FASCIA[0]), (0, (yb + FRONT) / 2, (ROOF[1] + FASCIA[0]) / 2), 0.0, 'frame', (0, 0, 0))
    # Glazing rails between the posts, and the end panel's frame.
    for z in (GLASS_Z[0] - 0.025, GLASS_Z[1] + 0.025):
        rb('rail', (L - 0.6, 0.06, 0.05), (0, BACK, z), 0.006, 'frame', (1, 0, 0))
        rb('end_rail', (0.06, BACK - (FRONT + 0.75), 0.05), (POSTS[0] - 0.08, (BACK + FRONT + 0.75) / 2, z), 0.006, 'frame', (1, 0, 0))
    rb('end_post', (0.06, 0.06, TOP), (POSTS[0] - 0.08, FRONT + 0.75, TOP / 2), 0.006, 'frame', (1, 0, 0))
    # Manifestation: two white bands across the glass at eye height, so
    # people see the panes (drawn as thin strips on both faces).
    if d < 2:
        for z in (1.04, 1.10):
            rb('frit', (L - 0.42, 0.024, 0.018), (0, BACK, z), 0.0, 'frit', (0, 0, 0))
            rb('frit_end', (0.024, BACK - (FRONT + 0.8), 0.018), (POSTS[0] - 0.08, (BACK + FRONT + 0.8) / 2, z), 0.0, 'frit', (0, 0, 0))
    # Bench: four steel slats on two cantilever legs.
    bx0, bx1 = -1.25, 1.15
    seat_z = 0.46
    for i in range(4 if d < 2 else 1):
        if d < 2:
            y = BACK - 0.08 - 0.095 * i
            rb('slat', (bx1 - bx0, 0.075, 0.03), ((bx0 + bx1) / 2, y, seat_z), 0.006, 'bench', (2, 1, 0))
        else:
            rb('seat', (bx1 - bx0, 0.36, 0.03), ((bx0 + bx1) / 2, BACK - 0.22, seat_z), 0.0, 'bench', (0, 0, 0))
    for x in (bx0 + 0.3, bx1 - 0.3):
        rb('leg', (0.06, 0.06, seat_z - 0.03), (x, BACK - 0.12, (seat_z - 0.03) / 2), 0.006, 'frame')
        rb('arm', (0.05, 0.38, 0.035), (x, BACK - 0.21, seat_z - 0.03), 0.006, 'frame')
        if d < 2: rb('foot', (0.16, 0.16, 0.012), (x, BACK - 0.12, 0.006), 0.003, 'frame', (1, 0, 0))
        rb('upright', (0.05, 0.035, 0.42), (x, BACK - 0.045, seat_z + 0.19), 0.006, 'frame')
    for z in ((0.66, 0.77) if d < 2 else (0.715,)):
        rb('back_slat', (bx1 - bx0, 0.025, 0.075 if d < 2 else 0.18), ((bx0 + bx1) / 2, BACK - 0.075, z), 0.006, 'bench', (2, 1, 0))
    if source:
        # Stop name on the fascia, and a route plate.
        y = FRONT - 0.0012
        add(K.quad('name', [(-L / 2 + 0.06, y, FASCIA[0] + 0.02), (L / 2 - 0.06, y, FASCIA[0] + 0.02), (L / 2 - 0.06, y, FASCIA[1] - 0.02), (-L / 2 + 0.06, y, FASCIA[1] - 0.02)]), 'name')
    if mats:
        for ob, key in parts:
            ob.data.materials.clear(); ob.data.materials.append(mats[key])
    return K.join([o for o, _ in parts], f'shelter_lod{d}')

def glass(d, mat):
    z0, z1 = GLASS_Z
    obs = []
    xs = [(POSTS[0] + 0.06, POSTS[1] - 0.06), (POSTS[1] + 0.06, POSTS[2] - 0.06)]
    for x0, x1 in xs:
        obs.append(K.quad(f'glass{d}', [(x0, BACK, z0), (x1, BACK, z0), (x1, BACK, z1), (x0, BACK, z1)]))
    x = POSTS[0] - 0.08; y0, y1 = BACK - 0.05, FRONT + 0.78
    obs.append(K.quad(f'glass_end{d}', [(x, y0, z0), (x, y1, z0), (x, y1, z1), (x, y0, z1)]))
    for o in obs: o.data.materials.append(mat)
    return obs

def name_strip(path):
    from PIL import Image, ImageDraw
    w, h = 4096, 128
    img = Image.new('RGB', (w, h), (22, 23, 25))
    dr = ImageDraw.Draw(img)
    # Bus roundel, the stop name, route numbers.
    dr.ellipse([30, 14, 130, 114], fill=(230, 180, 20))
    LB.fit_text(dr, (45, 40, 115, 88), 'BUS', LB.SANS, (22, 23, 25))
    LB.fit_text(dr, (170, 22, 1900, 106), 'EXCHANGE AVENUE', LB.SANS, (236, 236, 230), anchor='lm')
    x = w - 60
    for r in ('36', '22', '14'):
        dr.rounded_rectangle([x - 150, 20, x, 108], 14, fill=(230, 180, 20))
        LB.fit_text(dr, (x - 140, 28, x - 10, 100), r, LB.SANS, (22, 23, 25))
        x -= 175
    LB.wear(img, 31, 0.3, 0.0).save(path)

def front(c, n):
    return n.y < -0.9 and c.y < FRONT + 0.002 and c.z > FASCIA[0] - 0.01

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    tmp = os.path.join(outdir, 'src'); os.makedirs(tmp, exist_ok=True)
    name_strip(f'{tmp}/name.png')
    K.reset()
    mats = {
        'frame': H.material((0.018, 0.019, 0.020, 1), (0.026, 0.027, 0.029, 1), 'shelter_frame'),
        'roof': K.flat_material('shelter_roof', (0.30, 0.31, 0.32, 1), 0.5, 0.6, 0.2),
        'frit': K.flat_material('shelter_frit', (0.80, 0.82, 0.82, 1), 0.6, 0.0, 0.05),
        'bench': K.flat_material('shelter_bench', (0.55, 0.55, 0.54, 1), 0.32, 1.0, 0.12),
        'name': K.image_material('shelter_name', f'{tmp}/name.png', 0.4),
    }
    gmat = K.glass_material('shelter_glass', (0.80, 0.88, 0.88, 1), 0.2)
    hi = build(0, mats, source=True); hi.name = 'shelter_source'
    sizes = [2048, 1024, 512]
    for d in range(3):
        lo = build(d)
        K.uv_hero(lo, front, 0.08, (-L / 2, 0, FASCIA[0]), (1, 0, 0), (0, 0, 1), (L, FASCIA[1] - FASCIA[0]), rows=True)
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'shelter_lod{d}')
        extra = glass(d, gmat)
        K.export_with(lo, extra, os.path.join(outdir, f'shelter_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        for o in [lo] + extra: o.hide_render = True; o.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
