"""Offline bake tests. Use synthetic PCM instead of FFmpeg or private voices."""
from array import array
import hashlib
from pathlib import Path
from tempfile import TemporaryDirectory
import tomllib
import unittest
from unittest.mock import patch

import bake_movie_audio as bake


class ArrestBakeTests(unittest.TestCase):
    def setUp(self):
        private = Path(self.enterContext(TemporaryDirectory()))
        game = private / "game"
        self.audio = game / "assets/audio"
        self.audio.mkdir(parents=True)
        self.lock = game / "samples.lock"
        self.args = ["--arrest-only", "--arrest-source", str(private)]
        cues = [cue for cue in bake.lines() if cue[0] in bake.ARREST]
        _, marker, recorded = (bake.GAME / "samples.lock").read_text(
            encoding="utf-8").partition(bake.ARREST_MARKER)
        self.enterContext(patch.object(bake, "GAME", game))
        self.enterContext(patch.object(bake, "lines", return_value=cues))
        self.enterContext(patch.object(bake, "ffmpeg", side_effect=lambda args, data: data))
        self.enterContext(patch.dict(bake.ARREST))
        self.enterContext(patch("builtins.print"))

        # A second of silence between two loud sounds straddles the edit.
        tone = array("f", [.15]) * bake.RATE
        raw = (tone + array("f", [0.]) * bake.RATE + tone).tobytes()
        for key, _, _, _, cut in cues:
            (private / f"{key}.mp3").write_bytes(raw)
            bake.ARREST[key] = {**bake.ARREST[key], "source_sha256": hashlib.sha256(raw).hexdigest()}
            clip = bake.encode(bake.arrest_take(private, key, cut), .12)
            digest = tomllib.loads(recorded)["file"][key]["sha256"]
            recorded = recorded.replace(digest, hashlib.sha256(clip).hexdigest())
        self.manifest = f"# Street\n\n{bake.MOVIE_MARKER}\n\n{marker}{recorded}# Retain me\n"
        self.lock.write_bytes(self.manifest.encode())
        bake.main(self.args[1:])  # Generate the corresponding synthetic jaw curves.
        for path in self.audio.glob("*.ogg"):
            path.unlink()

    def test_check_and_restore_without_touching_metadata(self):
        self.assertEqual(self.lock.read_bytes(), self.manifest.encode())
        with self.assertRaises(FileNotFoundError):
            bake.main(["--check"])
        bake.main(["--check", *self.args])
        self.assertFalse(list(self.audio.iterdir()))
        bake.main(self.args)
        bake.main(["--check"])
        self.assertEqual({p.name for p in self.audio.iterdir()}, {f"{k}.ogg" for k in bake.ARREST})
        self.assertEqual(self.lock.read_bytes(), self.manifest.encode())

    def test_never_replace_another_version_or_partially_restore_takes(self):
        officer = self.audio / "arrest_officer.ogg"
        officer.write_bytes(b"previous version")
        with self.assertRaisesRegex(ValueError, "arrest_officer: local recording"):
            bake.main(self.args)
        self.assertEqual(officer.read_bytes(), b"previous version")
        self.assertFalse((self.audio / "arrest_frank.ogg").exists())

    def test_reject_different_encoder_output_or_source(self):
        with patch.object(bake, "encode", return_value=b"different"):
            with self.assertRaisesRegex(ValueError, "bake differs"):
                bake.main(self.args)
        (Path(self.args[-1]) / "arrest_officer.mp3").write_bytes(b"different")
        with self.assertRaisesRegex(ValueError, "unexpected source"):
            bake.main(self.args)
        self.assertFalse(list(self.audio.iterdir()))

    def test_refuse_stale_mouth_curves_and_sources_inside_game(self):
        with self.assertRaisesRegex(ValueError, "private MP3s"):
            bake.main(["--arrest-only", "--arrest-source", str(self.audio)])
        (bake.GAME / "movie_mouth.module.luau").write_text("return {}")
        with self.assertRaisesRegex(ValueError, "movie_mouth"):
            bake.main(self.args)
        self.assertFalse(list(self.audio.iterdir()))


if __name__ == "__main__":
    unittest.main()
