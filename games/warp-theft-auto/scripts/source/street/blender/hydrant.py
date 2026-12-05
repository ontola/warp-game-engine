"""Fire hydrant, three detail levels from one recipe.
python3 hydrant.py OUTDIR"""
import math, os, sys
import bpy, bmesh
from mathutils import Matrix, Vector
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K

SEGS = [48, 24, 10]

def part(name, build, bevel_w=0.0, d=0):
    bm = bmesh.new(); build(bm)
    ob = K.obj_from_bmesh(name, bm)
    if bevel_w and d == 0: K.bevel(ob, bevel_w, 2)
    return ob

def cyl_x(bm, r, length, segs, at, axis='x', profile=None):
    prof = profile or [(r, 0), (r, length)]
    rings = K.lathe(bm, prof, segs)
    vs = [v for ring in rings for v in ring]
    rot = Matrix.Rotation(math.radians(90), 4, 'Y' if axis == 'x' else 'X')
    if axis == '-y': rot = Matrix.Rotation(math.radians(90), 4, 'X')
    K.transform(bm, vs, Matrix.Translation(Vector(at)) @ rot)

def build(d):
    s = SEGS[d]
    objs = []
    # Base flange with a lip.
    objs.append(part('flange', lambda bm: K.lathe(bm, [(0.175, 0), (0.175, 0.035), (0.150, 0.045), (0.125, 0.06)], s), 0.004, d))
    # Barrel, slightly tapered, with a raised band near the top.
    objs.append(part('barrel', lambda bm: K.lathe(bm, [(0.125, 0.05), (0.118, 0.10), (0.112, 0.52), (0.112, 0.545)], s), 0, d))
    objs.append(part('band', lambda bm: K.lathe(bm, [(0.112, 0.53), (0.138, 0.545), (0.138, 0.60), (0.118, 0.615)], s), 0.003, d))
    # Bonnet dome.
    dome = [(0.118, 0.61)] + [(0.118*math.cos(t), 0.61 + 0.14*math.sin(t)) for t in [math.radians(a) for a in (20, 40, 58, 72, 84)]] + [(0.03, 0.765)]
    objs.append(part('bonnet', lambda bm: K.lathe(bm, dome, s), 0, d))
    # Pentagon operating nut.
    objs.append(part('nut', lambda bm: K.lathe(bm, [(0.034, 0.755), (0.034, 0.80), (0.028, 0.81)], 5), 0.003, d))
    # Side hose nozzles with caps.
    for side in (-1, 1):
        def side_nozzle(bm, side=side):
            cyl_x(bm, 0.045, 0.06, max(8, s//2), (side*0.10, 0, 0.40))
        objs.append(part('nozzle', side_nozzle, 0.003, d))
        def cap(bm, side=side):
            prof = [(0.056, 0), (0.056, 0.035), (0.048, 0.045)]
            rings = K.lathe(bm, prof, 6 if d < 2 else 6)
            vs = [v for r in rings for v in r]
            K.transform(bm, vs, Matrix.Translation((side*0.16, 0, 0.40)) @ Matrix.Rotation(math.radians(90*side), 4, 'Y'))
        objs.append(part('cap', cap, 0.004, d))
    # Front pumper nozzle facing -Y (the road) with a big cap.
    def pumper(bm):
        rings = K.lathe(bm, [(0.065, 0), (0.065, 0.07)], max(8, s//2))
        K.transform(bm, [v for r in rings for v in r], Matrix.Translation((0, -0.08, 0.36)) @ Matrix.Rotation(math.radians(90), 4, 'X'))
    objs.append(part('pumper', pumper, 0.003, d))
    def pcap(bm):
        rings = K.lathe(bm, [(0.078, 0), (0.078, 0.04), (0.066, 0.05)], 8 if d < 2 else 6)
        K.transform(bm, [v for r in rings for v in r], Matrix.Translation((0, -0.145, 0.36)) @ Matrix.Rotation(math.radians(90), 4, 'X'))
    objs.append(part('pcap', pcap, 0.004, d))
    if d == 0:
        # Flange bolts and the pumper cap's pentagon nut.
        for i in range(8):
            a = 2*math.pi*(i+0.5)/8
            def bolt(bm, a=a):
                rings = K.lathe(bm, [(0.014, 0.035), (0.014, 0.05), (0.010, 0.056)], 6)
                K.transform(bm, [v for r in rings for v in r], Matrix.Translation((0.155*math.cos(a), 0.155*math.sin(a), 0)))
            objs.append(part('bolt', bolt, 0, d))
        def pnut(bm):
            rings = K.lathe(bm, [(0.03, 0), (0.03, 0.035), (0.024, 0.04)], 5)
            K.transform(bm, [v for r in rings for v in r], Matrix.Translation((0, -0.19, 0.36)) @ Matrix.Rotation(math.radians(90), 4, 'X'))
        objs.append(part('pnut', pnut, 0.002, d))
        for i in range(0):
            t = i/4
            def link(bm, i=i, t=t):
                r = bmesh.ops.create_circle(bm, segments=8, radius=0.008)
                ring = r['verts']
                # a small torus: spin the circle around a local axis
                bmesh.ops.translate(bm, verts=ring, vec=(0.012, 0, 0))
                res = bmesh.ops.spin(bm, geom=ring + list({e for v in ring for e in v.link_edges}), cent=(0, 0, 0), axis=(0, 1, 0), angle=math.radians(360), steps=10, use_merge=True)
                vs = list({v for f in bm.faces for v in f.verts})
                rot = Matrix.Rotation(math.radians(90*(i % 2)), 4, 'Z')
                pos = Vector((0.12 + 0.025*(1-t)*0, -0.02*i - 0.03, 0.37 - 0.035*math.sin(math.pi*t)))
                K.transform(bm, vs, Matrix.Translation(pos) @ rot)
            ob = part('link', link, 0, d)
            objs.append(ob)
    ob = K.join(objs, f'hydrant_lod{d}')
    bpy.ops.object.select_all(action='DESELECT'); ob.select_set(True)
    bpy.context.view_layer.objects.active = ob
    return ob

def material():
    """Red enamel over cast iron: chipped on edges and where people kick it,
    rust bleeding out of chips, grime near the pavement."""
    m = bpy.data.materials.new('hydrant_paint'); m.use_nodes = True
    nt = m.node_tree; N = nt.nodes; L = nt.links
    g = bpy.data.node_groups.new('hydrant_channels', 'ShaderNodeTree')
    for name, t in [('base', 'NodeSocketColor'), ('rough', 'NodeSocketFloat'), ('metal', 'NodeSocketFloat'), ('height', 'NodeSocketFloat')]:
        g.interface.new_socket(name, in_out='OUTPUT', socket_type=t)
    gn = g.nodes; gl = g.links
    out = gn.new('NodeGroupOutput')
    tc = gn.new('ShaderNodeTexCoord'); geo = gn.new('ShaderNodeNewGeometry')
    sep = gn.new('ShaderNodeSeparateXYZ'); gl.new(tc.outputs['Object'], sep.inputs[0])
    def noise(scale, detail=6, rough=0.6, vec=None):
        n = gn.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = scale
        n.inputs['Detail'].default_value = detail; n.inputs['Roughness'].default_value = rough
        if vec is not None: gl.new(vec, n.inputs['Vector'])
        else: gl.new(tc.outputs['Object'], n.inputs['Vector'])
        return n
    def math_node(op, a, b=None, clamp=False):
        n = gn.new('ShaderNodeMath'); n.operation = op; n.use_clamp = clamp
        for i, x in enumerate([a, b]):
            if x is None: continue
            if isinstance(x, (int, float)): n.inputs[i].default_value = x
            else: gl.new(x, n.inputs[i])
        return n.outputs[0]
    def ramp(fac, stops):
        r = gn.new('ShaderNodeValToRGB'); gl.new(fac, r.inputs['Fac'])
        el = r.color_ramp.elements
        el[0].position, el[0].color = stops[0][0], stops[0][1]
        el[1].position, el[1].color = stops[-1][0], stops[-1][1]
        for p, c in stops[1:-1]:
            e = el.new(p); e.color = c
        return r.outputs['Color']
    # Edge wear: pointiness picks convex edges, noise breaks it up.
    edge = math_node('SUBTRACT', geo.outputs['Pointiness'], 0.5)
    edge = math_node('MULTIPLY', edge, 6.0)
    wear_n = noise(28.0, 8, 0.65)
    low = math_node('LESS_THAN', sep.outputs['Z'], 0.14)  # kicked near the ground
    wear = math_node('ADD', edge, math_node('MULTIPLY', wear_n.outputs['Fac'], 1.0))
    wear = math_node('ADD', wear, math_node('MULTIPLY', low, 0.18))
    chip = math_node('GREATER_THAN', wear, 0.92)            # 1 = bare metal
    chip_soft = math_node('SUBTRACT', wear, 0.80, clamp=True)
    chip_soft = math_node('MULTIPLY', chip_soft, 8.0, clamp=True)
    # Rust: in chips, plus streaks running down beneath them.
    streak_vec = gn.new('ShaderNodeMapping'); gl.new(tc.outputs['Object'], streak_vec.inputs['Vector'])
    streak_vec.inputs['Scale'].default_value = (14.0, 14.0, 1.2)
    streak = noise(6.0, 4, 0.5, streak_vec.outputs[0])
    streak_m = math_node('SUBTRACT', streak.outputs['Fac'], 0.52, clamp=True)
    streak_m = math_node('MULTIPLY', streak_m, 3.0, clamp=True)
    rust_n = noise(60.0, 6, 0.7)
    rust = math_node('MULTIPLY', chip_soft, math_node('ADD', rust_n.outputs['Fac'], 0.3), clamp=True)
    rust = math_node('MAXIMUM', rust, math_node('MULTIPLY', streak_m, 0.7))
    # Grime: dark, rough, near the pavement and in crevices (low pointiness).
    grime_h = math_node('SUBTRACT', 0.30, sep.outputs['Z'], clamp=True)
    grime_h = math_node('MULTIPLY', grime_h, 4.0, clamp=True)
    cavity = math_node('SUBTRACT', 0.5, geo.outputs['Pointiness'], clamp=True)
    cavity = math_node('MULTIPLY', cavity, 8.0, clamp=True)
    grime_n = noise(12.0, 5, 0.6)
    grime = math_node('MULTIPLY', math_node('MAXIMUM', grime_h, cavity), grime_n.outputs['Fac'], clamp=True)
    # Paint colour varies a little (sun-faded, repainted patches).
    paint_var = noise(3.0, 3, 0.5)
    paint = ramp(paint_var.outputs['Fac'], [(0.3, (0.20, 0.012, 0.008, 1)), (0.7, (0.30, 0.025, 0.014, 1))])
    iron = (0.035, 0.032, 0.03, 1)
    rust_col = ramp(rust_n.outputs['Fac'], [(0.3, (0.10, 0.035, 0.012, 1)), (0.7, (0.22, 0.075, 0.02, 1))])
    mix1 = gn.new('ShaderNodeMix'); mix1.data_type = 'RGBA'
    gl.new(chip, mix1.inputs['Factor']); gl.new(paint, mix1.inputs[6]); mix1.inputs[7].default_value = iron
    mix2 = gn.new('ShaderNodeMix'); mix2.data_type = 'RGBA'
    gl.new(rust, mix2.inputs['Factor']); gl.new(mix1.outputs[2], mix2.inputs[6]); gl.new(rust_col, mix2.inputs[7])
    mix3 = gn.new('ShaderNodeMix'); mix3.data_type = 'RGBA'
    gl.new(math_node('MULTIPLY', grime, 0.85), mix3.inputs['Factor']); gl.new(mix2.outputs[2], mix3.inputs[6])
    mix3.inputs[7].default_value = (0.03, 0.026, 0.02, 1)
    gl.new(mix3.outputs[2], out.inputs['base'])
    rough = math_node('ADD', 0.42, math_node('MULTIPLY', rust, 0.45))
    rough = math_node('ADD', rough, math_node('MULTIPLY', grime, 0.3))
    rough = math_node('ADD', rough, math_node('MULTIPLY', paint_var.outputs['Fac'], 0.12), clamp=True)
    gl.new(rough, out.inputs['rough'])
    metal = math_node('MULTIPLY', chip, math_node('SUBTRACT', 1.0, rust, clamp=True))
    gl.new(math_node('MULTIPLY', metal, 0.85), out.inputs['metal'])
    # Height: paint sits 0.3 mm proud of chips, orange peel, rust bumps.
    peel = noise(400.0, 2, 0.5)
    h = math_node('ADD', math_node('MULTIPLY', math_node('SUBTRACT', 1.0, chip_soft), 1.0), math_node('MULTIPLY', peel.outputs['Fac'], 0.15))
    h = math_node('ADD', h, math_node('MULTIPLY', rust, rust_n.outputs['Fac']))
    gl.new(h, out.inputs['height'])
    # Material: group -> Principled with bump.
    ch = N.new('ShaderNodeGroup'); ch.node_tree = g; ch.name = 'channels'
    bsdf = N['Principled BSDF']
    L.new(ch.outputs['base'], bsdf.inputs['Base Color'])
    L.new(ch.outputs['rough'], bsdf.inputs['Roughness'])
    L.new(ch.outputs['metal'], bsdf.inputs['Metallic'])
    bump = N.new('ShaderNodeBump'); bump.inputs['Strength'].default_value = 0.6
    bump.inputs['Distance'].default_value = 0.0006
    L.new(ch.outputs['height'], bump.inputs['Height']); L.new(bump.outputs['Normal'], bsdf.inputs['Normal'])
    return m

def main(outdir):
    os.makedirs(outdir, exist_ok=True)
    K.reset()
    mat = material()
    hi = build(0)
    hi.name = 'hydrant_source'
    hi.data.materials.append(mat)
    sizes = [512, 256, 128]
    for d in range(3):
        lo = build(d)
        K.uv_unwrap(lo, 0.008)
        maps = K.bake(lo, hi, sizes[d], None)
        K.export_material(lo, maps, outdir, f'hydrant_lod{d}')
        K.export_glb(lo, os.path.join(outdir, f'hydrant_lod{d}.glb'))
        print(f'lod{d}: {len(lo.data.polygons)} faces', flush=True)
        lo.hide_render = True
        lo.hide_set(True)

if __name__ == '__main__':
    main(sys.argv[1])
