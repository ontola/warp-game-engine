"""Cook the Harbor Wagon's factory wheel from the retained CC0 Innerscene estate."""
import argparse
from collections import Counter
import gzip
import json
import math
from pathlib import Path
import sys

from mesh_glb import mesh_data
from split_sedan import wreck_descriptor

GAME = Path(__file__).resolve().parents[1]
CARS = GAME / "assets/cars"
sys.path.insert(0, str(GAME.parents[1] / "engine/tools"))
from vehicle_body import SourcePrimitive, bounds, norm, read_nodes

TYRE = "Original tyre carcass and shaped sidewalls"
# Keep one complete wheel. The source's tread blocks and small separate ridges
# are below a pixel at driving distance. Round surfaces share angular samples.
PIECES = {
    TYRE: ("Tire", 32, 1),
    "Cast swept alloy spoke": ("Body_Alloy", 0, 5),
    "Machined alloy outer rim lip": ("Body_Alloy", 24, 1),
    "Wheel bearing hub": ("Body_Alloy", 16, 1),
    "Wheel hex lug": ("Steel", 0, 5),
    "Visible brake disc": ("Steel", 24, 1),
    "Deep wheel barrel inner lip": ("Steel", 16, 1),
}
FINISH = {
    "Tire": ((.029, .032, .033), .84, 0),
    "Body_Alloy": ((.39, .42, .43), .39, .68),
    "Steel": ((.13, .145, .15), .59, .70),
}


def cook():
    source = GAME / "scripts/source/innerscene-estate.glb.gz"
    pieces = []
    for part in read_nodes(gzip.decompress(source.read_bytes())):
        name = part.name.partition(".")[0]
        if name in PIECES and part.points[0][0] < 0 and part.points[0][2] > 0:
            pieces.append((name, part))
    if Counter(name for name, _ in pieces) != {name: row[2] for name, row in PIECES.items()}:
        raise ValueError("Factory wheel parts changed in the source estate")
    tyre = next(part for name, part in pieces if name == TYRE)
    (cx, cy, cz) = [(.5 * (a + b)) for a, b in bounds(tyre.points)]
    radial_scale = .331 / max(math.hypot(x - cx, y - cy) for x, y, _ in tyre.points)
    # The shaft points along local X. Fit the outer lug face within the road
    # wheel's 118 mm half-width and retain the taller sidewall of the estate.
    axial_scale = .118 / max(z - cz for _, part in pieces for _, _, z in part.points)
    groups = {name: SourcePrimitive(name, name, [], [], []) for name in FINISH}
    for name, part in pieces:
        material, sectors, _ = PIECES[name]
        group = groups[material]
        remap = []
        angular_slices = []
        vertices = {}
        for (x, y, z), (nx, ny, nz) in zip(part.points, part.normals):
            x, y = x - cx, y - cy
            if sectors:
                angle = math.atan2(y, x)
                # Equal radial slices can straddle a rounding tie after the
                # source's float transforms. Snap them consistently on all rings.
                sector = math.floor(round(angle * sectors / math.tau, 4) + .5)
                angular_slices.append(sector % sectors)
                snapped = sector * math.tau / sectors
                radius = round(math.hypot(x, y), 5)
                x, y = radius * math.cos(snapped), radius * math.sin(snapped)
                c, s = math.cos(snapped - angle), math.sin(snapped - angle)
                nx, ny = nx*c - ny*s, nx*s + ny*c
            point = (round((z - cz) * axial_scale, 5), round(y * radial_scale, 5), round(-x * radial_scale, 5))
            normal = tuple(round(v, 3) for v in norm((nz / axial_scale, ny / radial_scale, -nx / radial_scale)))
            key = point, normal
            if key not in vertices:
                vertices[key] = len(group.points)
                group.points.append(point)
                group.normals.append(normal)
            remap.append(vertices[key])
        for offset in range(0, len(part.indices), 3):
            triangle = part.indices[offset:offset+3]
            if sectors and len({angular_slices[i] for i in triangle}) == 1:
                # A strip collapsed onto a single radial cross section.
                continue
            face = [remap[i] for i in triangle]
            if len({group.points[i] for i in face}) == 3:
                group.indices.extend(face)

    materials = [
        dict(name=name, pbrMetallicRoughness=dict(baseColorFactor=[*color, 1],
             roughnessFactor=rough, metallicFactor=metal))
        for name, (color, rough, metal) in FINISH.items()
    ]
    doc, data = mesh_data(groups, materials, "Warp estate wheel")
    doc["buffers"][0]["uri"] = "wagon-wheel.bin"
    yield CARS / "wagon-wheel.bin", data
    for side in ("right", "left"):
        doc["nodes"] = [{"mesh": 0}]
        if side == "left":
            doc["nodes"][0]["rotation"] = [0, 1, 0, 0]
        yield CARS / f"wagon-wheel-{side}.gltf", (json.dumps(doc, separators=(",", ":")) + "\n").encode()
        yield CARS / f"wagon-wreck-wheel-{side}.gltf", wreck_descriptor(doc)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    for path, content in cook():
        if args.check:
            actual = path.read_bytes()
            if path.suffix == ".gltf":
                actual = actual.replace(b"\r\n", b"\n")
            if actual != content:
                raise SystemExit(f"Rebake {path.name}")
        else:
            path.write_bytes(content)
