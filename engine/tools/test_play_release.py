"""The CI stages of play-release.py: shards cover the shelf, merged checks."""
import json
import runpy
import tempfile
import unittest
from pathlib import Path

release = runpy.run_path(str(Path(__file__).with_name('play-release.py')))


def web(games):
    folder = Path(tempfile.mkdtemp())
    (folder / 'games').mkdir()
    library = [{'folder': g} for g in games] + [{'folder': 'godot-thing', 'web_entry': 'x.html'}]
    (folder / 'games/library.json').write_text(json.dumps(library))
    return folder


def stage(name, checks):
    return {'stage': name, 'checks': [{'name': n, 'ok': ok, 'detail': d} for n, ok, d in checks]}


class Shards(unittest.TestCase):
    def test_every_shelf_game_in_one_chromium_shard_and_in_firefox(self):
        shelf = ['neon-siege', 'sideways', 'spaceracer', 'spellstorm', 'growing-guns', 'brand-new']
        w = web(shelf)
        chromium = [g for n, (b, _) in release['SHARDS'].items() if b == 'chromium' for g in release['shard_games'](n, w)]
        self.assertEqual(sorted(chromium), sorted(shelf))
        self.assertEqual(release['shard_games']('firefox', w), shelf)
        self.assertIn('brand-new', release['shard_games']('chromium-rest', w))


class Merge(unittest.TestCase):
    def stages(self, room_ok=True):
        rest = [n for n in release['SHARDS'] if n not in ('chromium-rest', 'firefox', 'chromium-sideways')]
        stages = [stage('bundle', [('version', True, 'v')]), stage('native', [('native:x', True, 'passed')]),
                  stage('chromium-rest', [('browser:room', True, 'first frame'), ('browser:a', True, 'ok a')]),
                  stage('chromium-sideways', [('browser:room', room_ok, 'slow room'), ('browser:sideways', True, 'ok')]),
                  stage('firefox', [('firefox:room', True, ''), ('firefox:a', True, ''), ('firefox:sideways', True, '')])]
        stages += [stage(n, [('browser:room', True, 'r')]) for n in rest]
        return stages

    def test_a_check_in_several_shards_passes_only_if_it_passed_in_all(self):
        merged = {r['name']: r for r in release['merge_checks'](self.stages(room_ok=False), web(['a', 'sideways']))}
        self.assertFalse(merged['browser:room']['ok'])
        self.assertIn('[chromium-sideways] slow room', merged['browser:room']['detail'])
        self.assertTrue(merged['browser:a']['ok'])
        self.assertEqual(merged['browser:a']['detail'], 'ok a')

    def test_all_passing(self):
        merged = release['merge_checks'](self.stages(), web(['a', 'sideways']))
        self.assertTrue(all(r['ok'] for r in merged), [r for r in merged if not r['ok']])

    def test_a_missing_stage_or_game_fails(self):
        stages = [s for s in self.stages() if s['stage'] != 'native']
        merged = {r['name']: r for r in release['merge_checks'](stages, web(['a', 'sideways', 'b']))}
        self.assertFalse(merged['stage:native']['ok'])
        self.assertFalse(merged['browser:b']['ok'])
        self.assertFalse(merged['firefox:b']['ok'])


if __name__ == '__main__':
    unittest.main()
