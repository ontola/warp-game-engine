"""Choose native, game and club checks. Run from the repository root."""
import json
import os
from pathlib import Path
import subprocess
import sys


def workspace():
    # Keep target-specific and test dependencies. Missing an edge is worse
    # than running an extra small test crate on Linux.
    data = json.loads(subprocess.check_output([
        'cargo', 'metadata', '--format-version', '1', '--offline', '--locked', '--no-deps']))
    root = Path(data['workspace_root'])
    return {
        Path(p['manifest_path']).parent.relative_to(root).as_posix(): (
            p['name'], {d['name'] for d in p['dependencies'] if d.get('path')})
        for p in data['packages']
    }


def changed(base):
    # For a PR checkout HEAD is the tested merge. For a push, diff the
    # whole push. Count both sides of renames, including moved-out files.
    if not base or not base.strip('0'):
        return None
    diff = subprocess.run(['git', 'diff', '--name-only', '--no-renames', '-z', base, 'HEAD', '--'],
                          capture_output=True)
    if diff.returncode:
        print('Diff unavailable, running all checks', file=sys.stderr)
        return None
    return [path for path in os.fsdecode(diff.stdout).split('\0') if path]


def plan(paths, crates):
    full = paths is None
    windows = page = web = tools = False
    sources, tests, games, integration = set(), set(), set(), set()

    def select_crate(path):
        owner = max((d for d in crates if path.startswith(d + '/')), key=len, default=None)
        if owner is None:
            return False
        if path[len(owner) + 1:].startswith(('tests/', 'examples/', 'benches/')):
            tests.add(crates[owner][0])
        else:
            sources.add(crates[owner][0])
        return True

    for path in paths or ():
        # The docs and INDEX.md tests: links, and every guide and game listed.
        tools |= path.endswith(('.md', '/main.luau'))
        if path in ('Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'rust-toolchain',
                    '.github/workflows/ci.yml', '.github/scripts/ci_scope.py') or path.startswith(
                    ('.cargo/', 'engine/vendor/', 'engine/assets/', 'engine/licenses/')):
            full = True
        elif path.startswith('lobbies/game-room/host/web/'):
            page = True
        elif path.startswith('games/'):
            folder = '/'.join(path.split('/')[:2])
            members = {name for d, (name, _) in crates.items() if d.startswith(folder + '/')}
            if members:
                # Several games are compiled into the lobby. Sideways'
                # gdcompat is also a dependency of other games.
                if not select_crate(path):
                    # Game assets are shared across the game's own crates.
                    tests.update(members)
                    windows |= folder == 'games/sideways'
                if path.startswith('games/sideways/assets/'):
                    tests.update(('assets', 'render'))  # test fixtures
                if path.startswith(('games/growing-guns/sounds/', 'games/sideways/data/')):
                    tests.add('audio')
            elif (Path(folder) / 'main.luau').is_file():
                games.add(folder)
                windows |= folder in ('games/hello-warp', 'games/bombing-bugs',
                                      'games/dead-miles', 'games/relay-keepers',
                                      'games/neon-siege', 'games/stack-together',
                                      'games/downhill-rush', 'games/goose-trail',
                                      'games/hexstead', 'games/hidden-armies',
                                      'games/pocket-aces', 'games/hollowhearth',
                                      'games/warp-theft-auto', 'games/volley-trouble',
                                      'games/bubble-buddies', 'games/neon-trails')
                if folder == 'games/warp-theft-auto':
                    tests.update(('warp', 'assets'))
                elif folder == 'games/motion-lab':
                    integration.add('motion_lab')
                else:
                    integration.add('game')
                    if folder == 'games/hello-warp':
                        integration.add('headless')
                if path.endswith('.wgsl'):
                    tests.add('render')
            else:
                full = True  # unknown or deleted game
        elif path == 'engine/docs/kit.md':
            sources.add('warp')  # include_str! in starter.rs
        elif path in ('engine/docs/building-and-running.md', 'engine/docs/renderer-switches.md'):
            tests.add('render')
        elif path.startswith('engine/tools/') and not path.startswith('engine/tools/engine-generator/'):
            tools = True
            page |= path.endswith('.cjs') or path == 'engine/tools/build-web.py'
            web |= path == 'engine/tools/build-web.py'
        elif path.startswith(('engine/crates/', 'engine/tools/engine-generator/', 'lobbies/')):
            if not select_crate(path):
                full = True

    # Cargo runs a selected package's tests, not its dependants' tests.
    while True:
        consumers = {name for name, deps in crates.values() if deps & sources}
        if consumers <= sources:
            break
        sources.update(consumers)
    tests.update(sources)
    windows |= bool(sources & {'warp', 'cli'})
    return dict(workspace=full, packages=sorted(tests), games=sorted(games),
                integration=[] if full or 'warp' in tests else sorted(integration),
                rust=full or bool(tests or games), page=full or page,
                web=full or web or 'game-room-host' in sources,
                tools=full or tools, windows=full or windows)


def windows_specific(paths, root=Path('.')):
    """Can this change break Windows while Linux passes? Pull requests build
    the Windows packages only then; every push to main that can change a
    package still builds them (plan)."""
    if paths is None:
        return True
    for path in paths:
        if (path.endswith(('.ps1', '.bat', '.cmd', 'Cargo.toml', 'Cargo.lock', 'build.rs', 'samples.lock'))
                or 'windows' in path.lower()
                or path.startswith(('.cargo/', 'engine/vendor/', 'rust-toolchain'))
                or path in ('.github/workflows/ci.yml', '.github/scripts/ci_scope.py')):
            return True
        if path.endswith('.rs') and (root / path).is_file():
            text = (root / path).read_text(errors='replace')
            if any(mark in text for mark in ('cfg(windows', 'target_os = "windows"', 'target_os="windows"', 'cfg!(windows', 'windows_sys', 'not(windows')):
                return True
    return False


def commands(scope):
    if scope['workspace'] or scope['packages']:
        packages = ['--workspace'] if scope['workspace'] else [
            arg for package in scope['packages'] for arg in ('-p', package)]
        # nextest runs the test binaries side by side (cargo test runs them
        # one after another); --all-targets has no doctests in either.
        yield ['cargo', 'nextest', 'run', '--locked', *packages, '--all-targets', '--no-fail-fast']
    if scope['integration']:
        targets = [arg for test in scope['integration'] for arg in ('--test', test)]
        yield ['cargo', 'nextest', 'run', '--locked', '-p', 'warp', '--no-fail-fast', *targets]
    for folder in scope['games']:
        yield ['cargo', 'run', '--locked', '-p', 'warp', '--bin', 'warp', '--', 'check', folder, '--ticks', '120']


if __name__ == '__main__':
    if sys.argv[1:] == ['test']:
        failed = False
        for command in commands(json.loads(os.environ['CI_SCOPE'])):
            print(' '.join(command), flush=True)
            failed |= subprocess.run(command).returncode != 0
        sys.exit(int(failed))
    paths = changed(os.getenv('BASE_SHA'))
    scope = plan(paths, workspace())
    if os.getenv('GITHUB_EVENT_NAME') == 'pull_request':
        scope['windows'] &= windows_specific(paths)
    if os.getenv('GITHUB_EVENT_NAME') == 'schedule':
        scope['windows'] = False  # no package distribution from the nightly suite
    print(json.dumps(scope, indent=2))
    if os.getenv('GITHUB_OUTPUT'):
        with open(os.environ['GITHUB_OUTPUT'], 'a') as output:
            print('scope=' + json.dumps(scope), file=output)
