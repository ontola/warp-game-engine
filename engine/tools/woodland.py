"""Bake Warp Vegetation into reusable open tree meshes for native and browser games."""
from dataclasses import dataclass
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile

from plant_glb import Geometry, Material, Model, unit

ROOT = Path(__file__).resolve().parents[2]


@dataclass(frozen=True)
class Tree:
    species: str
    seed: int
    age: int
    height: float
    radius: float
    standard: int
    phone: int

    def individuals(self):
        # Paired younger and older crowns at three levels of competition.
        # The local +X axis faces the largest gap between neighbours.
        return [dict(seed=self.seed + salt, age=self.age + years, exposure=light, gap=0.)
                for salt, years, light in [(83, -2, .30), (211, 3, .40), (41, -1, .61),
                                           (157, 2, .72), (0, 0, .94), (337, 4, 1.)]]

    def metadata(self):
        return dict(species=self.species, source="cards", seed=self.seed, age=self.age,
                    height=self.height, trunk_radius=self.radius, forms=self.individuals())


# Shared specimens. A game can replace any measurements or grow another seed.
TREES = {
    # At this height the mature pine has already shed its lowest whorls.
    # A younger spruce still carries a skirt of needles almost to the soil.
    "pine": Tree("pine", 18, 36, 10.95, .32, 850, 115),
    "spruce": Tree("spruce", 553, 21, 12.2, .29, 715, 115),
    "birch": Tree("silver_birch", 142, 16, 9.77, .22, 680, 112),
    "broadleaf": Tree("english_oak", 142, 23, 6.2, .20, 1800, 190),
}
TIERS = {"standard": "", "phone": "-low"}


def baker(executable=None):
    if executable:
        return Path(executable).resolve(strict=True)
    subprocess.run(["cargo", "build", "--locked", "--release", "-p", "render",
                    "--example", "bake_woodland_tree"], cwd=ROOT, check=True)
    return ROOT / "target/release/examples" / ("bake_woodland_tree" + (".exe" if os.name == "nt" else ""))


def bake(executable, tree, directory):
    directory.mkdir(parents=True, exist_ok=True)
    spec = directory / "stand.json"
    individuals = tree.individuals()
    spec.write_text(json.dumps(dict(species=tree.species, height=tree.height, radius=tree.radius,
                                    budgets=[tree.standard, tree.phone], trees=individuals)))
    subprocess.run([str(executable), "--stand", str(spec), str(directory)], check=True)
    result = {}
    for tier in TIERS:
        budget = getattr(tree, tier)
        atlas = (directory / f"cards-{budget}.png").read_bytes()
        wind = (directory / f"cards-{budget}-wind.png").read_bytes() if tier == "standard" else None
        result[tier] = [read_tree(tree, directory, tier, i, atlas, wind) for i in range(len(individuals))]
    return result


def read_tree(tree, directory, tier, form, png, wind=None):
    budget = getattr(tree, tier)
    data = json.loads((directory / f"cards-{budget}-{form}.json").read_bytes())
    wood, cards = data["wood"], data["cards"]
    triangles = (len(wood["indices"]) + len(cards["indices"])) // 3
    if not 0 < triangles <= budget:
        raise ValueError(f"{tree.species}/{tier}: {triangles}/{budget} triangles")

    mesh = Geometry()
    name = f"{tree.species} {tree.seed} {tree.age} {tier}"
    # A branch needs finer fissures than the leader. Each sweep has its own
    # contiguous vertex rings, so no triangle crosses this material split.
    end = wood["trunk_indices"]
    for part, indices, plate in [("trunk", wood["indices"][:end], max(.01, min(.10, tree.radius * .40))),
                                 ("limbs", wood["indices"][end:], .035)]:
        if not indices:
            continue
        bark = name + " " + part
        mesh.materials[bark] = Material(data["bark"], roughness=.96, plate=plate)
        start, stop = min(indices), max(indices)+1
        faces = [[v-start for v in indices[i:i+3]] for i in range(0, len(indices), 3)]
        mesh.patch(bark, wood["positions"][start:stop], wood["normals"][start:stop], faces)

    atlas = name, png
    points, uvs = cards["positions"], cards["uvs"]
    low, high = min(p[1] for p in points), max(p[1] for p in points)
    # Bend the shading around each spray as well as around the whole crown.
    # This keeps the two crossing planes from flashing as the sun moves.
    def outward(p, center):
        x, y, z = p
        crown = unit((x, .55 * (y - low - .37 * (high - low)), z))
        spray = unit(tuple(a - b for a, b in zip(p, center)))
        return unit(tuple(.65*a + .35*b for a, b in zip(crown, spray)))

    shades = (.52, .76, 1.)
    for shade in shades:
        mesh.materials[f"{name} leaves {shade}"] = Material((shade,) * 3, roughness=.92, atlas=atlas, leaf_wind=wind)
    for quad, tint in enumerate(cards["tints"]):
        shade = min(shades, key=lambda value: abs(value - tint))
        tone = f"{name} leaves {shade}"
        offset = quad * 4
        corners = points[offset:offset+4]
        center = [(a+b)*.5 for a,b in zip(corners[0], corners[2])]
        # Give each spray a shallow fold about its diagonal. The spine
        # through the centre stays attached to the limb, with no extra faces.
        a, b = [tuple(x-y for x, y in zip(q, corners[0])) for q in (corners[1], corners[3])]
        n = unit((a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]))
        depth = min(math.hypot(*a), math.hypot(*b)) * (.13 if quad % 3 else -.10)
        for i in (1, 3):
            corners[i] = [v + depth*w for v,w in zip(corners[i], n)]
        mesh.patch(tone, corners, [outward(p, center) for p in corners],
                   [(0, 1, 2), (0, 2, 3)], uvs[offset:offset+4])
    return mesh


def write_trees(outputs, trees):
    """Write identical standalone models to each game's packaged asset directory."""
    for output in outputs:
        output.mkdir(parents=True, exist_ok=True)
    for name, tiers in trees.items():
        for tier, forms in tiers.items():
            model = Model()
            for i, mesh in enumerate(forms):
                model.place(model.part(mesh), (0, 0, 0))
                model.nodes[-1]["name"] = f"form-{i}"
            for output in outputs:
                model.save(output / f"{name}-a{TIERS[tier]}.glb",
                           vegetation={"tier": tier, "trees": [TREES[name].metadata()]})


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baker", type=Path)
    parser.add_argument("--out", type=Path, action="append", required=True, help="Repeat for each game bundle")
    args = parser.parse_args(argv)
    exe = baker(args.baker)
    with tempfile.TemporaryDirectory() as tmp:
        trees = {name: bake(exe, tree, Path(tmp) / name) for name, tree in TREES.items()}
        write_trees(args.out, trees)


if __name__ == "__main__":
    main()
