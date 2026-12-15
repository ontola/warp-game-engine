"""Offline tests. No account, private files or network required."""
from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import archive_recordings as storage
import recordings


class RecordingTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(TemporaryDirectory()))
        self.game = self.root / 'games/test'
        self.cooked = self.root / 'archive/cooked'
        self.originals = self.root / 'originals'
        self.originals.mkdir()
        (self.game / 'scripts').mkdir(parents=True)
        self.clip = self.game / 'assets/audio/line.ogg'
        self.clip.parent.mkdir(parents=True)
        self.clip.write_bytes(b'edited take')
        self.original = self.originals / 'line.mp3'
        self.original.write_bytes(b'private source')
        self.digest = recordings.sha(self.clip.read_bytes())
        self.object = self.cooked / f'{self.digest}.ogg'
        (self.game / 'scripts/recordings.toml').write_text(f"""
[archive]
rights = "in-game only"
[take.line]
source_sha256 = "{recordings.sha(self.original.read_bytes())}"
""")
        self.lock = self.game / 'samples.lock'
        self.lock.write_text(f"""
[file.line]
path = "assets/audio/line.ogg"
sha256 = "{self.digest}"
license = "test"
[[sample]]
name = "line"
file = "line"
""")
        self.enterContext(redirect_stdout(io.StringIO()))
        self.enterContext(patch.dict(os.environ, {'WARP_RECORDINGS_DIR': str(self.cooked)}))

    def archive(self):
        storage.archive(self.game, self.originals, self.cooked.parent)

    def test_round_trip_into_empty_package_and_developer_checkout(self):
        self.archive()
        self.archive()
        receipt, = (self.cooked.parent / 'private/receipts').iterdir()
        self.assertEqual(json.loads(receipt.read_text())['archive']['rights'], 'in-game only')
        self.clip.unlink()
        package = self.root / 'package'
        recordings.stage(self.game, package)
        self.assertFalse(self.clip.exists())
        self.assertEqual([p.relative_to(package).as_posix() for p in package.rglob('*') if p.is_file()],
                         ['assets/audio/line.ogg'])
        recordings.stage(self.game, self.game)
        self.assertEqual(self.clip.read_bytes(), b'edited take')
        self.object.unlink()
        recordings.verify(self.game, package)

    def test_corruption_and_missing_inputs_fail_closed(self):
        with self.assertRaisesRegex(ValueError, 'required recording missing'):
            recordings.stage(self.game, self.game, self.cooked)
        self.clip.unlink()
        with self.assertRaisesRegex(ValueError, 'required recording missing'):
            recordings.stage(self.game, self.game)
        self.cooked.mkdir(parents=True)
        self.object.write_bytes(b'different')
        with self.assertRaisesRegex(ValueError, 'SHA-256'):
            recordings.stage(self.game, self.game)
        self.assertFalse(self.clip.exists())
        self.clip.write_bytes(b'edited take')
        with self.assertRaisesRegex(ValueError, 'SHA-256'):
            self.archive()
        self.assertEqual(self.object.read_bytes(), b'different')

    def test_private_export_and_wrong_manifest_never_enter_a_build(self):
        self.original.write_bytes(b'wrong export')
        with self.assertRaisesRegex(ValueError, 'SHA-256'):
            self.archive()
        self.assertFalse(self.cooked.exists())
        leaked = self.game / 'line.MP3'
        leaked.touch()
        with self.assertRaisesRegex(ValueError, 'outside'):
            recordings.stage(self.game, self.game)
        leaked.unlink()
        original = self.lock.read_text()
        self.lock.write_text(original.replace('file = "line"', 'file = "other"'))
        with self.assertRaisesRegex(ValueError, 'local Ogg'):
            recordings.stage(self.game, self.game)
        self.lock.write_text(original.replace('assets/audio', '../private'))
        with self.assertRaisesRegex(ValueError, 'local Ogg'):
            recordings.stage(self.game, self.game)

    def test_new_hash_retains_previous_release(self):
        self.archive()
        previous = self.lock.read_bytes()
        self.clip.write_bytes(b'second edit')
        new = recordings.sha(self.clip.read_bytes())
        self.lock.write_text(self.lock.read_text().replace(self.digest, new))
        self.archive()
        self.assertEqual(len(list(self.cooked.iterdir())), 2)
        self.clip.unlink()
        self.lock.write_bytes(previous)
        recordings.stage(self.game, self.game)
        self.assertEqual(self.clip.read_bytes(), b'edited take')

    def test_shelf_includes_the_staged_clip_once_without_modifying_sources(self):
        self.archive()
        self.clip.unlink()
        (self.game / 'main.luau').touch()
        fit = self.root / 'lobbies/game-room/hardware-fit.json'
        fit.parent.mkdir(parents=True)
        fit.write_text('{"measured": {}}')
        script = str(Path(__file__).with_name('build-web.py'))
        with patch('sys.argv', [script, '--warp', '--luau-only', '--no-build']):
            copy_games = runpy.run_path(script)['copy_games']
        web = self.root / 'web'
        with patch.dict(copy_games.__globals__, ROOT=self.root, OUT=web):
            copy_games(['test'])
        self.assertFalse(self.clip.exists())
        package = web / 'games/test'
        self.assertEqual(json.loads((package / 'files.json').read_text()),
                         ['assets/audio/line.ogg', 'main.luau', 'samples.lock'])
        recordings.verify(self.game, package)

    def test_release_checks_shipped_bytes_and_inventory_against_checkout(self):
        check = runpy.run_path(str(Path(__file__).with_name('play-release.py')))['check']
        web = self.root / 'web'
        game = web / 'games/test'
        self.archive()
        recordings.stage(self.game, game)
        self.clip.unlink()
        inventory = game / 'files.json'
        inventory.write_text('["assets/audio/line.ogg"]')
        with patch.dict(check.__globals__, ROOT=self.root, default_shelf=lambda: (['test'], []),
                        git=lambda *a: 'abc', luau_files=lambda name: []):
            def passed():
                results, _ = check(web)
                return next(r['ok'] for r in results if r['name'] == 'files:test')
            self.assertTrue(passed())
            inventory.write_text('[]')
            self.assertFalse(passed())
            inventory.write_text('["assets/audio/line.ogg"]')
            (game / 'assets/audio/line.ogg').write_bytes(b'edited after build')
            self.assertFalse(passed())
            (game / 'assets/audio/line.ogg').unlink()
            self.assertFalse(passed())

    def test_s3_put_readback_and_cooked_only_fetch(self):
        try:
            from moto import mock_aws
        except ImportError:
            self.skipTest('Install moto[s3] for the in-process S3 test')
        with mock_aws():
            config = {'ENDPOINT': 'https://s3.amazonaws.com', 'REGION': 'us-east-1', 'BUCKET': 'test-recordings',
                      'ACCESS_KEY': os.environ['AWS_ACCESS_KEY_ID'], 'SECRET_KEY': os.environ['AWS_SECRET_ACCESS_KEY']}
            with patch.dict(os.environ, {prefix + k: v for prefix in ('GAMENIGHT_MEDIA_S3_', 'WARP_RECORDINGS_S3_')
                                         for k, v in config.items()}):
                store = storage.Bucket(archive=True)
                client = store.client
                client.create_bucket(Bucket=store.bucket)
                client.put_bucket_versioning(Bucket=store.bucket, VersioningConfiguration={'Status': 'Enabled'})
                storage.archive(self.game, self.originals)
                storage.archive(self.game, self.originals)
                self.assertEqual(len(client.list_object_versions(Bucket=store.bucket)['Versions']), 3)
                storage.fetch(self.game, self.cooked)
                self.assertEqual(list(self.cooked.iterdir()), [self.object])
                self.assertEqual(self.object.read_bytes(), self.clip.read_bytes())
                client.put_object(Bucket=store.bucket, Key=storage.PREFIX + 'cooked/' + self.object.name, Body=b'corrupt')
                with self.assertRaisesRegex(ValueError, 'SHA-256'):
                    storage.archive(self.game, self.originals)
                with self.assertRaisesRegex(ValueError, 'SHA-256'):
                    storage.fetch(self.game, self.cooked)


if __name__ == '__main__':
    unittest.main()
