"""Copy the shared Warp Vegetation trees into Hexstead and write one
small .gltf per form, so the game can place each form on its own.

The shared models (engine/tools/woodland.py, games/bake_woodland.py) hold six
forms of a species on top of each other. Each `NAME-N.gltf` written here
keeps only node `form-N` and reads its vertices and pictures from NAME.glb.

    python games/hexstead/tools/tree_forms.py

(Taken from Downhill Rush's tools/tree_forms.py, without the autumn colours.)
"""
import json
import shutil
import struct
from pathlib import Path

GAME = Path(__file__).resolve().parents[1]
SOURCE = GAME.parents[0] / "sideways/assets/trees/cards"
OUT = GAME / "assets/trees"
SPECIES = ["spruce-a", "pine-a", "birch-a", "broadleaf-a"]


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

if __name__ == "__main__":
    main()
