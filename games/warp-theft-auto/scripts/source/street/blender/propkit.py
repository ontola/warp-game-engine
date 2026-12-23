"""Shared helpers for procedural props: build per detail level, bake PBR from
the detail-0 source, export one glTF per level. Blender 5.x as a module."""
import math, os
import bpy, bmesh
import numpy as np
from mathutils import Matrix, Vector

def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = 'CYCLES'
    s.cycles.device = 'CPU'
    s.cycles.samples = 16
    s.render.bake.margin = 8
    s.unit_settings.system = 'METRIC'

def obj_from_bmesh(name, bm, smooth_angle=35):
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me); bm.free()
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    me.shade_smooth()
    # Hard edges above the angle: sharp edges for the exporter's split normals.
    bm2 = bmesh.new(); bm2.from_mesh(me)
    for e in bm2.edges:
        if len(e.link_faces) == 2 and e.calc_face_angle(0) > math.radians(smooth_angle):
            e.smooth = False
    bm2.to_mesh(me); bm2.free()
    return ob

def lathe(bm, profile, segs, z0=0.0, cx=0.0, cy=0.0, cap_top=True, cap_bottom=True):
    """profile: list of (r, z) from bottom to top."""
    rings = []
    for r, z in profile:
        ring = []
        for i in range(segs):
            a = 2*math.pi*i/segs
            ring.append(bm.verts.new((cx + r*math.cos(a), cy + r*math.sin(a), z0 + z)))
        rings.append(ring)
    for a, b in zip(rings, rings[1:]):
        for i in range(segs):
            j = (i+1) % segs
            bm.faces.new((a[i], a[j], b[j], b[i]))
    if cap_bottom: bm.faces.new(list(reversed(rings[0])))
    if cap_top: bm.faces.new(rings[-1])
    return rings

def transform(bm, verts, mat):
    bmesh.ops.transform(bm, matrix=mat, verts=verts)

def join(objs, name):
    # Every part needs the same UV layer, or the join drops label UVs.
    if any(o.data.uv_layers for o in objs):
        for o in objs:
            if not o.data.uv_layers: o.data.uv_layers.new(name='UVMap')
    bpy.ops.object.select_all(action='DESELECT')
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    bpy.ops.object.join()
    objs[0].name = name
    return objs[0]

def apply_modifiers(ob):
    bpy.context.view_layer.objects.active = ob
    for m in list(ob.modifiers):
        bpy.ops.object.modifier_apply(modifier=m.name)

def bevel(ob, width, segs=2, angle=40):
    m = ob.modifiers.new('bevel', 'BEVEL')
    m.width, m.segments, m.limit_method = width, segs, 'ANGLE'
    m.angle_limit = math.radians(angle)
    m.harden_normals = True
    apply_modifiers(ob)

def uv_unwrap(ob, margin=0.01):
    bpy.ops.object.select_all(action='DESELECT')
    ob.select_set(True); bpy.context.view_layer.objects.active = ob
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(angle_limit=math.radians(55), island_margin=margin, scale_to_bounds=True)
    bpy.ops.object.mode_set(mode='OBJECT')

def _image(name, size, data=False):
    img = bpy.data.images.new(name, size, size, alpha=False, float_buffer=data)
    if data: img.colorspace_settings.name = 'Non-Color'
    return img

def _target_node(ob, img):
    mat = ob.data.materials[0]
    nt = mat.node_tree
    n = nt.nodes.new('ShaderNodeTexImage'); n.image = img
    for x in nt.nodes: x.select = False
    n.select = True; nt.nodes.active = n
    return n

