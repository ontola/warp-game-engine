"""Pictures for the phone page: python phone.py [goose|oak|map CAPTURE.png].

goose: phone/art/goose.webp, the standing goose in an undyed scarf, and
       scarf.webp, the scarf's outline: the page dyes it the player's colour.
oak:   phone/art/oak.jpg, the planks behind the page.
map:   phone/art/map.webp from the capture scripts/map.json makes."""
import math, os, sys
from goose import *
from mathutils import Vector
from PIL import Image

ART = os.path.join(HERE, '../../phone/art'); GOOSE = os.path.join(HERE, '../../assets/goose/stand.glb')


def goose():
    reset(); bpy.ops.import_scene.gltf(filepath=GOOSE); bird = [o for o in bpy.context.scene.objects if o.type == 'MESH']
    wool = scarf(BODY, 'scarf'); s = bpy.context.scene
    b = wool[0].data.materials[0].node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value = (0.92, 0.92, 0.92, 1); b.inputs['Roughness'].default_value = 0.95
    look = Vector((0, 0.02, 0.50)); at = look + Vector((2.6, 3.0, 0.7)); c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); s.collection.objects.link(c); s.camera = c
    c.location = at; c.rotation_euler = (look - at).to_track_quat('-Z', 'Y').to_euler(); c.data.angle = 2 * math.atan(0.53 / (look - at).length)
    for e, col, d in ((4.6, (1, 0.88, 0.70), (0.35, -0.9, -0.6)), (2.6, (0.62, 0.76, 1), (-0.9, 0.35, -0.3))):
        l = bpy.data.objects.new('l', bpy.data.lights.new('l', 'SUN')); l.data.energy = e; l.data.color = col; l.data.angle = 0.1
        l.rotation_euler = Vector(d).to_track_quat('-Z', 'Y').to_euler(); s.collection.objects.link(l)
    w = bpy.data.worlds.new('w'); s.world = w; w.use_nodes = True; g = w.node_tree.nodes['Background']; g.inputs[0].default_value = (0.6, 0.62, 0.66, 1); g.inputs[1].default_value = 0.6
    s.render.engine = 'CYCLES'; s.cycles.samples = 48; s.render.film_transparent = True; s.view_settings.view_transform = 'AgX'; s.view_settings.look = 'AgX - Medium High Contrast'
    s.render.resolution_x = s.render.resolution_y = 480; s.render.image_settings.file_format = 'PNG'; s.render.image_settings.color_mode = 'RGBA'
    for name, hold in (('goose', False), ('scarf', True)):
        for o in bird: o.is_holdout = hold
        s.render.filepath = f'/tmp/phone_{name}.png'; bpy.ops.render.render(write_still=True)
        Image.open(s.render.filepath).save(f'{ART}/{name}.webp', quality=88, method=6)


def oak():
    rng = np.random.default_rng(8); n = 512; tall = n + 64; planks = 4; img = np.zeros((tall, n, 3), np.float32)
    def noise(w, h): return np.asarray(Image.fromarray(rng.random((h, w), np.float32)).resize((n // planks, tall), Image.BICUBIC))
    for k in range(planks):
        W = n // planks; x = np.arange(W)[None, :] / W; warp = noise(3, 4) * 1.2 + noise(4, 9) * 0.35
        grain = 0.5 + 0.5 * np.sin((x * 9 + warp * 5) * 2 * math.pi * 0.55); fine = noise(W, 20); t = 0.20 + 0.16 * grain + 0.20 * fine + rng.uniform(-0.05, 0.05)
        edge = np.clip(np.minimum(x, 1 - x) * W / 3, 0.15, 1); img[:, k * W:(k + 1) * W] = (t * edge)[..., None] * (0.62, 0.40, 0.235)
    # Fade the extra rows into the top so that it repeats.
    f = np.linspace(0, 1, 64)[:, None, None]; img[:64] = img[:64] * f + img[n:] * (1 - f); img = img[:n]
    Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8)).save(f'{ART}/oak.jpg', quality=84)


def map():
    Image.open(sys.argv[-1]).convert('RGB').resize((720, 720), Image.LANCZOS).save(f'{ART}/map.webp', quality=80, method=6)


if __name__ == '__main__':
    os.makedirs(ART, exist_ok=True); globals()[sys.argv[1]]()
