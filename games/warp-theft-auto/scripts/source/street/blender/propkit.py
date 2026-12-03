"""Shared helpers for procedural props: build per detail level, bake PBR from
the detail-0 source, export one glTF per level. Blender 5.x as a module."""
import math, os
import bpy, bmesh
import numpy as np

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
