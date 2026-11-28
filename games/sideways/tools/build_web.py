"""Stage Sideways' static browser client beside an existing wasm-bindgen pkg/."""
import argparse
from pathlib import Path
import shutil

GAME = Path(__file__).resolve().parents[1]
ASSETS = (
    "cars/asti_stradale.glb", "cars/mv6.glb", "cars/toyama_xr.glb",
    "textures/gravel_ground_01_albedo.jpg", "textures/forest_ground_04_albedo.jpg",
    "trees/impostor_albedo.png",
)


def build(out):
    out = out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    for name in ("index.html", "rally.css", "client.js", "controls.js", "math.js",
                 "renderer.js", "assets.js", "audio.js"):
        shutil.copy2(GAME / "web" / name, out / name)
    (out / "audio").mkdir(exist_ok=True)
    for name in ("asti", "mv6", "toyama"):
        shutil.copy2(GAME / "web" / "audio" / (name + ".wav"), out / "audio" / (name + ".wav"))
    for asset in ASSETS:
        source = GAME / "assets" / asset
        dest = out / "assets" / asset
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, dest)
    shutil.copy2(GAME / "assets/gamenight/gameplay.png", out / "rally-stage.png")
    fonts = GAME.parents[1] / "engine" / "assets" / "fonts"
    for name in ("BarlowCondensed-SemiBold.ttf", "BarlowCondensed-ExtraBoldItalic.ttf", "OFL-BarlowCondensed.txt"):
        shutil.copy2(fonts / name, out / name)
    shutil.copy2(GAME / "CREDITS.md", out / "CREDITS.md")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    build(parser.parse_args().out)
