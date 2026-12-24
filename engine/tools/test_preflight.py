"""preflight.py repairs the copies in the right direction."""
import contextlib
import io
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import preflight as p


def quiet(run, *args):
    with contextlib.redirect_stdout(io.StringIO()):
        return run(*args)


class Preflight(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        for path in ("engine/crates/warp/src/starter.rs", p.SHADERS, p.SCENARIO):
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(p.ROOT / path, self.root / path)
        for path in (p.STARTER, p.HELLO):
            shutil.copytree(p.ROOT / path, self.root / path)

    def types(self, folder):
        return self.root / folder / "types.d.luau"

    def test_the_repository_is_in_step(self):
        self.assertEqual(quiet(p.starter_copies, self.root, set(), False), [])
        self.assertEqual(quiet(p.shader_list, self.root, False), [])

    def test_the_edited_side_wins(self):
        for edited, other in ((p.STARTER, p.HELLO), (p.HELLO, p.STARTER)):
            self.types(edited).write_text(f"-- edited in {edited}\n")
            changed = {f"{edited}/types.d.luau"}
            self.assertEqual(len(quiet(p.starter_copies, self.root, changed, False)), 1)
            self.assertEqual(quiet(p.starter_copies, self.root, changed, True), [])
            self.assertEqual(self.types(other).read_text(), f"-- edited in {edited}\n")

    def test_two_different_edits_are_left_for_a_person(self):
        self.types(p.STARTER).write_text("a")
        self.types(p.HELLO).write_text("b")
        changed = {f"{d}/types.d.luau" for d in (p.STARTER, p.HELLO)}
        self.assertEqual(len(quiet(p.starter_copies, self.root, changed, True)), 1)
        self.assertEqual(self.types(p.HELLO).read_text(), "b")

    def test_the_shader_list_follows_the_renderer(self):
        path = self.root / p.SCENARIO
        good = path.read_text(encoding="utf-8")
        path.write_text(good.replace('"rsm.wgsl", ', '"gone.wgsl", ', 1), encoding="utf-8")
        self.assertEqual(len(quiet(p.shader_list, self.root, False)), 1)
        self.assertEqual(quiet(p.shader_list, self.root, True), [])
        self.assertEqual(quiet(p.shader_list, self.root, False), [])
        self.assertNotIn("gone.wgsl", path.read_text(encoding="utf-8"))
        compile(path.read_text(encoding="utf-8"), p.SCENARIO, "exec")


if __name__ == "__main__":
    unittest.main()
