"""Two-way traffic signal on a post (after CC BY-SA photos of US signals on
Commons): two black three-section 12 in heads back to back on a tapered
steel pole, tunnel visors, louvre-less backplates with a yellow
retroreflective border, a pedestrian push button. The lit lenses are
spawned by the game in front of the dark lens wells (see world.module.luau),
so this model carries unlit lenses only. Three detail levels from one recipe.
python3 signal.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import hydrant as H
import labels as LB

HZ = 3.02                 # middle lens height
STEP = 0.31               # section pitch
FACE = 0.15               # lens plane |y|
SEGS = [32, 16, 8]

def arc_shell(bm, r_out, r_in, open_deg, segs, y0, y1, cx, cz, solid=True):
    """A visor: a tube from y0 to y1 around (cx, cz), open at the bottom by
    open_deg. solid=False makes a single sheet (drawn two-sided)."""
    a0 = math.radians(-90 + open_deg / 2); a1 = math.radians(270 - open_deg / 2)
    def ring(r, y):
        return [bm.verts.new((cx + r * math.cos(a0 + (a1 - a0) * i / segs), y, cz + r * math.sin(a0 + (a1 - a0) * i / segs))) for i in range(segs + 1)]
    o0, o1 = ring(r_out, y0), ring(r_out, y1)
    sgn = 1 if y1 > y0 else -1
    def strip(a, b, flip):
        for i in range(segs):
            q = (a[i], a[i + 1], b[i + 1], b[i])
            bm.faces.new(q[::-1] if flip else q)
    strip(o0, o1, sgn > 0)            # outward-facing
    if not solid: return
    i0, i1 = ring(r_in, y0), ring(r_in, y1)
    strip(i0, i1, sgn < 0)
    strip(o1, i1, sgn < 0)          # front lip
    for i in (0, segs):             # cut ends
        bm.faces.new((o0[i], o1[i], i1[i], i0[i]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])

def build(d, mats=None, source=False):
    s = SEGS[d]
    parts = []
    def add(ob, key): parts.append((ob, key))
    rb = lambda name, size, at, r, key, segs=(3, 2, 0): add(K.rounded_box(name, size, at, r, d, segs), key)
    # Pole: cast base, tapered shaft, cap.
    bm = bmesh.new()
    K.lathe_along(bm, [(0.14, 0.0), (0.14, 0.03), (0.10, 0.05), (0.085, 0.12), (0.075, 0.30), (0.065, 4.02), (0.07, 4.04), (0.04, 4.09), (0.0, 4.10)], s, (0, 0, 0), (0, 0, 1))
    add(K.obj_from_bmesh('pole', bm, 40), 'pole')
    if d == 0:
        for i in range(4):
            a = math.pi / 4 + i * math.pi / 2
            b = bmesh.new(); K.lathe_along(b, [(0.016, 0.0), (0.016, 0.022), (0.012, 0.026)], 6, (0.115 * math.cos(a), 0.115 * math.sin(a), 0.03), (0, 0, 1))
            add(K.obj_from_bmesh('anchor_nut', b, 40), 'pole')
    # Mounting arms top and bottom into the heads.
    for z in (HZ + 1.5 * STEP + 0.02, HZ - 1.5 * STEP - 0.02):
        rb('arm', (0.09, 0.22, 0.05), (0, 0, z), 0.01, 'pole', (2, 1, 0))
    for side in (-1, 1):
        y_face = side * FACE
        if d < 2:
            for k in (-1, 0, 1):
                z = HZ + k * STEP
                rb('section', (0.34, 0.145, STEP - 0.012), (0, side * 0.0725, z), 0.02, 'head')
                if d == 0:
                    rb('door', (0.33, 0.012, STEP - 0.02), (0, side * (FACE - 0.006), z), 0.012, 'head', (2, 1, 0))
                b = bmesh.new()
                K.lathe_along(b, [(0.128, 0.0), (0.128, 0.003), (0.0, 0.008)], s, (0, y_face, z), (0, side, 0))
                add(K.obj_from_bmesh('lens', b, 40), ('red', 'amber', 'green')[1 - k])
                b = bmesh.new()
                arc_shell(b, 0.152, 0.145, 110, max(6, s // 2), y_face, y_face + side * (0.23 if d == 0 else 0.20), 0, z, solid=(d == 0))
                b.normal_update()
                add(K.obj_from_bmesh('visor', b, 50), 'head')
        else:
            rb('housing', (0.34, FACE, 3 * STEP - 0.01), (0, side * FACE / 2, HZ), 0.0, 'head', (0, 0, 0))
            for k in (-1, 0, 1):
                b = bmesh.new()
                arc_shell(b, 0.15, 0.15, 120, 4, y_face, y_face + side * 0.18, 0, HZ + k * STEP, solid=False)
                b.normal_update()
                add(K.obj_from_bmesh('visor', b, 60), 'head')
        # Backplate: a frame around the head, yellow border at its rim.
        yb = side * (FACE - 0.03)
        W, Hh, t = 0.60, 3 * STEP + 0.24, 0.008
        if d < 2:
            rb('bp_top', (W, t, 0.12), (0, yb, HZ + Hh / 2 - 0.06), 0.002, 'backplate', (1, 0, 0))
            rb('bp_bot', (W, t, 0.12), (0, yb, HZ - Hh / 2 + 0.06), 0.002, 'backplate', (1, 0, 0))
            rb('bp_l', (0.13, t, Hh - 0.24), (-W / 2 + 0.065, yb, HZ), 0.002, 'backplate', (1, 0, 0))
            rb('bp_r', (0.13, t, Hh - 0.24), (W / 2 - 0.065, yb, HZ), 0.002, 'backplate', (1, 0, 0))
        else:
            rb('bp', (W, t, Hh), (0, side * (FACE - 0.03 + 0.006), HZ), 0.0, 'backplate', (0, 0, 0))
    # Pedestrian push button facing -Y, with its instruction plate.
    if d < 2:
        rb('button_box', (0.10, 0.07, 0.15), (0, -0.095, 1.05), 0.012, 'button')
        b = bmesh.new(); K.lathe_along(b, [(0.025, 0.0), (0.025, 0.008), (0.018, 0.014)], max(8, s // 2), (0, -0.13, 1.03), (0, -1, 0))
        add(K.obj_from_bmesh('button', b, 40), 'steel')
        rb('ped_plate', (0.23, 0.006, 0.3), (0, -0.075, 1.32), 0.004, 'button', (1, 0, 0))
    else:
        rb('button_box', (0.10, 0.07, 0.15), (0, -0.095, 1.05), 0.0, 'button', (0, 0, 0))
        rb('ped_plate', (0.23, 0.006, 0.3), (0, -0.075, 1.32), 0.0, 'button', (0, 0, 0))
    if source:
        y = -0.0782
        add(K.quad('ped', [(-0.11, y, 1.175), (0.11, y, 1.175), (0.11, y, 1.465), (-0.11, y, 1.465)]), 'ped')
        # Yellow retroreflective borders, front of each backplate.
        for side in (-1, 1):
            yb = side * (FACE - 0.03) - side * 0.0052
            x0, x1, z0, z1, bw = -0.30, 0.30, HZ - (3 * STEP + 0.24) / 2, HZ + (3 * STEP + 0.24) / 2, 0.05
            for (a, b_, c, e) in [(x0, x1, z1 - bw, z1), (x0, x1, z0, z0 + bw), (x0, x0 + bw, z0, z1), (x1 - bw, x1, z0, z1)]:
                pts = [(a, yb, c), (b_, yb, c), (b_, yb, e), (a, yb, e)]
                if side > 0: pts = pts[::-1]
                add(K.quad('border', pts), 'yellow')
    if mats:
        for ob, key in parts:
            ob.data.materials.clear(); ob.data.materials.append(mats[key])
    return K.join([o for o, _ in parts], f'signal_lod{d}')

def ped_plate(path):
    """R10-3-style plate: PUSH BUTTON FOR WALK SIGNAL with an arrow."""
    from PIL import Image, ImageDraw
    img = Image.new('RGB', (440, 580), (232, 232, 228))
    dr = ImageDraw.Draw(img)
    dr.rectangle([10, 10, 429, 569], outline=(20, 20, 20), width=8)
    for i, (txt, y0, y1) in enumerate([('PUSH', 40, 120), ('BUTTON', 130, 200), ('FOR', 220, 280), ('WALK', 290, 370), ('SIGNAL', 380, 440)]):
        LB.fit_text(dr, (50, y0, 390, y1), txt, LB.SANS_C, (20, 20, 20))
    dr.polygon([(120, 500), (300, 500), (300, 470), (360, 515), (300, 560), (300, 530), (120, 530)], fill=(20, 20, 20))
    LB.wear(img, 21, 0.8, 0.1).save(path)

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    tmp = os.path.join(outdir, 'src'); os.makedirs(tmp, exist_ok=True)
    ped_plate(f'{tmp}/ped.png')
    K.reset()
    mats = {
        'pole': H.material((0.035, 0.042, 0.044, 1), (0.05, 0.058, 0.06, 1), 'signal_pole'),
        'head': H.material((0.010, 0.010, 0.011, 1), (0.016, 0.016, 0.017, 1), 'signal_head'),
        'backplate': K.flat_material('signal_backplate', (0.012, 0.012, 0.013, 1), 0.55, 0.0, 0.08),
        'yellow': K.flat_material('signal_yellow', (0.80, 0.62, 0.02, 1), 0.4, 0.0, 0.15),
        'red': K.flat_material('signal_red', (0.10, 0.006, 0.006, 1), 0.08),
        'amber': K.flat_material('signal_amber', (0.12, 0.05, 0.004, 1), 0.08),
        'green': K.flat_material('signal_green', (0.004, 0.06, 0.045, 1), 0.08),
        'button': H.material((0.30, 0.24, 0.02, 1), (0.36, 0.29, 0.03, 1), 'signal_button'),
        'steel': K.flat_material('signal_steel', (0.40, 0.40, 0.39, 1), 0.35, 0.9, 0.2),
        'ped': K.image_material('signal_ped', f'{tmp}/ped.png', 0.4),
    }
    hi = build(0, mats, source=True); hi.name = 'signal_source'
    sizes = [1024, 512, 256]
    for d in range(3):
        lo = build(d)
        K.uv_unwrap(lo, 0.006)
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'signal_lod{d}')
        K.export_glb(lo, os.path.join(outdir, f'signal_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        lo.hide_render = True; lo.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
