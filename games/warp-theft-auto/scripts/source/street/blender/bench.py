"""Park bench: cast-iron ends, hardwood slats. Three detail levels from one recipe.
python3 bench.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K
import hydrant as H

L = 1.80

def box(bm, size, at, rot_x=0.0):
    r = bmesh.ops.create_cube(bm, size=1.0)
    vs = r['verts']
    K.transform(bm, vs, Matrix.Translation(Vector(at)) @ Matrix.Rotation(math.radians(rot_x), 4, 'X') @ Matrix.Diagonal((*size, 1)))

def leg_profile(d):
    """Side frame outline in (y, z): front leg, seat rail, curved back post."""
    pts = [(-0.26, 0.0), (-0.20, 0.0), (-0.17, 0.38), (0.16, 0.40), (0.20, 0.0), (0.26, 0.0)]
    # back post curve
    n = [8, 4, 2][d]
    for i in range(n+1):
        t = i/n
        pts.append((0.22 + 0.10*t*t, 0.42 + 0.46*t))
    pts += [(0.36, 0.90)]
    for i in range(n, -1, -1):
        t = i/n
        pts.append((0.18 + 0.10*t*t - 0.0, 0.47 + 0.43*t))
    pts += [(-0.20, 0.47), (-0.24, 0.44)]
    return pts

def frame(bm, x, d):
    prof = leg_profile(d)
    verts_a = [bm.verts.new((x - 0.017, y, z)) for y, z in prof]
    verts_b = [bm.verts.new((x + 0.017, y, z)) for y, z in prof]
    fa = bm.faces.new(verts_a); fb = bm.faces.new(list(reversed(verts_b)))
    n = len(prof)
    for i in range(n):
        j = (i+1) % n
        bm.faces.new((verts_a[j], verts_a[i], verts_b[i], verts_b[j]))
    bm.normal_update()
    bmesh.ops.triangulate(bm, faces=[fa, fb])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])

def build_parts(d):
    iron, wood = [], []
    for x in (-0.78, 0.78):
        bm = bmesh.new(); frame(bm, x, d)
        ob = K.obj_from_bmesh('frame', bm, 30)
        if d == 0: K.bevel(ob, 0.006, 2, 30)
        iron.append(ob)
    # Seat slats (front to back) and back slats following the back post.
    seat_y = [-0.20, -0.105, -0.01, 0.085]
    for y in seat_y:
        bm = bmesh.new(); box(bm, (L, 0.085, 0.032), (0, y, 0.465))
        ob = K.obj_from_bmesh('slat', bm, 30)
        if d < 2: K.bevel(ob, 0.008 if d == 0 else 0.006, 3 if d == 0 else 1, 30)
        wood.append(ob)
    for i, t in enumerate([0.25, 0.55, 0.85]):
        y = 0.20 + 0.10*t*t + 0.03; z = 0.45 + 0.46*t
        tilt = -math.degrees(math.atan2(0.2*t, 0.46))
        bm = bmesh.new(); box(bm, (L, 0.03, 0.095), (0, y, z), tilt)
        ob = K.obj_from_bmesh('back', bm, 30)
        if d < 2: K.bevel(ob, 0.008 if d == 0 else 0.006, 3 if d == 0 else 1, 30)
        wood.append(ob)
    if d == 0:
        # Carriage bolt heads on the slats over each frame.
        for x in (-0.78, 0.78):
            for y in seat_y:
                bm = bmesh.new()
                rings = K.lathe(bm, [(0.008, 0.0), (0.008, 0.003), (0.006, 0.0055), (0.0, 0.0065)], 10, cap_bottom=True, cap_top=False)
                K.transform(bm, [v for r in rings for v in r], Matrix.Translation((x, y, 0.481)))
                iron.append(K.obj_from_bmesh('bolt', bm))
    return iron, wood

def iron_material():
    m = H.material(); m.name = 'bench_iron'
    g = m.node_tree.nodes['channels'].node_tree; g.name = 'bench_iron_channels'
    # Black enamel instead of red.
    for n in g.nodes:
        if n.type == 'VALTORGB' and len(n.color_ramp.elements) == 2 and n.color_ramp.elements[0].color[0] > 0.15 and n.color_ramp.elements[0].color[1] < 0.05:
            n.color_ramp.elements[0].color = (0.018, 0.02, 0.019, 1)
            n.color_ramp.elements[1].color = (0.03, 0.033, 0.03, 1)
    return m

def wood_material():
    m = bpy.data.materials.new('bench_wood'); m.use_nodes = True
    nt = m.node_tree; N = nt.nodes; Lk = nt.links
    g = bpy.data.node_groups.new('bench_wood_channels', 'ShaderNodeTree')
    for name, t in [('base', 'NodeSocketColor'), ('rough', 'NodeSocketFloat'), ('metal', 'NodeSocketFloat'), ('height', 'NodeSocketFloat')]:
        g.interface.new_socket(name, in_out='OUTPUT', socket_type=t)
    gn = g.nodes; gl = g.links
    out = gn.new('NodeGroupOutput'); tc = gn.new('ShaderNodeTexCoord'); geo = gn.new('ShaderNodeNewGeometry')
    # Grain runs along X (slat length): squash coordinates across it.
    mp = gn.new('ShaderNodeMapping'); gl.new(tc.outputs['Object'], mp.inputs['Vector'])
    mp.inputs['Scale'].default_value = (0.6, 30.0, 30.0)
    wave = gn.new('ShaderNodeTexWave'); wave.wave_type = 'BANDS'; wave.bands_direction = 'Y'
    wave.inputs['Scale'].default_value = 1.2; wave.inputs['Distortion'].default_value = 9.0
    wave.inputs['Detail'].default_value = 6; wave.inputs['Detail Scale'].default_value = 1.5
    gl.new(mp.outputs[0], wave.inputs['Vector'])
    fine = gn.new('ShaderNodeTexNoise'); fine.inputs['Scale'].default_value = 3.0; fine.inputs['Detail'].default_value = 10
    gl.new(mp.outputs[0], fine.inputs['Vector'])
    blot = gn.new('ShaderNodeTexNoise'); blot.inputs['Scale'].default_value = 4.0; blot.inputs['Detail'].default_value = 4
    gl.new(tc.outputs['Object'], blot.inputs['Vector'])
    def mth(op, a, b, clamp=False):
        n = gn.new('ShaderNodeMath'); n.operation = op; n.use_clamp = clamp
        for i, x in enumerate([a, b]):
            if isinstance(x, (int, float)): n.inputs[i].default_value = x
            else: gl.new(x, n.inputs[i])
        return n.outputs[0]
    grain = mth('ADD', mth('MULTIPLY', wave.outputs['Fac'], 0.6), mth('MULTIPLY', fine.outputs['Fac'], 0.4))
    # Weathering: silver-grey where rain and sun hit (top faces), browner below and at edges.
    up = gn.new('ShaderNodeSeparateXYZ'); gl.new(geo.outputs['Normal'], up.inputs[0])
    sun = mth('MULTIPLY', mth('ADD', up.outputs['Z'], 0.3), 0.8, clamp=True)
    weather = mth('MULTIPLY', sun, mth('ADD', blot.outputs['Fac'], 0.2), clamp=True)
    r = gn.new('ShaderNodeValToRGB'); gl.new(grain, r.inputs['Fac'])
    r.color_ramp.elements[0].position = 0.35; r.color_ramp.elements[0].color = (0.11, 0.055, 0.025, 1)
    r.color_ramp.elements[1].position = 0.75; r.color_ramp.elements[1].color = (0.24, 0.14, 0.07, 1)
    grey = gn.new('ShaderNodeValToRGB'); gl.new(grain, grey.inputs['Fac'])
    grey.color_ramp.elements[0].color = (0.12, 0.11, 0.095, 1); grey.color_ramp.elements[1].color = (0.30, 0.28, 0.25, 1)
    mix = gn.new('ShaderNodeMix'); mix.data_type = 'RGBA'
    gl.new(mth('MULTIPLY', weather, 0.75), mix.inputs['Factor']); gl.new(r.outputs['Color'], mix.inputs[6]); gl.new(grey.outputs['Color'], mix.inputs[7])
    # Dark water stains around the bolts and in crevices.
    cav = mth('MULTIPLY', mth('SUBTRACT', 0.5, geo.outputs['Pointiness'], True), 6.0, True)
    dirt = gn.new('ShaderNodeMix'); dirt.data_type = 'RGBA'
    gl.new(mth('MULTIPLY', cav, 0.6), dirt.inputs['Factor']); gl.new(mix.outputs[2], dirt.inputs[6]); dirt.inputs[7].default_value = (0.03, 0.022, 0.015, 1)
    gl.new(dirt.outputs[2], out.inputs['base'])
    gl.new(mth('ADD', 0.62, mth('MULTIPLY', weather, 0.25), True), out.inputs['rough'])
    out.inputs['metal'].default_value = 0.0
    gl.new(mth('ADD', mth('MULTIPLY', grain, 0.8), mth('MULTIPLY', weather, 0.3)), out.inputs['height'])
    ch = N.new('ShaderNodeGroup'); ch.node_tree = g; ch.name = 'channels'
    bsdf = N['Principled BSDF']
    Lk.new(ch.outputs['base'], bsdf.inputs['Base Color']); Lk.new(ch.outputs['rough'], bsdf.inputs['Roughness'])
    bump = N.new('ShaderNodeBump'); bump.inputs['Strength'].default_value = 0.5; bump.inputs['Distance'].default_value = 0.0008
    Lk.new(ch.outputs['height'], bump.inputs['Height']); Lk.new(bump.outputs['Normal'], bsdf.inputs['Normal'])
    return m

def build(d, iron_m=None, wood_m=None):
    iron, wood = build_parts(d)
    if iron_m:
        for o in iron: o.data.materials.append(iron_m)
        for o in wood: o.data.materials.append(wood_m)
    return K.join(iron + wood, f'bench_lod{d}')

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    K.reset()
    iron_m, wood_m = iron_material(), wood_material()
    hi = build(0, iron_m, wood_m); hi.name = 'bench_source'
    sizes = [1024, 512, 256]
    for d in range(3):
        lo = build(d)
        K.uv_unwrap(lo, 0.006)
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'bench_lod{d}')
        K.export_glb(lo, os.path.join(outdir, f'bench_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        lo.hide_render = True; lo.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
