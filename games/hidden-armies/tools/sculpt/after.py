"""What follows the bake: python after.py low|art [names...] (no names: all).

low: assets/pieces/NAME_low.glb, the phone's figures: a third of the
     triangles and half-size maps from the same bake.
art: phone/art/NAME.webp, each figure as a bust for the phone's shields.
slabs: phone/art/slabs.jpg and stone.jpg, the phone's board and backdrop."""
import glob, math, os, sys
import bpy
from mathutils import Vector
import kit

HERE = os.path.dirname(os.path.abspath(__file__)); GAME = os.path.join(HERE, '..', '..'); PIECES = os.path.join(GAME, 'assets', 'pieces')
# The bust each shield shows: middle height, width, and the camera's bearing.
BUST = dict(dragon=(1.66, 0.86, 50), knight=(1.72, 0.98, 24), captain=(1.78, 1.02, 24), soldier=(1.70, 0.98, 24), wizard=(1.72, 1.00, 24),
            sapper=(1.66, 0.98, 24), scout=(1.66, 0.98, 24), spy=(1.36, 1.05, 24), bearer=(1.72, 1.02, 24), trap=(0.72, 1.45, 24), crown=(0.98, 1.10, 18))


def load(path):
    kit.reset()
    bpy.ops.import_scene.gltf(filepath=path)
    return [o for o in bpy.context.scene.objects if o.type == 'MESH']


def low(name, budget=3600, size=512):
    objs = load(os.path.join(PIECES, name + '.glb'))
    for o in objs:
        # Weld the glTF's split corners first, or every seam opens.
        kit.active(o); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
        bpy.ops.mesh.remove_doubles(threshold=1e-5); bpy.ops.object.mode_set(mode='OBJECT')
        kit.mod(o, 'DECIMATE', ratio=min(1, budget / kit.tris(o)), use_collapse_triangulate=True)
        o.data.shade_smooth()
    for i in bpy.data.images:
        if i.size[0] > size: i.scale(size, size)
    path = os.path.join(PIECES, name + '_low.glb'); kit.export(objs, path, 82)
    print(f'{name}_low: {sum(map(kit.tris, objs))} triangles, {os.path.getsize(path) // 1024} KB', flush=True)


def art(name):
    kind = name.split('_')[0]; z, wide, turn = BUST[kind]
    load(os.path.join(PIECES, name + '.glb')); s = bpy.context.scene
    # Imported figures face Blender's -Y or +Y as the exporter left them: +Y.
    a = math.radians(turn); far = 6.0; look = Vector((0, 0.34 if kind == 'dragon' else 0, z - wide * 0.20)); at = look + Vector((math.sin(a) * far, math.cos(a) * far, 0.5))
    c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); s.collection.objects.link(c); s.camera = c
    c.location = at; c.rotation_euler = (look - at).to_track_quat('-Z', 'Y').to_euler(); c.data.angle = 2 * math.atan(wide * 0.88 * 1.18 / 2 / far)
    for e, col, d in ((5.0, (1, 0.86, 0.68), (0.75, -0.8, -0.65)), (3.2, (0.6, 0.75, 1), (-0.9, 0.55, -0.35))):
        l = bpy.data.objects.new('l', bpy.data.lights.new('l', 'SUN')); l.data.energy = e; l.data.color = col; l.data.angle = 0.1
        l.rotation_euler = Vector(d).to_track_quat('-Z', 'Y').to_euler(); s.collection.objects.link(l)
    w = bpy.data.worlds.new('w'); s.world = w; w.use_nodes = True
    w.node_tree.nodes['Background'].inputs[0].default_value = (0.55, 0.52, 0.5, 1); w.node_tree.nodes['Background'].inputs[1].default_value = 0.7
    s.cycles.samples = 48; s.render.film_transparent = True; s.view_settings.view_transform = 'AgX'; s.view_settings.look = 'AgX - Medium High Contrast'
    s.render.resolution_x, s.render.resolution_y = 176, 208
    s.render.image_settings.file_format = 'PNG'; s.render.image_settings.color_mode = 'RGBA'; s.render.filepath = f'/tmp/art_{name}.png'
    bpy.ops.render.render(write_still=True)
    from PIL import Image
    out = os.path.join(GAME, 'phone', 'art'); os.makedirs(out, exist_ok=True)
    Image.open(s.render.filepath).save(os.path.join(out, name + '.webp'), quality=86, method=6)
    print(name, os.path.getsize(os.path.join(out, name + '.webp')), flush=True)


