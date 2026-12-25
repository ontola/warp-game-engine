"""Splits the standing goose, so its head can turn and its feet tread: neck.py.

Reads assets/goose/stand.glb as goose.py bakes it (the whole bird) and writes
body.glb (from the thighs up to the scarf), head.glb (neck and head, its
origin in the scarf, where the neck turns: `NECK` in lib/pieces) and leg.glb
(the left leg, its origin in the hip: `HIP`; the right one is its mirror). The
parts keep a little of each other under the scarf and in the down, so no gap
shows. Needs only numpy."""
import json, os, struct
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, '../../assets/goose')
NECK = np.array([0, 0.60, -0.197])
HIP = np.array([-0.085, 0.205, 0.015])


def read(path):
    raw = open(path, 'rb').read()
    n = struct.unpack('<I', raw[12:16])[0]
    return json.loads(raw[20:20 + n]), raw[28 + n:]


def write(path, doc, blobs):
    doc, data = json.loads(json.dumps(doc)), b''
    for view, blob in zip(doc['bufferViews'], blobs):
        view['byteOffset'], view['byteLength'] = len(data), len(blob)
        data += blob + b'\0' * (-len(blob) % 4)
    doc['buffers'] = [{'byteLength': len(data)}]
    text = json.dumps(doc, separators=(',', ':')).encode()
    text += b' ' * (-len(text) % 4)
    with open(path, 'wb') as f:
        f.write(struct.pack('<4sII', b'glTF', 2, 28 + len(text) + len(data)))
        f.write(struct.pack('<I4s', len(text), b'JSON') + text + struct.pack('<I4s', len(data), b'BIN\0') + data)


doc, data = read(os.path.join(OUT, 'stand.glb'))
blobs = [data[v.get('byteOffset', 0):][:v['byteLength']] for v in doc['bufferViews']]
pos, nor = (np.frombuffer(blobs[k], '<f4').reshape(-1, 3) for k in (0, 1))
uv, tri = np.frombuffer(blobs[2], '<f4').reshape(-1, 2), np.frombuffer(blobs[3], '<u2').reshape(-1, 3)
mid = pos[tri].mean(axis=1)
neck = (mid[:, 2] < -0.08) & (np.abs(mid[:, 0]) < 0.10)
shin = mid[:, 1] < 0.168
thigh = (np.hypot(np.abs(mid[:, 0]) + HIP[0], mid[:, 2] - HIP[2]) < 0.032) & (mid[:, 1] < 0.215)
for name, keep, origin in (('body', ~(neck & (mid[:, 1] > 0.640)) & ~shin, 0 * NECK), ('leg', (shin | thigh) & (mid[:, 0] < 0), HIP), ('head', neck & (mid[:, 1] > 0.575), NECK)):
    used, index = np.unique(tri[keep], return_inverse=True)
    p = (pos[used] - origin).astype('<f4')
    part = json.loads(json.dumps(doc))
    part['nodes'][0]['name'] = name
    for k in range(3): part['accessors'][k]['count'] = len(used)
    part['accessors'][0].update(min=p.min(0).tolist(), max=p.max(0).tolist())
    part['accessors'][3]['count'] = index.size
    write(os.path.join(OUT, name + '.glb'), part, [p.tobytes(), nor[used].tobytes(), uv[used].tobytes(), index.astype('<u2').tobytes()] + blobs[4:])
    print(name, len(used), 'vertices', index.size // 3, 'triangles')