def bake(lo, hi, size, channel_sockets):
    """Bake hi's procedural material onto lo's UVs.
    channel_sockets: names of the material's AOV-like outputs: the material
    must have a node group output per channel; we rewire them to emission."""
    sc = bpy.context.scene
    # lo gets a plain bake material.
    lo.data.materials.clear()
    bm = bpy.data.materials.new(lo.name + '_bake'); bm.use_nodes = True
    lo.data.materials.append(bm)
    out = {}
    src_mats = {s.material for s in hi.material_slots}
    for ch in ['base', 'rough', 'metal', 'normal', 'ao']:
        img = _image(f'{lo.name}_{ch}', size, data=(ch != 'base'))
        node = _target_node(lo, img)
        saved = []
        if ch in ('base', 'rough', 'metal'):
            for m in src_mats:
                nt = m.node_tree
                outn = next(n for n in nt.nodes if n.type == 'OUTPUT_MATERIAL')
                saved.append((m, outn.inputs['Surface'].links[0].from_socket))
                em = nt.nodes.new('ShaderNodeEmission'); em.name = 'zz_emit'
                nt.links.new(nt.nodes['channels'].outputs[ch], em.inputs['Color'])
                nt.links.new(em.outputs[0], outn.inputs['Surface'])
            btype = 'EMIT'
        else:
            btype = 'NORMAL' if ch == 'normal' else 'AO'
        bpy.ops.object.select_all(action='DESELECT')
        selected = btype != 'AO' and hi is not lo
        if selected: hi.select_set(True)
        lo.select_set(True); bpy.context.view_layer.objects.active = lo
        sc.render.bake.use_selected_to_active = selected
        sc.render.bake.cage_extrusion = 0.02
        sc.render.bake.max_ray_distance = 0.05
        hide = []
        if btype == 'AO' and hi is not lo:
            hi.hide_render = True
        # Wide margin: mips must not pull empty (black) texels into the islands.
        bpy.ops.object.bake(type=btype, use_clear=True, margin=max(16, size // 16))
        hi.hide_render = False
        for m, sock in saved:
            nt = m.node_tree
            outn = next(n for n in nt.nodes if n.type == 'OUTPUT_MATERIAL')
            nt.links.new(sock, outn.inputs['Surface'])
            nt.nodes.remove(nt.nodes['zz_emit'])
        lo.data.materials[0].node_tree.nodes.remove(node)
        out[ch] = img
    return out

def export_material(ob, maps, outdir, name):
    """Replace ob's material with image-textured Principled BSDF (glTF layout:
    ORM packed R=AO G=rough B=metal) and save the textures as PNG."""
    size = maps['base'].size[0]
    def px(img): return np.array(img.pixels[:], dtype=np.float32).reshape(size, size, 4)
    orm = np.ones((size, size, 4), np.float32)
    orm[..., 0] = px(maps['ao'])[..., 0]
    orm[..., 1] = px(maps['rough'])[..., 0]
    orm[..., 2] = px(maps['metal'])[..., 0]
    ormimg = _image(f'{name}_orm', size, data=True); ormimg.pixels[:] = orm.ravel()
    files = {}
    for key, img in [('base', maps['base']), ('normal', maps['normal']), ('orm', ormimg)]:
        p = os.path.join(outdir, f'{name}_{key}.png')
        img.filepath_raw = p; img.file_format = 'PNG'; img.save()
        files[key] = img
    mat = bpy.data.materials.new(name); mat.use_nodes = True
    nt = mat.node_tree; bsdf = nt.nodes['Principled BSDF']
    tb = nt.nodes.new('ShaderNodeTexImage'); tb.image = files['base']
    nt.links.new(tb.outputs['Color'], bsdf.inputs['Base Color'])
    tn = nt.nodes.new('ShaderNodeTexImage'); tn.image = files['normal']
    nm = nt.nodes.new('ShaderNodeNormalMap')
    nt.links.new(tn.outputs['Color'], nm.inputs['Color']); nt.links.new(nm.outputs['Normal'], bsdf.inputs['Normal'])
    to = nt.nodes.new('ShaderNodeTexImage'); to.image = files['orm']
    sep = nt.nodes.new('ShaderNodeSeparateColor')
    nt.links.new(to.outputs['Color'], sep.inputs['Color'])
    nt.links.new(sep.outputs['Green'], bsdf.inputs['Roughness'])
    nt.links.new(sep.outputs['Blue'], bsdf.inputs['Metallic'])
    # Occlusion: glTF exporter custom group.
    g = bpy.data.node_groups.get('glTF Material Output')
    if g is None:
        g = bpy.data.node_groups.new('glTF Material Output', 'ShaderNodeTree')
        g.interface.new_socket('Occlusion', in_out='INPUT', socket_type='NodeSocketFloat')
    gn = nt.nodes.new('ShaderNodeGroup'); gn.node_tree = g
    nt.links.new(sep.outputs['Red'], gn.inputs['Occlusion'])
    ob.data.materials.clear(); ob.data.materials.append(mat)

def export_glb(ob, path):
    bpy.ops.object.select_all(action='DESELECT')
    ob.select_set(True); bpy.context.view_layer.objects.active = ob
    bpy.ops.export_scene.gltf(filepath=path, use_selection=True, export_format='GLB',
        export_yup=True, export_apply=True, export_texcoords=True, export_normals=True,
        export_tangents=False, export_image_format='JPEG', export_jpeg_quality=88)
    set_material_extras(path, {'warpPreserveShading': True})

def set_material_extras(path, extras):
    """Rewrite a GLB's JSON chunk so every material carries `extras`
    (warpPreserveShading: Warp's cluster LOD then keeps UV seams, so baked
    textures stay on their islands as the mesh simplifies)."""
    import json, struct
    b = open(path, 'rb').read()
    jlen = struct.unpack('<I', b[12:16])[0]
    j = json.loads(b[20:20 + jlen])
    for m in j.get('materials', []):
        m.setdefault('extras', {}).update(extras)
    js = json.dumps(j, separators=(',', ':')).encode()
    js += b' ' * (-len(js) % 4)
    rest = b[20 + jlen:]
    out = struct.pack('<III', 0x46546C67, 2, 12 + 8 + len(js) + len(rest)) + struct.pack('<I', len(js)) + b'JSON' + js + rest
    open(path, 'wb').write(out)

def lathe_along(bm, profile, segs, origin, axis, cap_bottom=True, cap_top=True, spin=0.0):
    """Lathe `profile` [(r, t)] around a line from `origin` along unit
    `axis` (t measured along it). spin turns the polygon about its axis
    (radians): flats of a pentagon nut, lugs."""
    rings = lathe(bm, profile, segs, cap_top=cap_top, cap_bottom=cap_bottom)
    vs = [v for r in rings for v in r]
    rot = Vector((0, 0, 1)).rotation_difference(Vector(axis)).to_matrix().to_4x4()
    transform(bm, vs, Matrix.Translation(Vector(origin)) @ rot @ Matrix.Rotation(spin, 4, 'Z'))
    return rings

def tube(name, points, radius, d, res=(4, 2, 1), ring=(10, 6, 4), cyclic=False, scale_end=None):
    """A round bar swept through `points` (smooth: a Catmull-like NURBS
    through them) as a mesh object. Detail d picks curve resolution and
    ring sides. scale_end tapers the radius linearly to that factor."""
    cu = bpy.data.curves.new(name, 'CURVE'); cu.dimensions = '3D'
    sp = cu.splines.new('POLY' if len(points) < 3 else 'BEZIER')
    if sp.type == 'POLY':
        sp.points.add(len(points) - 1)
        for p, q in zip(sp.points, points): p.co = (*q, 1)
    else:
        sp.bezier_points.add(len(points) - 1)
        for p, q in zip(sp.bezier_points, points):
            p.co = q; p.handle_left_type = p.handle_right_type = 'AUTO'
        for i, p in enumerate(sp.bezier_points):
            p.radius = 1.0 if scale_end is None else 1.0 + (scale_end - 1.0) * i / max(1, len(points) - 1)
    sp.use_cyclic_u = cyclic
    cu.resolution_u = res[d]
    cu.bevel_mode = 'ROUND'; cu.bevel_depth = radius; cu.bevel_resolution = max(0, (ring[d] - 4) // 2)
    cu.use_fill_caps = True
    ob = bpy.data.objects.new(name, cu); bpy.context.scene.collection.objects.link(ob)
    bpy.ops.object.select_all(action='DESELECT'); ob.select_set(True)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.convert(target='MESH')
    ob = bpy.context.view_layer.objects.active
    ob.data.shade_smooth()
    return ob

def spiral(center, r0, r1, turns, start, n, plane=('y', 'z'), x=0.0):
    """Points of a flat spiral (a cast-iron scroll) in the given plane."""
    pts = []
    for i in range(n + 1):
        t = i / n
        a = start + t * turns * 2 * math.pi
        r = r0 + (r1 - r0) * t
        u, v = center[0] + r * math.cos(a), center[1] + r * math.sin(a)
        pts.append((x, u, v))
    return pts

def flat_material(name, color, rough, metal=0.0, noise=0.0):
    """A plain material in the bake layout (a 'channels' group with base,
    rough, metal, height outputs), optionally with faint mottling."""
    m = bpy.data.materials.new(name); m.use_nodes = True
    g = bpy.data.node_groups.new(name + '_channels', 'ShaderNodeTree')
    for n, t in [('base', 'NodeSocketColor'), ('rough', 'NodeSocketFloat'), ('metal', 'NodeSocketFloat'), ('height', 'NodeSocketFloat')]:
        g.interface.new_socket(n, in_out='OUTPUT', socket_type=t)
    out = g.nodes.new('NodeGroupOutput')
    if noise > 0:
        tc = g.nodes.new('ShaderNodeTexCoord')
        nz = g.nodes.new('ShaderNodeTexNoise'); nz.inputs['Scale'].default_value = 20.0; nz.inputs['Detail'].default_value = 6
        g.links.new(tc.outputs['Object'], nz.inputs['Vector'])
        mix = g.nodes.new('ShaderNodeMix'); mix.data_type = 'RGBA'; mix.inputs['Factor'].default_value = noise
        mix.inputs[6].default_value = color; g.links.new(nz.outputs['Color'], mix.inputs[7])
        g.links.new(mix.outputs[2], out.inputs['base'])
        r = g.nodes.new('ShaderNodeMath'); r.operation = 'MULTIPLY_ADD'
        g.links.new(nz.outputs['Fac'], r.inputs[0]); r.inputs[1].default_value = 0.15; r.inputs[2].default_value = rough - 0.07
        g.links.new(r.outputs[0], out.inputs['rough'])
    else:
        out.inputs['base'].default_value = color
        out.inputs['rough'].default_value = rough
    out.inputs['metal'].default_value = metal
    out.inputs['height'].default_value = 0.0
    ch = m.node_tree.nodes.new('ShaderNodeGroup'); ch.node_tree = g; ch.name = 'channels'
    bsdf = m.node_tree.nodes['Principled BSDF']
    m.node_tree.links.new(ch.outputs['base'], bsdf.inputs['Base Color'])
    m.node_tree.links.new(ch.outputs['rough'], bsdf.inputs['Roughness'])
    m.node_tree.links.new(ch.outputs['metal'], bsdf.inputs['Metallic'])
    return m

def rounded_box(name, size, at, radius, d, segs=(3, 2, 0)):
    """A box with rounded edges (bevel) as a mesh object."""
    bm = bmesh.new(); res = bmesh.ops.create_cube(bm, size=1.0)
    transform(bm, res['verts'], Matrix.Translation(Vector(at)) @ Matrix.Diagonal((*size, 1)))
    ob = obj_from_bmesh(name, bm, 30)
    if segs[d] > 0: bevel(ob, radius, segs[d], 30)
    return ob

def image_material(name, image_path, rough, metal=0.0, rough_dark=None):
    """A bake-layout material whose base colour is an image on the mesh's
    UVs (labels, mastheads, sign faces). rough_dark: roughness where the
    image is dark (printed ink vs sheeting), else constant."""
    m = bpy.data.materials.new(name); m.use_nodes = True
    g = bpy.data.node_groups.new(name + '_channels', 'ShaderNodeTree')
    for n, t in [('base', 'NodeSocketColor'), ('rough', 'NodeSocketFloat'), ('metal', 'NodeSocketFloat'), ('height', 'NodeSocketFloat')]:
        g.interface.new_socket(n, in_out='OUTPUT', socket_type=t)
    out = g.nodes.new('NodeGroupOutput')
    tex = g.nodes.new('ShaderNodeTexImage'); tex.image = bpy.data.images.load(image_path); tex.interpolation = 'Cubic'
    g.links.new(tex.outputs['Color'], out.inputs['base'])
    if rough_dark is None:
        out.inputs['rough'].default_value = rough
    else:
        mr = g.nodes.new('ShaderNodeMapRange')
        g.links.new(tex.outputs['Color'], mr.inputs['Value'])
        mr.inputs['To Min'].default_value = rough_dark; mr.inputs['To Max'].default_value = rough
        g.links.new(mr.outputs['Result'], out.inputs['rough'])
    out.inputs['metal'].default_value = metal
    out.inputs['height'].default_value = 0.0
    ch = m.node_tree.nodes.new('ShaderNodeGroup'); ch.node_tree = g; ch.name = 'channels'
    bsdf = m.node_tree.nodes['Principled BSDF']
    m.node_tree.links.new(ch.outputs['base'], bsdf.inputs['Base Color'])
    m.node_tree.links.new(ch.outputs['rough'], bsdf.inputs['Roughness'])
    return m

def quad(name, corners, uv=((0, 0), (1, 0), (1, 1), (0, 1))):
    """A single quad (corners counter-clockwise seen from its front) with
    given UVs: the carrier for a printed label in the bake source."""
    bm = bmesh.new()
    vs = [bm.verts.new(c) for c in corners]
    f = bm.faces.new(vs)
    lay = bm.loops.layers.uv.new('UVMap')
    for l, t in zip(f.loops, uv): l[lay].uv = t
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    ob = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(ob)
    return ob

def planar_uv(ob, origin, u_axis, v_axis, size):
    """Give a mesh UVs by projecting onto a plane: uv = ((p-origin).u, (p-origin).v)/size."""
    me = ob.data
    if not me.uv_layers: me.uv_layers.new(name='UVMap')
    lay = me.uv_layers.active.data
    o, U, V = Vector(origin), Vector(u_axis), Vector(v_axis)
    for poly in me.polygons:
        for li in poly.loop_indices:
            p = me.vertices[me.loops[li].vertex_index].co - o
            lay[li].uv = (p.dot(U) / size[0], p.dot(V) / size[1])

def uv_hero(ob, pick, frac, origin, u_axis, v_axis, size, rows=False):
    """Smart-project ob into the strip u in [frac, 1], then map the faces
    for which pick(face_center, normal) is true by a planar projection
    into [0, frac) x [0, 1]: a sign face or label gets most of the texels.
    The projection rectangle (origin, axes, size in metres) must cover them."""
    uv_unwrap(ob, 0.008)
    me = ob.data; lay = me.uv_layers.active.data
    for poly in me.polygons:
        for li in poly.loop_indices:
            u, v = lay[li].uv
            lay[li].uv = (u, frac + (1 - frac) * v) if rows else (frac + (1 - frac) * u, v)
    o, U, V = Vector(origin), Vector(u_axis), Vector(v_axis)
    pad = 0.01
    for poly in me.polygons:
        if not pick(poly.center, poly.normal): continue
        for li in poly.loop_indices:
            p = me.vertices[me.loops[li].vertex_index].co - o
            u = min(max(p.dot(U) / size[0], 0), 1); v = min(max(p.dot(V) / size[1], 0), 1)
            lay[li].uv = (pad + u * (1 - 2 * pad), pad + v * (frac - 2 * pad)) if rows else (pad + u * (frac - 2 * pad), pad + v * (1 - 2 * pad))

def glass_material(name, color, alpha, rough=0.05):
    """Untextured see-through material: exported as glTF BLEND, which Warp
    draws in its sorted forward pass (never baked)."""
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value = color
    b.inputs['Alpha'].default_value = alpha
    b.inputs['Roughness'].default_value = rough
    try: m.surface_render_method = 'BLENDED'
    except Exception: m.blend_method = 'BLEND'
    return m

def export_with(ob, extra, path):
    """Export ob (baked) plus extra objects (glass) as one GLB."""
    bpy.ops.object.select_all(action='DESELECT')
    for o in [ob] + list(extra): o.select_set(True)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.export_scene.gltf(filepath=path, use_selection=True, export_format='GLB',
        export_yup=True, export_apply=True, export_texcoords=True, export_normals=True,
        export_tangents=False, export_image_format='JPEG', export_jpeg_quality=88)
    set_material_extras(path, {'warpPreserveShading': True})

def bake_levels(name, build, outdir, sizes=(1024, 512, 256), extra=None):
    """The usual main(): build(0, True) is the material-carrying source,
    build(d, False) each level; bake, export NAME_lod{d}.glb. extra(d)
    may return unbaked objects (glass) exported with that level."""
    os.makedirs(outdir, exist_ok=True)
    hi = build(0, True); hi.name = name + '_source'
    for d in range(len(sizes)):
        lo = build(d, False); lo.name = f'{name}_lod{d}'
        uv_unwrap(lo, 0.006)
        maps = bake(lo, hi, sizes[d], None)
        export_material(lo, maps, outdir, f'{name}_lod{d}')
        path = os.path.join(outdir, f'{name}_lod{d}.glb')
        more = extra(d) if extra else []
        if more: export_with(lo, more, path)
        else: export_glb(lo, path)
        print(f'{name} lod{d}: {len(lo.data.polygons)} faces', flush=True)
        lo.hide_render = True; lo.hide_set(True)
        for o in more: o.hide_render = True; o.hide_set(True)
    hi.hide_render = True; hi.hide_set(True)

def box_mesh(name, size, at, rot=None):
    """A plain box mesh object (size full extents, at its centre), optionally
    turned by a 3x3/4x4 Matrix about its centre."""
    bm = bmesh.new(); r = bmesh.ops.create_cube(bm, size=1.0)
    m = Matrix.Translation(Vector(at))
    if rot is not None: m = m @ rot.to_4x4()
    transform(bm, r['verts'], m @ Matrix.Diagonal((*size, 1)))
    return obj_from_bmesh(name, bm, 30)

def paint(objs, mat):
    for o in objs:
        o.data.materials.clear(); o.data.materials.append(mat)
    return objs
