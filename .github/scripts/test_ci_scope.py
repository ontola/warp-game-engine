"""Test the selector against the real workspace, shelf and release workflow."""
from pathlib import Path
from functools import cache
import re
import runpy
import unittest
from unittest.mock import patch

from ci_scope import changed, commands, plan, windows_specific, workspace


@cache
def release_paths():
    # Only the simple *, ** and ! forms used in play-release.yml.
    workflow = Path('.github/workflows/play-release.yml').read_text()
    block = workflow.split('    paths:\n', 1)[1].split('  workflow_dispatch:', 1)[0]
    return re.findall(r"^      - '([^']+)'$", block, re.M)


def play_filter(path):
    selected = False
    for pattern in release_paths():
        glob = re.escape(pattern.removeprefix('!'))
        glob = glob.replace(r'\*\*', '.*').replace(r'\*', '[^/]*')
        if re.fullmatch(glob, path):
            selected = not pattern.startswith('!')
    return selected


class CiScope(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.crates = workspace()

    def scope(self, *paths):
        return plan(paths, self.crates)

    def test_every_store_game_is_packaged_awaited_and_published(self):
        ci = Path('.github/workflows/ci.yml').read_text()
        store = Path('.github/workflows/publish-splitscreen-club.yml').read_text()
        published = set(re.findall(r'[\w-]+', re.search(r'game: \[(.*?)\]', store, re.S)[1]))
        packaged = set(re.findall(r"'([\w-]+)'", re.search(
            r"Package the Luau games.*?foreach \(\$game in (.*?)\)", ci, re.S)[1]))
        awaited = set(re.search(r'for game in (.*?);', store)[1].split())
        self.assertEqual(published, packaged)
        self.assertEqual(published | {'sideways', 'hello-warp'}, awaited)
        mac = Path('.github/workflows/mac-packages.yml').read_text()
        self.assertEqual(published, set(re.search(r'for game in (.*?);', mac)[1].split()))
        self.assertEqual(published, set(re.findall(r'[\w-]+', re.search(r'mac-store:.*?game: \[(.*?)\]', store, re.S)[1])))
        for game in published:
            self.assertIn(f'path: build/{game}-windows.zip', ci)
            self.assertTrue(self.scope(f'games/{game}/main.luau')['windows'], game)

    def test_shelf_matches_real_build_and_native_release_tests(self):
        release = runpy.run_path('engine/tools/play-release.py')
        luau, rust = release['default_shelf']()
        for folder in luau + rust:
            self.assertTrue(play_filter(f'games/{folder}/assets/cover.png'), folder)
        for target, _ in release['NATIVE_TESTS']:
            self.assertTrue(play_filter(f'engine/crates/warp/tests/{target}.rs'), target)
        for path in ('engine/tools/play-smoke-room.cjs', 'engine/crates/app/src/web.rs',
                     'engine/docs/kit.md', 'engine/crates/warp/kit/bot.luau', 'Cargo.lock',
                     'lobbies/game-room/host/web/game-worker.js', 'games/warp-theft-auto/assets/CREDITS.md'):
            self.assertTrue(play_filter(path), path)

    def test_unrelated_push_cannot_displace_pending_release(self):
        for path in ('engine/docs/motion.md', 'games/human-portraits/main.luau',
                     'engine/crates/render/examples/probe.rs', 'engine/tools/host/promote-play.py',
                     'games/growing-guns/quest/src/lib.rs', 'lobbies/game-room/android/src/lib.rs',
                     'engine/crates/warp/tests/online.rs', 'engine/crates/architecture/src/lib.rs'):
            self.assertFalse(play_filter(path), path)
        self.assertTrue(play_filter('games/warp-theft-auto/main.luau'))

    def test_club_page_without_windows_or_native_compilation(self):
        scope = self.scope('lobbies/game-room/host/web/index.html')
        self.assertTrue(scope['page'])
        self.assertFalse(scope['windows'] or scope['rust'])
        self.assertEqual(list(commands(scope)), [])

    def test_engine_dependants_and_test_only_changes(self):
        scope = self.scope('engine/crates/body/src/lib.rs')
        self.assertTrue({'body', 'app', 'warp', 'cli', 'game-room-host'} <= set(scope['packages']))
        self.assertTrue(scope['windows'])
        self.assertFalse(scope['page'])
        scope = self.scope('engine/crates/warp/tests/online.rs')
        self.assertEqual(scope['packages'], ['warp'])
        self.assertFalse(scope['windows'])
        self.assertIn('warp', self.scope('engine/docs/kit.md')['packages'])

    def test_browser_build_for_everything_the_lobby_compiles(self):
        for path in ('engine/crates/app/src/costs.rs', 'games/spaceracer/sim/src/lib.rs', 'engine/tools/build-web.py', 'Cargo.lock'):
            self.assertTrue(self.scope(path)['web'], path)
        for path in ('games/hexstead/main.luau', 'engine/docs/status.md', 'engine/crates/warp/tests/online.rs'):
            self.assertFalse(self.scope(path)['web'], path)

    def test_luau_lab_and_published_games(self):
        scope = self.scope('games/human-portraits/main.luau')
        self.assertFalse(scope['workspace'] or scope['windows'] or scope['page'])
        self.assertEqual(scope['games'], ['games/human-portraits'])
        self.assertIn('games/human-portraits', list(commands(scope))[-1])
        self.assertTrue(self.scope('games/dead-miles/main.luau')['windows'])
        self.assertEqual(self.scope('games/motion-lab/main.luau')['integration'], ['motion_lab'])
        scope = self.scope('games/warp-theft-auto/main.luau')
        self.assertIn('warp', scope['packages'])
        self.assertIn('assets', scope['packages'])
        self.assertTrue(scope['windows'])  # packaged for the store

    def test_rust_game_and_shared_determinism(self):
        scope = self.scope('games/spaceracer/app/src/lib.rs')
        self.assertIn('spaceracer-app', scope['packages'])
        self.assertIn('game-room-host', scope['packages'])
        self.assertNotIn('cli', scope['packages'])
        self.assertFalse(scope['windows'])
        scope = self.scope('games/sideways/web/src/lib.rs')
        self.assertIn('game-room-host', scope['packages'])
        self.assertFalse(scope['windows'])
        scope = self.scope('games/sideways/assets/textures/tree.png')
        self.assertTrue({'assets', 'render'} <= set(scope['packages']))
        self.assertTrue(scope['windows'])
        scope = self.scope('games/sideways/determinism/src/lib.rs')
        self.assertTrue({'cli', 'spaceracer', 'spellstorm', 'game-room'} <= set(scope['packages']))

    def test_tools_docs_and_combined_push(self):
        self.assertFalse(self.scope('engine/docs/overview.md')['rust'])
        self.assertTrue(self.scope('engine/tools/frame-budget.py')['tools'])
        # Docs and a new game folder run the docs and INDEX.md tests, no Rust.
        for path in ('engine/docs/overview.md', 'INDEX.md', 'AGENTS.md'):
            scope = self.scope(path)
            self.assertTrue(scope['tools'], path)
            self.assertFalse(scope['rust'] or scope['windows'] or scope['page'], path)
        self.assertTrue(self.scope('games/pocket-aces/main.luau')['tools'])
        scope = self.scope('engine/crates/kern/src/lib.rs', 'lobbies/game-room/host/web/index.html')
        self.assertTrue(scope['windows'] and scope['rust'] and scope['page'])

    def test_manual_first_push_or_unavailable_diff_runs_full_suite(self):
        for base in (None, '', '0' * 40, 'missing-commit'):
            scope = plan(changed(base), self.crates)
            self.assertTrue(scope['page'] and scope['windows'] and scope['tools'])
            self.assertIn('--workspace', list(commands(scope))[0])

    def test_pull_requests_build_windows_only_for_windows_changes(self):
        for path in ('games/sideways/tools/package-windows.ps1', 'engine/crates/warp/Cargo.toml', 'Cargo.lock',
                     'engine/crates/render/src/dlss.rs', 'games/dead-miles/samples.lock', '.github/workflows/ci.yml'):
            self.assertTrue(windows_specific([path]), path)
        self.assertTrue(windows_specific(None))
        self.assertFalse(windows_specific(['engine/crates/render/src/shaders/shade.wgsl', 'games/dead-miles/main.luau',
                                           'engine/crates/render/src/hdr.rs']))

    def test_rename_checks_both_old_and_new_paths(self):
        with patch('ci_scope.subprocess.run') as git:
            git.return_value.returncode = 0
            git.return_value.stdout = b'games/dead-miles/file.luau\0games/human-lab/file.luau\0'
            scope = plan(changed('1234'), self.crates)
            self.assertTrue(scope['windows'])
            self.assertEqual(len(scope['games']), 2)
            self.assertIn('--no-renames', git.call_args.args[0])


if __name__ == '__main__':
    unittest.main()