def slabs():
    import numpy as np
    from PIL import Image, ImageFilter
    rng = np.random.default_rng(4)
    def fbm(n, octaves, seed):
        r = np.random.default_rng(seed); out = np.zeros((n, n), np.float32); amp = 1.0
        for o in range(octaves):
            k = 3 * 2 ** o; g = np.asarray(Image.fromarray(r.random((k, k), np.float32)).resize((n, n), Image.BICUBIC)); out += g * amp; amp *= 0.55
        return (out - out.mean()) / out.std()
    n, c = 768, 96
    a, warp, fine = fbm(n, 5, 1), fbm(n, 4, 2), fbm(n, 8, 3)
    img = np.zeros((n, n, 3), np.float32)
    for y in range(8):
        for x in range(8):
            pale = (x + y) % 2 == 0; tone = rng.normal(0, 0.035); s = np.s_[y * c:(y + 1) * c, x * c:(x + 1) * c]
            # Each slab is cut from another place in the stone.
            oy, ox = rng.integers(0, n - c, 2); t = np.s_[oy:oy + c, ox:ox + c]
            vein = np.exp(-np.abs(warp[t] + 0.35 * fine[t] - rng.normal(0, 0.4)) * 16)[..., None]
            base = np.array([0.60, 0.545, 0.46] if pale else [0.215, 0.225, 0.25], np.float32) * (1 + tone + 0.07 * a[t] + 0.05 * fine[t])[..., None]
            img[s] = base * (1 - 0.35 * vein) + vein * 0.35 * np.array([0.36, 0.30, 0.24] if pale else [0.52, 0.53, 0.55], np.float32)
    out = os.path.join(GAME, 'phone', 'art'); os.makedirs(out, exist_ok=True)
    Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8)).save(os.path.join(out, 'slabs.jpg'), quality=82)
    # The backdrop: dark masonry in courses.
    m = 512; g, f = fbm(m, 6, 7), fbm(m, 8, 8); wall = np.zeros((m, m), np.float32)
    for r in range(8):
        x = -int(rng.integers(0, 60))
        while x < m:
            w = int(rng.integers(90, 170)); x0, x1 = max(x, 0), min(x + w, m)
            if m - x1 < 40: x1 = m
            if x1 > x0:
                b = np.zeros((64, x1 - x0), np.float32) + 0.17 + rng.normal(0, 0.018)
                b[:3] *= 1.35; b[:, :2] *= 1.15; b[-4:] *= 0.35; b[:, -4:] *= 0.4
                wall[r * 64:(r + 1) * 64, x0:x1] = b
            x = x1 if x1 > x0 else x + w
    wall = wall * (1 + 0.16 * f + 0.10 * g)
    rgb = wall[..., None] * np.array([1.0, 0.90, 0.78], np.float32)
    Image.fromarray((np.clip(rgb, 0, 1) * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.6)).save(os.path.join(out, 'stone.jpg'), quality=78)
    print('slabs')


if __name__ == '__main__':
    what, names = sys.argv[1], sys.argv[2:]
    if what == 'slabs': slabs()
    else:
        names = names or sorted(os.path.basename(p)[:-4] for p in glob.glob(os.path.join(PIECES, '*.glb')) if not p.endswith('_low.glb') and not (what == 'art' and 'bearer' in p))
        for n in names: dict(low=low, art=art)[what](n)
