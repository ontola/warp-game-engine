"""Regenerate the Space Racer bundle from the shared Warp Vegetation presets."""
from pathlib import Path
import sys

GAME = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(GAME.parents[1] / "engine/tools"))
import woodland


if __name__ == "__main__":
    woodland.main(["--out", str(GAME / "assets/trees"), *sys.argv[1:]])
