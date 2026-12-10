"""Side-by-side of a reference photo crop and the model rendered in Warp at
a matching pose (lavapipe works). Build view_model first:
cargo build --release -p assets --example view_model
python3 compare.py MODEL.glb PHOTO.jpg x0,y0,x1,y1 YAW PITCH OUT.jpg [fx0,fy0,fx1,fy1]"""
import sys, subprocess, os
from PIL import Image, ImageChops
model, photo, box, yaw, pitch, out = sys.argv[1:7]
# Optional: a sub-rectangle of the framed render, as fractions x0,y0,x1,y1.
sub = [float(v) for v in sys.argv[7].split(',')] if len(sys.argv) > 7 else None
box = [int(v) for v in box.split(',')]
ref = Image.open(photo).convert('RGB').crop(box)
H = 720
ref = ref.resize((round(ref.width * H / ref.height), H), Image.LANCZOS)
env = dict(os.environ, VK_ICD_FILENAMES='/usr/share/vulkan/icd.d/lvp_icd.json', KERN_ADAPTER='software')
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), *['..'] * 6))
vm = os.environ.get('VIEW_MODEL', os.path.join(ROOT, 'target', 'release', 'examples', 'view_model'))
tmp = out + '.render.png'
subprocess.run([vm, model, '--out', tmp, '--yaw', yaw, '--pitch', pitch, '--fov', '20', '--width', '1800' if sub else '900', '--height', '1800' if sub else '900'], env=env, check=True, capture_output=True)
r = Image.open(tmp).convert('RGB')
# The bounding sphere fills 1/1.15 of the view height, centred: crop to it.
side = round(r.height / 1.15 * 1.04)
c = (r.width // 2, r.height // 2)
r = r.crop((c[0] - side // 2, c[1] - side // 2, c[0] + side // 2, c[1] + side // 2))
if sub:
    r = r.crop((round(sub[0] * r.width), round(sub[1] * r.height), round(sub[2] * r.width), round(sub[3] * r.height)))
r = r.resize((round(r.width * H / r.height), H), Image.LANCZOS)
W = Image.new('RGB', (ref.width + r.width + 16, H), (24, 24, 24))
W.paste(ref, (0, 0)); W.paste(r, (ref.width + 16, 0))
W.save(out, quality=88)
os.remove(tmp)
print(out, W.size)
