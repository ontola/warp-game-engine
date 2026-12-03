"""Bake the Forma-modelled street props into assets/street.

Each prop is a Forma-Pipe script in source/street/NAME.forma
(https://github.com/wrong-nebula/forma, tested with forma 0.4.4). Forma
evaluates it into watertight solids and writes a glTF; this script then
welds vertices, drops the unused texture coordinates, groups triangles by
material and writes the same compact texture-free layout as bake_street.py.

Forma models are Z-up with the front facing -Y. Its glTF export turns that
into Y-up with the front facing +Z, the direction Luau passes as yaw.

Materials whose name ends in _glass become sorted see-through glass.

    python games/warp-theft-auto/scripts/bake_street_forma.py --forma PATH/TO/forma
    python games/warp-theft-auto/scripts/bake_street_forma.py --forma PATH --check
"""
import argparse
import gzip
import json
import os
import struct
import subprocess
import tempfile
from pathlib import Path

from mesh_glb import glb

HERE = Path(__file__).resolve().parent
SOURCE = HERE / 'source' / 'street'
ROOT = HERE.parents[0] / 'assets' / 'street'
COMPONENTS = {5121: 'B', 5123: 'H', 5125: 'I', 5126: 'f'}
WIDTH = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3}


class Group:
    def __init__(self):
        self.points, self.normals, self.indices, self.vertices = [], [], [], {}

    def vertex(self, point, normal):
        key = (point, normal)
        index = self.vertices.get(key)
        if index is None:
            index = self.vertices[key] = len(self.points)
            self.points.append(key[0])
            self.normals.append(key[1])
        return index


def morton(tri):
    code = 0
    centre = [sum(corner[0][k] for corner in tri) / 3 for k in range(3)]
    q = [min(1023, max(0, int((c + 8.0) * 64))) for c in centre]
    for bit in range(10):
        for k in range(3):
            code |= ((q[k] >> bit) & 1) << (3*bit + k)
    return code


def read_glb(blob):
    length = struct.unpack_from('<I', blob, 12)[0]
    doc = json.loads(blob[20:20+length])
    data = blob[20+length+8:]

    def accessor(index):
        acc = doc['accessors'][index]
        view = doc['bufferViews'][acc['bufferView']]
        width = WIDTH[acc['type']]
        fmt = '<' + COMPONENTS[acc['componentType']] * width
        step = view.get('byteStride') or struct.calcsize(fmt)
        start = view.get('byteOffset', 0) + acc.get('byteOffset', 0)
        return [struct.unpack_from(fmt, data, start + i*step) for i in range(acc['count'])]
    return doc, accessor


def material(source):
    pbr = source['pbrMetallicRoughness']
    out = {'name': source['name'], 'pbrMetallicRoughness': {
        'baseColorFactor': [round(c, 4) for c in pbr['baseColorFactor']],
        'roughnessFactor': round(pbr.get('roughnessFactor', 1), 4),
        'metallicFactor': round(pbr.get('metallicFactor', 1), 4)}}
    if source['name'].endswith('_glass'):
        out['pbrMetallicRoughness']['baseColorFactor'][3] = 0.28
        out['alphaMode'] = 'BLEND'
        out['doubleSided'] = True
    return out


def bake(forma, script):
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / 'prop.glb'
        subprocess.run([forma, 'eval', '--strict', '--scene', '--out', str(out)],
                       input=script.read_bytes(), check=True, stdout=subprocess.DEVNULL)
        doc, accessor = read_glb(out.read_bytes())
    groups, materials, triangles = {}, [], {}
    for node in doc['nodes']:
        assert not any(k in node for k in ('matrix', 'translation', 'rotation', 'scale')), node
        for prim in doc['meshes'][node['mesh']]['primitives']:
            mat = material(doc['materials'][prim['material']])
            if mat['name'] not in groups:
                groups[mat['name']] = Group()
                triangles[mat['name']] = []
                materials.append(mat)
            points = accessor(prim['attributes']['POSITION'])
            normals = accessor(prim['attributes']['NORMAL'])
            corners = [(tuple(round(c, 4) for c in p), tuple(round(c, 5) for c in n))
                       for p, n in zip(points, normals)]
            indices = [i for (i,) in accessor(prim['indices'])]
            for k in range(0, len(indices), 3):
                tri = [corners[i] for i in indices[k:k+3]]
                first = tri.index(min(tri))
                triangles[mat['name']].append(tuple(tri[first:] + tri[:first]))
    # Forma's booleans emit the same triangles in a varying order from run
    # to run. Sorting them (winding kept) makes the bake reproducible. The
    # sort key is the Morton code of the centroid so neighbours stay together:
    # in plain lexicographic order the cluster cook lost most of the STOP
    # legend's faces (render::cluster is sensitive to triangle order).
    for name, group in groups.items():
        for tri in sorted(triangles[name], key=lambda t: (morton(t), t)):
            group.indices.extend(group.vertex(*corner) for corner in tri)
        assert len(group.points) < 65536
    return glb(groups, materials, 'Port Meridian street furniture (Forma)'), groups


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument('--forma', default=os.environ.get('FORMA', 'forma'), help='forma executable')
    args.add_argument('--check', action='store_true', help='verify the checked-in meshes')
    args.add_argument('names', nargs='*', help='props to bake (default: all)')
    opts = args.parse_args()
    for script in sorted(SOURCE.glob('*.forma')):
        name = script.stem
        if opts.names and name not in opts.names:
            continue
        blob, groups = bake(opts.forma, script)
        path = ROOT / (name + '.glb')
        if opts.check:
            if path.read_bytes() != blob:
                raise SystemExit(f'{name}: generated mesh differs')
        else:
            path.write_bytes(blob)
        tris = sum(len(g.indices)//3 for g in groups.values())
        print(f'{name}: {tris} triangles, {len(blob)} bytes, {len(gzip.compress(blob, mtime=0))} gzipped')


if __name__ == '__main__':
    main()
