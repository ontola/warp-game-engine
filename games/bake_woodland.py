"""Bake the shared trees once and update every game's packaged models."""
import argparse
from functools import cache
from pathlib import Path
import sys
import tempfile

GAMES = Path(__file__).resolve().parent
sys.path.insert(0, str(GAMES.parent / "engine/tools"))
sys.path.insert(0, str(GAMES / "warp-theft-auto/scripts"))
import woodland
from bake_forest import bake_forest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baker", type=Path, help="Use an existing bake_woodland_tree executable")
    parser.add_argument("--check", action="store_true", help="Compare the shipped models without writing them")
    args = parser.parse_args()
    exe = woodland.baker(args.baker)
    with tempfile.TemporaryDirectory() as tmp:
        @cache
        def get_tree(tree):
            return woodland.bake(exe, tree, Path(tmp) / tree.species)

        output = Path(tmp) / "games" if args.check else GAMES
        woodland.write_shrubs(exe, output.parent / "engine/assets/shrubs", Path(tmp) / "shrubs")
        trees = {name: get_tree(tree) for name, tree in woodland.TREES.items()}
        woodland.write_trees([output / "sideways/assets/trees/cards", output / "spaceracer/assets/trees"], trees)
        bake_forest(get_tree, output / "warp-theft-auto/assets/plants")
        if args.check:
            stale = []
            written = [path for part in (output, output.parent / "engine") for path in part.rglob("*")]
            for path in written:
                if path.is_file():
                    shipped = GAMES.parent / path.relative_to(output.parent)
                    if not shipped.is_file() or path.read_bytes() != shipped.read_bytes():
                        stale.append(str(shipped))
            if stale:
                raise SystemExit("Run python games/bake_woodland.py to refresh " + ", ".join(stale))


if __name__ == "__main__":
    main()
