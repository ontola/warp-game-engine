"""Copy the shared Warp Vegetation trees into Downhill Rush and write one
small .gltf per form, so the game can place each form on its own.

The shared models (engine/tools/woodland.py, games/bake_woodland.py) hold six
forms of a species on top of each other. Each `NAME-N.gltf` written here
keeps only node `form-N` and reads its vertices and pictures from NAME.glb.

    python games/downhill-rush/tools/tree_forms.py
"""
import json
import shutil
import struct
from pathlib import Path

GAME = Path(__file__).resolve().parents[1]
SOURCE = GAME.parents[0] / "sideways/assets/trees/cards"
OUT = GAME / "assets/trees"
SPECIES = ["spruce-a", "pine-a", "birch-a", "broadleaf-a"]


# Autumn leaves: the broadleaf leaf picture recoloured, one per shade.
# Each shade maps the leaf's brightness onto a ramp from dark to light.
AUTUMN = {
    "gold": ((0.22, 0.13, 0.02), (0.95, 0.72, 0.18)),
    "orange": ((0.25, 0.07, 0.01), (0.98, 0.5, 0.1)),
    "red": ((0.16, 0.03, 0.02), (0.62, 0.17, 0.07)),
    "olive": ((0.13, 0.12, 0.03), (0.62, 0.6, 0.2)),
}


# Which species turn, and to what: birches only go yellow.
TURNS = {"broadleaf-a": list(AUTUMN), "birch-a": ["gold"]}


def autumn_pictures(glb: Path, shades: list[str]):
    import io

    from PIL import Image

    source = glb.read_bytes()
    length = struct.unpack_from("<I", source, 12)[0]
    doc = json.loads(source[20:20 + length])
    view = doc["bufferViews"][doc["images"][0]["bufferView"]]
    start = 28 + length + view.get("byteOffset", 0)
    leaf = Image.open(io.BytesIO(source[start:start + view["byteLength"]])).convert("RGBA")
    r, g, b, a = leaf.split()
    lum = Image.merge("RGB", (r, g, b)).convert("L")
    lo_l, hi_l = lum.getextrema()
    for shade in shades:
        dark, light = AUTUMN[shade]
        ramp = []
        for c in range(3):
            ramp += [int(255 * (dark[c] + (light[c] - dark[c]) * max(0.0, min(1.0, (i - lo_l) / max(1, hi_l - lo_l))))) for i in range(256)]
        rgb = Image.merge("RGB", (lum, lum, lum)).point(ramp)
        out = Image.merge("RGBA", (*rgb.split(), a))
        out.save(OUT / f"{glb.stem}-{shade}.png")


def form(glb: Path, index: int, leaf: str | None = None) -> bytes:
    source = glb.read_bytes()
    length = struct.unpack_from("<I", source, 12)[0]
    doc = json.loads(source[20:20 + length])
    nodes = [n for n in doc["nodes"] if n.get("name") == f"form-{index}"]
    assert len(nodes) == 1, f"{glb.name}: no form-{index}"
    doc["nodes"] = [dict(nodes[0], translation=[0, 0, 0])]
    doc["scenes"] = [{"nodes": [0]}]
    doc["scene"] = 0
    doc["buffers"] = [{"uri": glb.name, "byteLength": len(source)}]
    for view in doc["bufferViews"]:
        view["byteOffset"] = view.get("byteOffset", 0) + 28 + length
    if leaf:
        doc["images"][0] = {"name": leaf, "uri": leaf}
    return json.dumps(doc, separators=(",", ":")).encode()


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name in SPECIES:
        for suffix in ["", "-low"]:
            glb = OUT / f"{name}{suffix}.glb"
            shutil.copyfile(SOURCE / glb.name, glb)
            for i in range(6):
                (OUT / f"{name}{suffix}-{i}.gltf").write_bytes(form(glb, i))
            if shades := TURNS.get(name):
                autumn_pictures(glb, shades)
                for shade in shades:
                    for i in range(6):
                        (OUT / f"{name}-{shade}{suffix}-{i}.gltf").write_bytes(form(glb, i, f"{glb.stem}-{shade}.png"))


if __name__ == "__main__":
    main()
