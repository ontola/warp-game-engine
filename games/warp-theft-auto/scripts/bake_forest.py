"""Group shared Warp Vegetation trees around Port Meridian's collision roots."""
import argparse
from dataclasses import replace
import json
import math
import random
import re
import struct
import sys
import tempfile
from pathlib import Path

GAME = Path(__file__).resolve().parents[1]
OUT = GAME / "assets/plants"
sys.path.insert(0, str(GAME.parents[1] / "engine/tools"))
import woodland
from plant_glb import Geometry, Model
from bake_plants import MATERIALS, between, blade, shoot, soil

SPECIES = {"pine": "pine", "fir": "spruce", "birch": "birch", "street": "broadleaf"}


def planting():
    source = (GAME / "forest.module.luau").read_text()
    number = r"(-?[\d.]+)"
    roots = re.findall(r"\{" + ",".join([number] * 4) + r',"([a-z]+)"\}', source)
    if not roots or any(row[-1] not in SPECIES for row in roots):
        raise ValueError("Unknown or empty forest planting")

    def dimensions(key):
        table = re.search(r"local " + key + r" = \{([^}]+)\}", source).group(1)
        return {kind: float(value) for kind, value in re.findall(r"([a-z]+)=" + number, table)}

    height, radius = dimensions("height"), dimensions("radius")
    return roots, {k: replace(woodland.TREES[name], height=height[k], radius=radius[k])
                   for k, name in SPECIES.items()}


def understory():
    # A fan of arching fern fronds with paired leaflets, lighter at the tips.
    rng = random.Random(865)
    g = Geometry()
    for i in range(4):
        a = i * 2.4
        reach = rng.uniform(.68, 1.08)
        rise = rng.uniform(.48, .85)
        x, z = math.cos(a)*reach, math.sin(a)*reach
        root = (0, -.06, 0)
        bend = (x*.28, rise*.84, z*.28)
        end = (x, rise*.58, z)
        shoot(g, [root,bend,end], [.018,.012,.005], 3, "deep leaf")
        for j in range(4):
            t = (j+.35)/4
            leaf = between(bend,end,t)
            for hand in [-1,1]:
                direction = a+hand*(1.18-.64*t)
                blade(g,leaf,(math.cos(direction),.24-t*.72,math.sin(direction)),
                      .145*(1-.45*t),.35*(1-.50*t),"leaf" if j < 3 else "sun leaf")
    return g


def ground_cover():
    # A low rosette fills the gaps between the taller ferns. Spend most
    # triangles near the floor, where a player sees individual leaves.
    rng = random.Random(98)
    mesh = Geometry()
    for i in range(16):
        a = i * 2.4
        reach = rng.uniform(.43, .83)
        rising = .21 + .10*(i % 5)
        tone = ("deep leaf", "leaf", "leaf", "sun leaf")[i % 4]
        blade(mesh, (0,-.045,0), (math.cos(a),rising,math.sin(a)), .16, reach, tone)
    return mesh


def arrangement(path, select):
    # Only node transforms change. Reference the GLB's existing vertex and image bytes.
    source = path.read_bytes()
    json_bytes = struct.unpack_from("<I", source, 12)[0]
    doc = json.loads(source[20:20 + json_bytes])
    doc["nodes"] = select(doc["nodes"])
    doc["scenes"] = [{"nodes": list(range(len(doc["nodes"])))}]
    doc["buffers"] = [{"uri": path.name, "byteLength": len(source)}]
    for view in doc["bufferViews"]:
        view["byteOffset"] += 28 + json_bytes
    return json.dumps(doc, separators=(",", ":")).encode()


def trail_nodes(nodes, cover):
    config = (GAME / "forest.module.luau").read_text().split("local trailRoots = {", 1)[1].split("\n}", 1)[0]
    roots = re.findall(r"\{(\d+),([-\d.]+),([-\d.]+)\}", config)
    assert len(roots) == 4
    group = [dict(nodes[int(i)-1], translation=[float(x),0,float(z)]) for i,x,z in roots]
    if cover is not None:
        group.append(dict(cover, translation=[.64, 0, -.12]))
    return group


def write_models(roots, specs, models, tier, out):
    suffix = woodland.TIERS[tier]
    out.mkdir(parents=True, exist_ok=True)
    stand = Model(MATERIALS)
    parts = {kind: stand.part(models[kind]) for kind in ("pine", "birch", "fir")}
    for x, z, size, heading, kind in roots:
        stand.place(parts[kind], (float(x), 0, float(z)), math.radians(float(heading)),
                    size=(float(size),) * 3)
    cover = None
    if tier == "standard":
        fern = stand.part(understory())
        leaves = stand.part(ground_cover())
        rng = random.Random(3174)
        # Discontinuous colonies leave open patches of moss and leaf litter.
        for i in range(9):
            x, z = rng.uniform(-10.7, 10.7), rng.uniform(-10.7, 10.7)
            if i % 3:
                stand.place(fern, (x, 0, z), rng.random()*math.tau)
            for _ in range(3):
                size = rng.uniform(.76, 1.55)
                at = (x+rng.uniform(-1,1), 0, z+rng.uniform(-1,1))
                stand.place(leaves, at, rng.random()*math.tau, size=(size,)*3)
        cover = stand.nodes[-1]
    forest = f"forest-stand{suffix}.glb"
    stand.save(out / forest, vegetation={"tier": tier, "trees": [specs[k].metadata() for k in parts]})
    (out / f"trail-copse{suffix}.gltf").write_bytes(arrangement(out / forest, lambda nodes: trail_nodes(nodes, cover)))

    street = Model(MATERIALS)
    street.place(street.part(models["street"]), (0, 0, 0))
    bed = Geometry()
    soil(bed, 1.12, 1.12)
    street.place(street.part(bed), (0, 0, 0), size=(.90, .875, .90))
    oak = f"street-tree{suffix}.glb"
    street.save(out / oak, vegetation={"tier": tier, "trees": [specs["street"].metadata()]})
    # On a hillside the trunk grows directly out of the soil, without a stone lip.
    (out / f"slope-tree{suffix}.gltf").write_bytes(arrangement(out / oak, lambda nodes: nodes[:1]))


def bake_forest(get_tree, out=OUT):
    roots, specs = planting()
    trees = {k: get_tree(tree) for k, tree in specs.items()}
    for tier in woodland.TIERS:
        write_models(roots, specs, {k: tree[tier] for k, tree in trees.items()}, tier, out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baker", type=Path, help="Use an existing bake_woodland_tree executable")
    parser.add_argument("--cards", type=Path, metavar="DIR", help="Keep the previews and atlases in DIR")
    args = parser.parse_args()
    exe = woodland.baker(args.baker)
    with tempfile.TemporaryDirectory() as tmp:
        base = args.cards or Path(tmp)
        bake_forest(lambda tree: woodland.bake(exe, tree, base / tree.species))
