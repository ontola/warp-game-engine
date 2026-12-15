"""Write grouped Warp vegetation as binary glTF, with shared mesh and texture data."""
from dataclasses import dataclass
import json
import math
import struct


@dataclass(frozen=True)
class Material:
    color: tuple
    two_sided: bool = False
    roughness: float = .91
    plate: float | None = None
    atlas: tuple | None = None
    leaf_wind: bytes | None = None


def scale(a, k):
    return tuple(x * k for x in a)


def unit(a):
    return scale(a, 1/math.hypot(*a))


class Geometry:
    def __init__(self):
        self.groups = {}
        self.uvs = {}
        self.materials = {}

    def patch(self, tone, points, normals, triangles, uvs=None):
        p, n, ix = self.groups.setdefault(tone, ([], [], []))
        start = len(p)
        p.extend(points)
        n.extend(normals)
        if uvs is not None:
            self.uvs.setdefault(tone, []).extend(uvs)
        ix.extend(start + i for triangle in triangles for i in triangle)


class Model:
    def __init__(self, materials=None):
        self.materials = dict(materials or {})
        self.meshes = []
        self.nodes = []

    def part(self, geometry):
        self.materials.update(geometry.materials)
        self.meshes.append(geometry)
        return len(self.meshes)-1

    def place(self, part, at, yaw=0, pitch=0, roll=0, size=(1,1,1)):
        # In shoot space +Z follows the branch and +Y faces its leaves upwards.
        # Compose rotations about local Y, -X and Z. TRS stores each repeated
        # sprig's rotation in four components and preserves orthogonal axes.
        sy, cy = math.sin(yaw/2), math.cos(yaw/2)
        sp, cp = math.sin(pitch/2), math.cos(pitch/2)
        sr, cr = math.sin(roll/2), math.cos(roll/2)
        q = (-cy*sp*cr + sy*cp*sr, sy*cp*cr + cy*sp*sr,
             sy*sp*cr + cy*cp*sr, cy*cp*cr - sy*sp*sr)
        self.nodes.append({"mesh":part, "translation":[round(v,4) for v in at],
                           "rotation":[round(v,6) for v in q], "scale":[round(v,4) for v in size]})

    def save(self, path, size=(1,1,1), vegetation=None):
        # Repeated nodes reference one mesh in the file.
        blob, views, accessors, meshes, tones = bytearray(), [], [], [], []
        def accessor(rows, fmt, component, shape, bounds=False):
            blob.extend(bytes(-len(blob)%4))
            start = len(blob)
            item = struct.Struct("<"+fmt)
            for row in rows:
                blob.extend(item.pack(*row))
            views.append({"buffer":0,"byteOffset":start,"byteLength":len(blob)-start})
            a = {"bufferView":len(views)-1,"componentType":component,"count":len(rows),"type":shape}
            if bounds:
                a.update(min=list(map(min,zip(*rows))),max=list(map(max,zip(*rows))))
            accessors.append(a)
            return len(accessors)-1
        for geometry in self.meshes:
            prims = []
            for tone,(pts,norms,ix) in geometry.groups.items():
                if tone not in tones:
                    tones.append(tone)
                # Fixed-grid positions and quantized normals still use the standard
                # float attributes supported by the browser and native glTF loader.
                pos = [tuple(round(v*256)/256 for v in p) for p in pts]
                normal = [tuple(round(v,6) for v in unit(tuple(round(c*16)/16 for c in n))) for n in norms]
                attr = {"POSITION":accessor(pos,"3f",5126,"VEC3",True), "NORMAL":accessor(normal,"3f",5126,"VEC3")}
                if tone in geometry.uvs:
                    attr["TEXCOORD_0"] = accessor([tuple(round(v,5) for v in uv) for uv in geometry.uvs[tone]],"2f",5126,"VEC2")
                idx = accessor([(i,) for i in ix],"H",5123,"SCALAR")
                prims.append({"attributes":attr,"indices":idx,"material":tones.index(tone)})
            meshes.append({"primitives":prims})
        mats, images, textures = [], [], []
        image_ids, texture_ids = {}, {}

        def embed(name, png):
            key = name, png
            if key not in image_ids:
                blob.extend(bytes(-len(blob)%4))
                views.append({"buffer":0,"byteOffset":len(blob),"byteLength":len(png)})
                blob.extend(png)
                image_ids[key] = len(images)
                images.append({"name":name,"mimeType":"image/png","bufferView":len(views)-1})
            return image_ids[key]


        for t in tones:
            spec = self.materials[t]
            pbr = {"baseColorFactor":[*spec.color, 1], "roughnessFactor":spec.roughness, "metallicFactor":0}
            material = {"name":t, "doubleSided":spec.two_sided, "pbrMetallicRoughness":pbr}
            mats.append(material)
            if spec.plate is not None:
                material["extras"] = {"warpBark":spec.plate}
            if spec.atlas is None:
                if spec.leaf_wind is not None:
                    raise ValueError(f"{t}: leaf wind needs a foliage atlas")
                continue
            name, png = spec.atlas
            image = embed(name, png)
            if image not in texture_ids:
                texture_ids[image] = len(textures)
                textures.append({"source": image})
            pbr["baseColorTexture"] = {"index": texture_ids[image]}
            material.update(doubleSided=True, alphaMode="MASK", alphaCutoff=.5, extras={"warpThinFoliage":True})
            # A linear data image, indexed directly rather than a glTF normal texture.
            if spec.leaf_wind is not None:
                material["extras"]["warpLeafWind"] = embed(name + " wind", spec.leaf_wind)
        doc = {"asset":{"version":"2.0","generator":"Warp plant_glb.py"},"scene":0,
               "scenes":[{"nodes":[len(self.nodes)]}],
               "nodes":[*self.nodes,{"children":list(range(len(self.nodes))),"scale":size}],"meshes":meshes,
               "bufferViews":views,"accessors":accessors,"materials":mats,"buffers":[{"byteLength":len(blob)}]}
        if images:
            doc.update(images=images, textures=textures)
        if vegetation:
            doc["asset"]["generator"] = "Warp Vegetation / bake_woodland_tree"
            doc["asset"]["extras"] = {"warpVegetation": vegetation}
        head = json.dumps(doc,separators=(",",":")).encode()
        head += b" " * (-len(head)%4)
        blob.extend(bytes(-len(blob)%4))
        chunks = struct.pack("<I4s",len(head),b"JSON")+head+struct.pack("<I4s",len(blob),b"BIN\0")+blob
        path.write_bytes(struct.pack("<4sII",b"glTF",2,12+len(chunks))+chunks)
