"""Bake Warp Vegetation into reusable open tree meshes for native and browser games."""
from dataclasses import dataclass
import argparse
import json
import math
import os
from pathlib import Path
import shutil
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

    def individuals(self, arboretum=False):
        if arboretum:
            # Follow two individuals through time in the same light.
            young, old = AGE_STAGES[self.species]
            stages = (young, (self.age, self.height, self.radius), old)
            return [dict(seed=self.seed + salt, age=age, exposure=light, gap=0.,
                         height=height, trunk_radius=radius)
                    for age, height, radius in stages for salt, light in [(0, .94), (157, .72)]]
        # Paired younger and older crowns at three levels of competition.
        # The local +X axis faces the largest gap between neighbours.
        return [dict(seed=self.seed + salt, age=self.age + years, exposure=light, gap=0.)
                for salt, years, light in [(83, -2, .30), (211, 3, .40), (41, -1, .61),
                                           (157, 2, .72), (0, 0, .94), (337, 4, 1.)]]

    def metadata(self, arboretum=False):
        return dict(species=self.species, source="cards", seed=self.seed, age=self.age,
                    height=self.height, trunk_radius=self.radius, forms=self.individuals(arboretum))


# Shared specimens. A game can replace any measurements or grow another seed.
TREES = {
    # At this height the mature pine has already shed its lowest whorls.
    # A younger spruce still carries a skirt of needles almost to the soil.
    "pine": Tree("pine", 18, 36, 10.95, .32, 850, 115),
    "spruce": Tree("spruce", 553, 21, 12.2, .29, 715, 115),
    "birch": Tree("silver_birch", 142, 16, 9.77, .22, 680, 112),
    "broadleaf": Tree("english_oak", 142, 23, 6.2, .20, 1800, 190),
}
# Shrubs are plant_species recipes at the recipe's own height. Knee to waist
# high, they need only the phone tier.
SHRUBS = {
    "juniper": Tree("juniper", 91, 20, 1.15, .065, 192, 96),
    "shrub": Tree("shrub", 91, 20, 1.15, .045, 192, 96),
    "dwarf_birch": Tree("dwarf_birch", 91, 20, .6, .03, 192, 96),
    "desert_shrub": Tree("desert_shrub", 91, 20, 1.3, .04, 192, 96),
}
# Young and old specimens (years, height in metres, trunk radius in metres).
# The middle pair keeps the shared game's measurements above.
AGE_STAGES = {
    "pine":         ((10, 3.6, .075), (55, 16.9, .45)),
    "spruce":       ((8, 3.4, .065), (42, 17.5, .38)),
    "silver_birch": ((7, 3.7, .055), (40, 16.0, .30)),
    "english_oak":  ((10, 3.3, .085), (55, 15.5, .52)),
}
TIERS = {"standard": "", "phone": "-low"}


def baker(executable=None):
    if executable:
        return Path(executable).resolve(strict=True)
    subprocess.run(["cargo", "build", "--locked", "--release", "-p", "render",
                    "--example", "bake_woodland_tree"], cwd=ROOT, check=True)
    return ROOT / "target/release/examples" / ("bake_woodland_tree" + (".exe" if os.name == "nt" else ""))


def bake(executable, tree, directory, arboretum=False, tiers=TIERS):
    directory.mkdir(parents=True, exist_ok=True)
    spec = directory / "stand.json"
    individuals = tree.individuals(arboretum)
    stand = dict(species=tree.species, height=tree.height, radius=tree.radius,
                 budgets=[tree.standard, tree.phone], trees=individuals)
    if arboretum:
        stand["source_name"] = next(name for name, shared in TREES.items() if shared == tree)
    spec.write_text(json.dumps(stand))
    subprocess.run([str(executable), "--stand", str(spec), str(directory)], check=True)
    result = {}
    for tier in tiers:
        budget = getattr(tree, tier)
        atlas = (directory / f"cards-{budget}.png").read_bytes()
        wind = (directory / f"cards-{budget}-wind.png").read_bytes() if tier == "standard" else None
        result[tier] = [read_tree(tree, directory, tier, i, atlas, wind, spec.get("trunk_radius"))
                        for i, spec in enumerate(individuals)]
    return result


def read_tree(tree, directory, tier, form, png, wind=None, trunk_radius=None):
    budget = getattr(tree, tier)
    data = json.loads((directory / f"cards-{budget}-{form}.json").read_bytes())
    wood, cards = data["wood"], data["cards"]
    triangles = (len(wood["indices"]) + len(cards["indices"])) // 3
    if not 0 < triangles <= budget:
        raise ValueError(f"{tree.species}/{tier}: {triangles}/{budget} triangles")

    mesh = Geometry()
    age = tree.age if trunk_radius is None else "ages"
    name = f"{tree.species} {tree.seed} {age} {tier}"
    radius = tree.radius if trunk_radius is None else trunk_radius
    # A branch needs finer fissures than the leader. Each sweep has its own
    # contiguous vertex rings, so no triangle crosses this material split.
    end = wood["trunk_indices"]
    for part, indices, plate in [("trunk", wood["indices"][:end], max(.01, min(.10, radius * .40))),
                                 ("limbs", wood["indices"][end:], .035)]:
        if not indices:
            continue
        bark = name + " " + part
        if trunk_radius is not None and part == "trunk":
            bark += f" {radius:g}m"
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


def write_trees(outputs, trees, arboretum=False):
    """Write identical standalone models to each game's packaged asset directory."""
    suffix = "-ages" if arboretum else ""
    for output in outputs:
        output.mkdir(parents=True, exist_ok=True)
    for name, tiers in trees.items():
        for tier, forms in tiers.items():
            model = Model()
            for i, mesh in enumerate(forms):
                model.place(model.part(mesh), (0, 0, 0))
                model.nodes[-1]["name"] = f"form-{i}"
            for output in outputs:
                model.save(output / f"{name}{suffix}-a{TIERS[tier]}.glb",
                           vegetation={"tier": tier, "trees": [TREES[name].metadata(arboretum)]})


def write_shrubs(executable, output, directory):
    output.mkdir(parents=True, exist_ok=True)
    for name, shrub in SHRUBS.items():
        forms = bake(executable, shrub, directory / name, tiers=["phone"])["phone"]
        model = Model()
        for i, mesh in enumerate(forms):
            model.place(model.part(mesh), (0, 0, 0))
            model.nodes[-1]["name"] = f"form-{i}"
        model.save(output / f"{name}.glb", vegetation={"tier": "phone", "trees": [shrub.metadata()]})


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baker", type=Path)
    parser.add_argument("--arboretum", action="store_true",
                        help="Bake two individuals at three ages per species as source assemblies and both card tiers")
    parser.add_argument("--out", type=Path, action="append", required=True, help="Repeat for each game bundle")
    args = parser.parse_args(argv)
    exe = baker(args.baker)
    with tempfile.TemporaryDirectory() as tmp:
        trees = {name: bake(exe, tree, Path(tmp) / name, args.arboretum) for name, tree in TREES.items()}
        write_trees(args.out, trees, args.arboretum)
        if args.arboretum:
            for name, tiers in trees.items():
                for form in range(len(tiers["standard"])):
                    path = Path(tmp) / name / f"{name}-ages-a-{form}.cook"
                    for output in args.out:
                        shutil.copyfile(path, output / path.name)


if __name__ == "__main__":
    main()
