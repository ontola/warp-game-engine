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

# Dimensions from a reference photo of a US dry-barrel hydrant
# (Charlottesville, Commons), scaled to 0.80 m above the pavement.
# The pumper nozzle faces -Y (the road); hose nozzles point along +-X.
H = 0.80
R_BARREL = 0.084

def build(d):
    s = SEGS[d]
    L = lambda prof, segs, origin=(0, 0, 0), axis=(0, 0, 1), **kw: (lambda bm: K.lathe_along(bm, prof, segs, origin, axis, **kw))
    objs = []
    # Ground flange: a broad ring with a rounded lip, stepping in to the barrel.
    objs.append(part('flange', L([(0.128, 0.0), (0.132, 0.012), (0.132, 0.050), (0.120, 0.064), (0.098, 0.070), (0.092, 0.082)], s), 0.004, d))
    # Lower barrel up to the breakaway band, then the upper barrel (slight taper).
    objs.append(part('barrel_lo', L([(0.092, 0.080), (0.090, 0.200)], s, cap_bottom=False, cap_top=False), 0, d))
    objs.append(part('band', L([(0.090, 0.198), (0.097, 0.205), (0.097, 0.232), (0.088, 0.240)], s), 0.003, d))
    objs.append(part('barrel_hi', L([(0.088, 0.238), (R_BARREL, 0.570)], s, cap_bottom=False, cap_top=False), 0, d))
    # Bonnet flange (wider than the ground flange), then the dome.
    objs.append(part('bonnet_flange', L([(R_BARREL, 0.566), (0.128, 0.572), (0.132, 0.585), (0.132, 0.622), (0.122, 0.632), (0.100, 0.636)], s), 0.004, d))
    dome = [(0.100, 0.634)] + [(0.100 * math.cos(t), 0.634 + 0.105 * math.sin(t)) for t in (math.radians(a) for a in (15, 32, 48, 62, 74, 84))] + [(0.030, 0.742)]
    objs.append(part('dome', L(dome, s), 0, d))
    # Pentagon operating nut on a short collar.
    objs.append(part('collar', L([(0.040, 0.738), (0.042, 0.752), (0.036, 0.758)], max(10, s // 2)), 0.002, d))
    objs.append(part('nut', L([(0.024, 0.756), (0.024, 0.792), (0.020, 0.798)], 5), 0.002, d))
    # Hose nozzles: a boss on the barrel, a threaded outlet, a cap with two lugs.
    for side in (-1, 1):
        ax = (side, 0, 0)
        z = 0.48
        objs.append(part('boss', L([(0.058, 0.0), (0.058, 0.105), (0.052, 0.112)], max(8, s // 2), (0, 0, z), ax), 0.003, d))
        objs.append(part('outlet', L([(0.046, 0.110), (0.046, 0.128)], max(8, s // 2), (0, 0, z), ax), 0, d))
        objs.append(part('hcap', L([(0.054, 0.126), (0.054, 0.158), (0.044, 0.165)], max(8, s // 2), (0, 0, z), ax), 0.003, d))
        objs.append(part('hnut', L([(0.018, 0.163), (0.018, 0.188), (0.015, 0.192)], 5, (0, 0, z), ax), 0.002, d))
    # Pumper nozzle facing the road: a big boss, a ribbed cap and its nut.
    z = 0.37
    ax = (0, -1, 0)
    objs.append(part('pboss', L([(0.074, 0.0), (0.074, 0.112), (0.068, 0.118)], s, (0, 0, z), ax), 0.003, d))
    ribs = 12 if d < 2 else 8
    cap = [(0.088, 0.116), (0.088, 0.150), (0.080, 0.158), (0.040, 0.160)]
    objs.append(part('pcap', L(cap, s, (0, 0, z), ax), 0.004, d))
    if d < 2:
        for i in range(ribs):
            a = 2 * math.pi * i / ribs
            def rib(bm, a=a):
                bmesh.ops.create_cube(bm, size=1.0)
                vs = bm.verts[:]
                K.transform(bm, vs, Matrix.Translation((0.084 * math.cos(a), -0.137, z + 0.084 * math.sin(a))) @ Matrix.Rotation(-a, 4, 'Y') @ Matrix.Diagonal((0.012, 0.038, 0.014, 1)))
            objs.append(part('rib', rib, 0, d))
    objs.append(part('pnut', L([(0.026, 0.158), (0.026, 0.192), (0.021, 0.198)], 5, (0, 0, z), ax), 0.002, d))
    if d == 0:
        # Bolts: eight on the ground flange, eight on the bonnet flange.
        for zb, rb in ((0.050, 0.112), (0.622, 0.116)):
            for i in range(8):
                a = 2 * math.pi * (i + 0.5) / 8
                objs.append(part('bolt', L([(0.0095, 0.0), (0.0095, 0.012), (0.007, 0.016)], 6, (rb * math.cos(a), rb * math.sin(a), zb)), 0, d))
                objs.append(part('bolt', L([(0.0095, 0.0), (0.0095, 0.012), (0.007, 0.016)], 6, (rb * math.cos(a), rb * math.sin(a), zb - 0.044), (0, 0, -1)), 0, d))
        # Chain lugs under the hose caps.
        for side in (-1, 1):
            objs.append(part('lug', L([(0.008, 0.0), (0.008, 0.022)], 8, (side * 0.135, 0, 0.428), (0, 0, 1)), 0.0, d))
    ob = K.join(objs, f'hydrant_lod{d}')
    bpy.ops.object.select_all(action='DESELECT'); ob.select_set(True)
    bpy.context.view_layer.objects.active = ob
    return ob

def material(paint_lo=(0.40, 0.012, 0.005, 1), paint_hi=(0.50, 0.020, 0.008, 1), name='hydrant_paint'):
    """Red enamel over cast iron: chipped on edges and where people kick it,
    rust bleeding out of chips, grime near the pavement."""
    m = bpy.data.materials.new(name); m.use_nodes = True
    nt = m.node_tree; N = nt.nodes; L = nt.links
    g = bpy.data.node_groups.new(name + '_channels', 'ShaderNodeTree')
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
    # Edges in world units: where a 3 mm rounded normal (Bevel node) leaves
    # the true normal. Unlike Pointiness this does not depend on how finely
    # the mesh is cut, so thin bars are not "all edge".
    bev = gn.new('ShaderNodeBevel'); bev.inputs['Radius'].default_value = 0.003; bev.samples = 8
    dot = gn.new('ShaderNodeVectorMath'); dot.operation = 'DOT_PRODUCT'
    gl.new(bev.outputs['Normal'], dot.inputs[0]); gl.new(geo.outputs['Normal'], dot.inputs[1])
    edge = math_node('SUBTRACT', 1.0, dot.outputs['Value'])
    edge = math_node('MULTIPLY', edge, 6.0, clamp=True)
    wear_n = noise(28.0, 8, 0.65)
    low = math_node('LESS_THAN', sep.outputs['Z'], 0.08)  # kicked near the ground
    wear = math_node('ADD', edge, math_node('MULTIPLY', wear_n.outputs['Fac'], 1.0))
    wear = math_node('ADD', wear, math_node('MULTIPLY', low, 0.18))
    chip = math_node('GREATER_THAN', wear, 1.02)            # 1 = bare metal
    chip_soft = math_node('SUBTRACT', wear, 0.92, clamp=True)
    chip_soft = math_node('MULTIPLY', chip_soft, 8.0, clamp=True)
    # Rust: in chips, plus streaks running down beneath them.
    streak_vec = gn.new('ShaderNodeMapping'); gl.new(tc.outputs['Object'], streak_vec.inputs['Vector'])
    streak_vec.inputs['Scale'].default_value = (14.0, 14.0, 1.2)
    streak = noise(6.0, 4, 0.5, streak_vec.outputs[0])
    streak_m = math_node('SUBTRACT', streak.outputs['Fac'], 0.52, clamp=True)
    streak_m = math_node('MULTIPLY', streak_m, 3.0, clamp=True)
    rust_n = noise(60.0, 6, 0.7)
    rust = math_node('MULTIPLY', chip_soft, math_node('ADD', rust_n.outputs['Fac'], 0.3), clamp=True)
    rust = math_node('MAXIMUM', rust, math_node('MULTIPLY', streak_m, 0.25))
    # Grime: dark, rough, near the pavement and in crevices (low pointiness).
    grime_h = math_node('SUBTRACT', 0.12, sep.outputs['Z'], clamp=True)
    grime_h = math_node('MULTIPLY', grime_h, 8.0, clamp=True)
    cavity = math_node('SUBTRACT', 0.5, geo.outputs['Pointiness'], clamp=True)
    cavity = math_node('MULTIPLY', cavity, 8.0, clamp=True)
    grime_n = noise(12.0, 5, 0.6)
    grime = math_node('MULTIPLY', math_node('MAXIMUM', grime_h, cavity), grime_n.outputs['Fac'], clamp=True)
    # Paint colour varies a little (sun-faded, repainted patches).
    paint_var = noise(3.0, 3, 0.5)
    paint = ramp(paint_var.outputs['Fac'], [(0.3, paint_lo), (0.7, paint_hi)])
    iron = (0.035, 0.032, 0.03, 1)
    rust_col = ramp(rust_n.outputs['Fac'], [(0.3, (0.10, 0.035, 0.012, 1)), (0.7, (0.22, 0.075, 0.02, 1))])
    mix1 = gn.new('ShaderNodeMix'); mix1.data_type = 'RGBA'
    gl.new(chip, mix1.inputs['Factor']); gl.new(paint, mix1.inputs[6]); mix1.inputs[7].default_value = iron
    mix2 = gn.new('ShaderNodeMix'); mix2.data_type = 'RGBA'
    gl.new(rust, mix2.inputs['Factor']); gl.new(mix1.outputs[2], mix2.inputs[6]); gl.new(rust_col, mix2.inputs[7])
    mix3 = gn.new('ShaderNodeMix'); mix3.data_type = 'RGBA'
    gl.new(math_node('MULTIPLY', grime, 0.55), mix3.inputs['Factor']); gl.new(mix2.outputs[2], mix3.inputs[6])
    mix3.inputs[7].default_value = (0.03, 0.026, 0.02, 1)
    gl.new(mix3.outputs[2], out.inputs['base'])
    rough = math_node('ADD', 0.18, math_node('MULTIPLY', rust, 0.45))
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
