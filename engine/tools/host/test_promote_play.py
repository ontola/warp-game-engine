"""Offline tests for the Linux /play/ host. All releases and links live in a temporary directory."""
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch


def archive(version):
    data = json.dumps({'version': version}).encode()
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode='w:gz') as package:
        info = tarfile.TarInfo('warp-web/version.json')
        info.size = len(data)
        package.addfile(info, io.BytesIO(data))
    return buf.getvalue()


class AutoPromotion(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        spec = importlib.util.spec_from_file_location('play', Path(__file__).with_name('promote-play.py'))
        self.play = p = importlib.util.module_from_spec(spec)
        with patch.dict(os.environ, GAMENIGHT_SRV=root.name):
            spec.loader.exec_module(p)
        self.baseline = p.RELEASES / 'baseline'
        self.baseline.mkdir(parents=True)
        (self.baseline / 'version.json').write_text('{"version":"base"}')
        (self.baseline / 'release.json').write_text(json.dumps(
            {'version': 'base', 'repository': p.REPO, 'commit': '1' * 40}))
        p.LIVE.symlink_to(self.baseline)
        self.runs, self.releases, self.downloads = [], [], []
        self.responses = {f'{p.API}/releases': self.releases,
                          f'{p.API}/actions/workflows/play-release.yml/runs': {'workflow_runs': self.runs}}
        for obj, name, effect in [(p.urllib.request, 'urlopen', self.urlopen),
                                  (p, 'public_version', p.live_version), (p.time, 'sleep', lambda _: None)]:
            mocked = patch.object(obj, name, side_effect=effect)
            mocked.start()
            self.addCleanup(mocked.stop)

    def urlopen(self, request, timeout):
        url = request if isinstance(request, str) else request.full_url
        url = url.split('?')[0]
        if url.endswith('warp-web.tar.gz'):
            self.downloads.append(url)
        value = self.responses[url]  # Any unexpected request fails the test.
        return io.BytesIO(value if isinstance(value, bytes) else json.dumps(value).encode())

    def candidate(self, number, *, job='success', **overrides):
        p = self.play
        sha = f'{number:x}' * 40
        version = f'{sha[:8]}-build'
        self.runs.append(dict({'run_number': number, 'id': number, 'head_sha': sha,
                               'head_branch': 'main', 'event': 'push', 'path': p.WORKFLOW,
                               'repository': {'full_name': p.REPO}, 'html_url': 'https://example.test/',
                               'status': 'completed', 'conclusion': 'success'}, **overrides))
        base = f'https://example.test/{number}/'
        assets = [{'name': name, 'browser_download_url': base + name}
                  for name in ('release.json', 'warp-web.tar.gz')]
        self.releases.append({'prerelease': True, 'draft': False, 'tag_name': f'play-{sha[:12]}',
                              'target_commitish': sha, 'assets': assets})
        bundle = archive(version)
        manifest = {'commit': sha, 'repository': p.REPO, 'run_id': number, 'version': version,
                    'subject': 'test', 'archive': {'sha256': hashlib.sha256(bundle).hexdigest()},
                    'passed': True, 'checks': [{'name': name, 'ok': True} for name in p.REQUIRED]}
        self.responses[base + 'release.json'] = manifest
        self.responses[base + 'warp-web.tar.gz'] = bundle
        self.responses[f'{p.API}/actions/runs/{number}/jobs'] = {'jobs': [
            {'name': 'release', 'conclusion': job,
             'steps': [{'name': 'Publish the candidate', 'conclusion': 'success'}]},
            {'name': 'webkit', 'conclusion': None}]}
        self.responses[f'{p.API}/compare/{sha}...main'] = {'status': 'ahead'}
        for previous in range(1, number):
            self.responses[f'{p.API}/compare/{format(previous, "x") * 40}...{sha}'] = {'status': 'ahead'}
        return manifest

    def test_newest_eligible_push_wins_while_webkit_runs(self):
        self.candidate(2)
        selected = self.candidate(3, status='in_progress', conclusion=None)
        self.candidate(4, event='workflow_dispatch')
        self.candidate(5, head_branch='feature')
        self.candidate(6, conclusion='failure')
        self.candidate(7, job='failure', status='in_progress', conclusion=None)
        self.candidate(8)['run_id'] = 999  # Tag already existed from a different run.
        self.play.promote('auto', False)
        self.assertEqual(self.play.live_commit(), selected['commit'])
        self.assertEqual(len(self.downloads), 1)

    def test_live_or_older_run_never_replaces_live(self):
        self.candidate(1)
        self.candidate(0, run_attempt=2)
        self.play.promote('auto', False)
        self.assertFalse(self.downloads)
        self.assertFalse(self.play.HISTORY.exists())

    def test_green_rerun_skipping_publication_is_ignored(self):
        p = self.play
        self.candidate(2, run_attempt=2)
        jobs = self.responses[f'{p.API}/actions/runs/2/jobs']['jobs']
        jobs[0]['steps'][0]['conclusion'] = 'skipped'
        p.promote('auto', False)
        self.assertFalse(self.downloads)

    def test_diverged_from_main_never_downloads(self):
        p = self.play
        candidate = self.candidate(2)
        self.responses[f'{p.API}/compare/{candidate["commit"]}...main'] = {'status': 'diverged'}
        with self.assertRaisesRegex(SystemExit, 'not on main'):
            p.promote('auto', False)
        self.assertFalse(self.downloads)

    def test_stale_candidate_when_live_run_is_outside_results(self):
        p = self.play
        stale = self.candidate(0)
        self.responses[f'{p.API}/compare/{p.live_commit()}...{stale["commit"]}'] = {'status': 'behind'}
        p.promote('auto', False)
        self.assertFalse(self.downloads)

    def test_no_baseline(self):
        self.play.LIVE.unlink()
        with self.assertRaises(SystemExit):
            self.play.promote('auto', False)
        self.play.urllib.request.urlopen.assert_not_called()

    def test_dry_run_checks_manifest_without_downloading(self):
        candidate = self.candidate(2)
        self.play.promote('auto', True)
        candidate['checks'][0]['ok'] = False
        with self.assertRaisesRegex(SystemExit, 'release check'):
            self.play.promote('auto', True)
        self.assertFalse(self.downloads)
        self.assertEqual(list(self.play.RELEASES.iterdir()), [self.baseline])

    def test_bad_archive_never_switches(self):
        candidate = self.candidate(2)
        bad = archive('other-build')
        self.responses['https://example.test/2/warp-web.tar.gz'] = bad
        with self.assertRaisesRegex(SystemExit, 'checksum mismatch'):
            self.play.promote('auto', False)
        candidate['archive']['sha256'] = hashlib.sha256(bad).hexdigest()
        with self.assertRaisesRegex(SystemExit, 'another build'):
            self.play.promote('auto', False)
        self.assertEqual(self.play.LIVE.resolve(), self.baseline)
        self.assertFalse(self.play.HOLD.exists())

    def check_hold_and_resume(self):
        p = self.play
        self.assertEqual(p.LIVE.resolve(), self.baseline)
        self.assertEqual(p.HOLD.read_text().strip(), '2' * 40)
        p.promote('auto', False)
        self.assertEqual(len(self.downloads), 1)
        newer = self.candidate(3)
        p.promote('auto', False)
        self.assertEqual(p.live_commit(), newer['commit'])
        self.assertFalse(p.HOLD.exists())

    def test_public_failure_restores_and_holds(self):
        p = self.play
        self.candidate(2)
        with patch.object(p, 'public_version', return_value='base'):
            with self.assertRaisesRegex(SystemExit, 'restored'):
                p.promote('auto', False)
        self.assertEqual(p.history_targets(), [str(self.baseline)])
        self.assertIn(' restore ', p.HISTORY.read_text())
        self.check_hold_and_resume()

    def test_manual_rollback_holds_until_next_push(self):
        self.candidate(2)
        self.play.promote('auto', False)
        self.play.rollback(False)
        self.check_hold_and_resume()


if __name__ == '__main__':
    unittest.main()
