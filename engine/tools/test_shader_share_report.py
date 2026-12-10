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

    def test_same_label_other_entry_is_not_a_constants_difference(self):
        raster = {"kind": "render", "label": "raster", "module": "r", "module_label": "raster", "entry": "vs",
                  "constants_hash": "c", "fragment_module": "r", "fragment_entry": "fs", "fragment_constants_hash": "e", "ms": 1.0}
        broadcast = dict(raster, fragment_entry="fs_broadcast")
        out = report.analyse({"room": [raster], "game": [raster, broadcast]})
        self.assertEqual(out["unshared"]["raster"]["games"]["game"], "room never makes it")

    def test_constants_diff_names_what_differs(self):
        room = {"constants": "A=1,B=0,C=2"}
        game = {"constants": "A=1,B=1,D=3"}
        self.assertEqual(report.constants_diff(room, game), ["B=0>1", "C=2>-", "D=->3"])

    def test_render_pipelines_key_on_both_stages(self):
        a = {"kind": "render", "label": "x", "module": "m", "entry": "vs", "constants_hash": "c",
             "fragment_module": "m", "fragment_entry": "fs", "fragment_constants_hash": "c"}
        b = dict(a, fragment_constants_hash="d")
        self.assertNotEqual(report.key(a), report.key(b))

    def test_tiers_in_order_without_repeats(self):
        output = ("graphics tier: low (forward_lit)\nsomething else\n[warp] graphics tier: low (forward_lit)\n"
                  "low tier off: the game surface does not compile there: error: no definition\n"
                  "graphics tier: medium; low tier wanted but game surface, skinned meshes\n")
        self.assertEqual(report.tiers(output), "low (forward_lit) / low tier off: the game surface does not compile there"
                         " / medium; low tier wanted but game surface, skinned meshes")
        self.assertEqual(report.tiers("no tier here"), "")

    def test_forward_profile_is_the_low_tier_with_phone_fallbacks(self):
        forward = report.PROFILES["forward"]
        self.assertEqual(forward["KERN_FORWARD"], "1")
        self.assertEqual(forward["KERN_COMPACT_SHADE"], "1")
        self.assertNotIn("KERN_FORWARD", report.PROFILES["browser"])

    def test_markdown_has_a_tier_column_only_with_tiers(self):
        out = report.analyse({"room": [compute("a", "m", "e", "c")], "game": [compute("a", "m", "e", "c")]})
        self.assertNotIn("Tier", report.markdown(out))
        out["tiers"] = {"game": "low (forward_lit)"}
        text = report.markdown(out)
        self.assertIn("| game | 1 | 1 | 0 | 0 | 1 | 0 | 0 | 1 | 0 | low (forward_lit) |", text)
        self.assertIn("| room | 1 | 1 | 0 | 0 | 1 | 0 | 0 | 1 | 0 | - |", text)

    def test_forward_groups_split_own_pipelines(self):
        room = [compute("tonemap", "tt", "main", "c0", module_label="tonemap")]
        game = [compute("tonemap", "tt", "main", "c0", module_label="tonemap"),
                compute("forward lit", "fl", "fs", "c0", ms=20, module_label="forward lit"),
                compute("shade", "aa", "shade", "c1", ms=100),
                compute("sprites", "ss", "main", "c0", ms=3, module_label="sprites"),
                compute("HUD geometry", "hh", "vs", "c0", ms=1, module_label="HUD geometry")]
        out = report.analyse({"room": room, "game": game})
        row = next(r for r in out["rows"] if r["game"] == "game")
        self.assertEqual(row["groups"], {"low tier": [1, 20.0], "shade module": [1, 100.0], "other": [2, 4.0]})
        self.assertEqual((row["made"], row["renderer_made"]), (5, 4))
        out["groups"] = True
        self.assertIn("| game | 5 (4) | 5 | 1 | 4 / 124 | 1 / 20 | 1 / 100 | 2 / 4 | - |", report.markdown(out))
        after = report.analyse({"room": room, "game": game[:2]})
        self.assertIn("| game | 5 (4) > 2 (2) | 5 > 2 | 1 > 1 | 4 / 124 > 1 / 20 | 1 / 20 > 1 / 20 | 1 / 100 > 0 | 2 / 4 > 0 |",
                      report.compare(out, after, groups=True))

    def test_browser_split_profile_is_the_browser_with_the_split(self):
        split = report.PROFILES["browser-split"]
        self.assertEqual(split["KERN_WEBGPU_LIMITS"], "browser")
        self.assertEqual((split["KERN_SPLIT_FULL_SHADE"], split["KERN_SPLIT_UNLIT"], split["KERN_SHADE_PROFILES"]), ("2", "1", "1"))

    def test_browser_profile_splits_the_full_shade_as_chrome_does(self):
        self.assertEqual(report.PROFILES["browser"]["KERN_SPLIT_FULL_SHADE"], "2")
        self.assertEqual(report.PROFILES["browser-one"]["KERN_SPLIT_FULL_SHADE"], "0")

    def test_script_draws_frames_only_when_asked(self):
        self.assertEqual(report.script_steps(120, 0)["steps"], [{"ticks": 120}, {"capture": "frame.png"}])
        self.assertEqual(report.script_steps(120, 80)["steps"], [{"ticks": 120}, {"bench": 80}, {"capture": "frame.png"}])

    def test_own_shade_kernels_after_earlier(self):
        room = [compute("shade terms", "free", "shade_full_terms", "t", module_label="shade game-free"),
                compute("shade", "free", "shade_full_light_terms", "l", module_label="shade game-free")]
        game = [compute("shade surface", "own", "shade_full_surface", "s", ms=40),
                compute("shade terms", "free", "shade_full_terms", "t", module_label="shade game-free"),
                compute("shade", "free", "shade_full_light_terms", "l0", ms=30, module_label="shade game-free without local lights"),
                compute("tonemap", "tt", "main", "c0", ms=5, module_label="tonemap")]
        # A second game with the same game-free kernels owns none of them.
        other = [compute("shade surface", "own2", "shade_full_surface", "s", ms=50),
                 compute("shade", "free", "shade_full_light_terms", "l0", ms=30, module_label="shade game-free without local lights")]
        out = report.analyse({"room": room, "game": game, "other": other})
        rows = {r["game"]: r for r in out["rows"]}
        self.assertEqual(rows["game"]["own_shade"], ["shade_full_light_terms/unlit", "shade_full_surface"])
        self.assertEqual(rows["game"]["own_shade_ms"], 70.0)
        self.assertEqual((rows["other"]["own_shade"], rows["other"]["own_shade_ms"]), (["shade_full_surface"], 50.0))
        before = report.analyse({"room": room, "game": game[:1] + [compute("shade", "own", "shade", "u", ms=90)]})
        text = report.compare(before, out)
        self.assertIn("| shade, shade_full_surface > shade_full_light_terms/unlit, shade_full_surface | 130 > 70 |", text)

    def test_reads_logs_skipping_broken_lines(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "room.jsonl"
            path.write_text(json.dumps(compute("a", "m", "e", "c")) + "\n\n{broken\n")
            self.assertEqual(len(report.read_log(path)), 1)


if __name__ == "__main__":
    unittest.main()
