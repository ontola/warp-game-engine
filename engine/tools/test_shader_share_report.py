"""The sharing analysis of shader-share-report.py on hand-made logs; never starts a GPU."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("shader_share_report", Path(__file__).with_name("shader-share-report.py"))
report = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(report)


def compute(label, module, entry, constants, ms=1.0, module_label="shade"):
    return {"kind": "compute", "label": label, "module": module, "module_label": module_label,
            "entry": entry, "constants_hash": constants, "ms": ms}


class Sharing(unittest.TestCase):
    def test_counts_and_reasons(self):
        room = [compute("shade", "aa", "shade", "c1"), compute("tonemap", "tt", "main", "c0", module_label="tonemap"),
                compute("classify", "aa", "classify", "c1"), compute("fog_inject", "aa", "fog_inject", "c1")]
        game = [compute("tonemap", "tt", "main", "c0", ms=5, module_label="tonemap"),
                compute("tonemap", "tt", "main", "c0", ms=7, module_label="tonemap"),  # made twice: one pipeline
                compute("shade", "bb", "shade", "c1", ms=100),                     # its surface is in the module
                compute("classify", "aa", "classify", "c2", ms=10),                # same text, other constants
                compute("sprites", "ss", "main", "c0", ms=3, module_label="sprites")]  # the room has none
        out = report.analyse({"room": room, "game": game})
        row = next(r for r in out["rows"] if r["game"] == "game")
        self.assertEqual((row["pipelines"], row["made"], row["shared"], row["own"]), (4, 5, 1, 3))
        self.assertEqual(row["own_ms"], 113.0)
        self.assertEqual(out["unshared"]["shade"]["games"]["game"], "module text differs")
        self.assertEqual(out["unshared"]["classify"]["games"]["game"], "constants differ")
        self.assertEqual(out["unshared"]["sprites"]["games"]["game"], "room never makes it")
        self.assertEqual(out["never_shared"], ["classify", "shade", "sprites"])
        self.assertIn("| game | 4 | 1 | 3 | 113 |", report.markdown(out))

    def test_constants_diff_names_what_differs(self):
        room = {"constants": "A=1,B=0,C=2"}
        game = {"constants": "A=1,B=1,D=3"}
        self.assertEqual(report.constants_diff(room, game), ["B=0>1", "C=2>-", "D=->3"])

    def test_render_pipelines_key_on_both_stages(self):
        a = {"kind": "render", "label": "x", "module": "m", "entry": "vs", "constants_hash": "c",
             "fragment_module": "m", "fragment_entry": "fs", "fragment_constants_hash": "c"}
        b = dict(a, fragment_constants_hash="d")
        self.assertNotEqual(report.key(a), report.key(b))

    def test_reads_logs_skipping_broken_lines(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "room.jsonl"
            path.write_text(json.dumps(compute("a", "m", "e", "c")) + "\n\n{broken\n")
            self.assertEqual(len(report.read_log(path)), 1)


if __name__ == "__main__":
    unittest.main()
