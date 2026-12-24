"""Bake the scanned Poly Haven props (CC0, shipped with Sideways) into
Downhill Rush's own small models: one glb per rock, fern and stump, with
fewer triangles and the texture maps kept.

    pip install bpy
    python3 games/downhill-rush/tools/scan_props.py

Rocks come grey (the mountains) and as warm sandstone (the desert). They are scaled so their widest half-width is 1 m (the game sizes them to
an obstacle's radius) and sit a fifth of their height below the origin, so
they look bedded in on a slope. Ferns keep their real size.
"""

import os
import sys

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
GAME = os.path.dirname(HERE)
SRC = os.path.join(GAME, "..", "sideways", "assets", "props")
OUT = os.path.join(GAME, "assets", "props")

# (source, node prefix, out name, triangle target, normalise)
JOBS = [
    ("rock_moss_set_01", "rock_moss_set_01_rock", "rock", 2400, True),
    ("rock_moss_set_01", "rock_moss_set_01_rock", "sandrock", 2400, True),
    ("fern_02", "fern_02_", "fern", 0, False),
    ("tree_stump_01", "tree_stump_01", "stump", 3000, False),
]


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def tris(obj):
    return sum(len(p.vertices) - 2 for p in obj.data.polygons)


def warm_rock():
    """The desert's rock: the scan's own sandstone, a little redder."""
    import numpy as np

    for img in bpy.data.images:
        if "diff" not in img.name:
            continue
        px = np.empty(len(img.pixels), dtype=np.float32)
        img.pixels.foreach_get(px)
        rgba = px.reshape(-1, 4)
        lum = rgba[:, :3] @ np.array([0.3, 0.59, 0.11], dtype=np.float32)
        rgba[:, :3] = (rgba[:, :3] * 0.5 + lum[:, None] * np.array([0.75, 0.5, 0.33], dtype=np.float32)) * 1.3
        img.pixels.foreach_set(rgba.reshape(-1))
        img.update()


def grey_rock():
    """The scan is a brown, mossy sandstone; the mountain's rock is grey
    granite with a little lichen, so most of the colour goes."""
    import numpy as np

    for img in bpy.data.images:
        if "diff" not in img.name:
            continue
        px = np.empty(len(img.pixels), dtype=np.float32)
        img.pixels.foreach_get(px)
        rgba = px.reshape(-1, 4)
        lum = rgba[:, :3] @ np.array([0.3, 0.59, 0.11], dtype=np.float32)
        rgba[:, :3] = (rgba[:, :3] * 0.35 + lum[:, None] * 0.65) * 1.15
        img.pixels.foreach_set(rgba.reshape(-1))
        img.update()


def bake(src, prefix, name, target, normalise):
    clear()
    bpy.ops.import_scene.gltf(filepath=os.path.join(SRC, src, f"{src}.gltf"))
    if name == "rock":
        grey_rock()
    if name == "sandrock":
        warm_rock()
    parts = sorted([o for o in bpy.context.scene.objects if o.type == "MESH" and o.name.startswith(prefix)], key=lambda o: o.name)
    for i, obj in enumerate(parts):
        for o in bpy.context.scene.objects:
            o.select_set(False)
        obj.select_set(True)
        bpy.context.view_layer.objects.active = obj
        obj.parent = None
        bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
        before = tris(obj)
        if target and before > target:
            mod = obj.modifiers.new("decimate", "DECIMATE")
            mod.ratio = target / before
            bpy.ops.object.modifier_apply(modifier=mod.name)
        xs = [v.co.x for v in obj.data.vertices]
        ys = [v.co.y for v in obj.data.vertices]
        zs = [v.co.z for v in obj.data.vertices]
        # Blender is Z up; the glTF exporter turns it to Y up.
        cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
        lo, hi = min(zs), max(zs)
        k = 1.0
        if normalise:
            k = 1.0 / max(max(xs) - min(xs), max(ys) - min(ys)) * 2.0
        sink = (hi - lo) * 0.2 if normalise else 0.0
        for v in obj.data.vertices:
            v.co.x = (v.co.x - cx) * k
            v.co.y = (v.co.y - cy) * k
            v.co.z = (v.co.z - lo - sink) * k
        obj.data.update()
        path = os.path.join(OUT, f"{name}-{i}.glb")
        bpy.ops.export_scene.gltf(filepath=path, use_selection=True, export_format="GLB", export_image_format="JPEG"
                                  if name != "fern" else "AUTO", export_jpeg_quality=85, export_apply=True)
        print(f"{path}: {before} -> {tris(obj)} triangles, x{k:.2f}")


def main():
    os.makedirs(OUT, exist_ok=True)
    for job in JOBS:
        bake(*job)


if __name__ == "__main__":
    sys.exit(main())
