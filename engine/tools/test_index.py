"""INDEX.md at the repository root lists every game, kit library and template.

Run: python3 -m unittest discover -s engine/tools -p "test_index.py"
"""

import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]


class IndexTest(unittest.TestCase):
    def setUp(self):
        self.index = (ROOT / "INDEX.md").read_text(encoding="utf-8")

    def assert_listed(self, needles, what):
        missing = [n for n in needles if n not in self.index]
        self.assertFalse(
            missing,
            f"INDEX.md does not mention these {what}: {missing}. "
            "Add a line for each (what it has, what is reusable).",
        )

    def test_every_game_and_lobby(self):
        folders = [
            f"games/{p.name}"
            for p in sorted((ROOT / "games").iterdir())
            if p.is_dir() or p.suffix == ".py"
        ]
        folders += [f"lobbies/{p.name}" for p in sorted((ROOT / "lobbies").iterdir()) if p.is_dir()]
        folders += [f"examples/{p.name}" for p in sorted((ROOT / "examples").iterdir()) if p.is_dir()]
        self.assert_listed([f"`{f}" for f in folders], "folders")

    def test_every_kit_library(self):
        kit = ROOT / "engine/crates/warp/kit"
        self.assert_listed([f"`{p.stem}`" for p in sorted(kit.glob("*.luau"))], "kit libraries")

    def test_every_template(self):
        templates = ROOT / "engine/crates/warp/templates"
        self.assert_listed(
            [f"`{p.name}`" for p in sorted(templates.iterdir()) if p.is_dir()], "templates"
        )


if __name__ == "__main__":
    unittest.main()
