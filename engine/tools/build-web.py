#!/usr/bin/env python3
"""Build terrain_fly (or another example: --example) for the browser
(wasm32 + WebGPU) into build/web.

Needs the wasm32-unknown-unknown target (rustup target add
wasm32-unknown-unknown), clang (for meshoptimizer's C++) and wasm-bindgen-cli
at the wasm-bindgen version in Cargo.lock (the script says which). --serve
then serves build/web on http://localhost:8790 (WebGPU needs localhost or
HTTPS). See engine/docs/browser.md.

    build-web.py --package architecture --example house_view --glb fzk-haus.glb --glb house.glb
builds the house viewer with those GLBs in assets/ (open ?house=fzk-haus).

    build-web.py --warp [--games neon-siege,stack-together] --serve
builds Splitscreen Club for the browser: the Game Room lobby
(lobbies/game-room/host) with those Luau game folders on
its shelf (?game=neon-siege starts in that game). --bare leaves the room
out (engine/crates/warp/examples/warp_web.rs: the games and a picker). Luau is C++ that needs a C and
C++ standard library: wasi-libc and libc++ for wasm32 (Debian/Ubuntu:
apt install wasi-libc libc++-dev-wasm32 libclang-rt-dev-wasm32, or
WASI_SYSROOT=a wasi-sdk share/wasi-sysroot).

    build-web.py --warp --check
only compiles that build's Rust and writes nothing: the CI check on pull
requests, about three minutes from cold.
"""
import argparse
import hashlib
import json
import time
import tomllib
import os
import re
import shutil
import subprocess
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / 'build/web'
# The ground textures terrain_fly reads (WEB_TEXTURES in the example).
# Browsers keep an AudioContext suspended until the player clicks or
# presses a key on the page (a gamepad button does not count): remember
# every context the engine makes and resume them on the first such event.
AUDIO_UNLOCK = '''<script>
(() => {
  const made = [], Real = window.AudioContext || window.webkitAudioContext;
  if (!Real) return;
  let holding = false, generation = 0;
  // Keep the user's volume and voice-chat ducking independent of a load.
  // A parked game can reuse its context after returning from the room.
  window.warpAudioHold = () => {
    holding = true;
    ++generation;
    for (const c of made) if (c.warpGate && c.state !== 'closed') c.warpGate.gain.value = 0;
  };
  // Game sound goes through one gain per context, so voice chat can play
  // the game softer while another couch talks (voice.js, window.warpDuck).
  const realDestination = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Real.prototype), 'destination') || Object.getOwnPropertyDescriptor(Real.prototype, 'destination');
  window.AudioContext = class extends Real {
    // Made while a game is prepared beside the room (app::web::mute_progress):
    // suspended, also when the game asks to resume, until it is on screen.
    constructor(...a) { super(...a); made.push(this); if (window.warpAudioAside) { this.warpAside = window.warpAudioAside; Real.prototype.suspend.call(this).catch(() => {}); } }
    // Explicit CPAL pause (Start or parked). Browser activation is not a
    // request to keep playing, and a loading fade cannot cancel a pause.
    suspend() { this.warpPaused = true; return super.suspend(); }
    resume() {
      if (this.warpPaused && holding) this.warpAside = 'play';
      this.warpPaused = false;
      return this.warpAside ? Promise.resolve() : super.resume();
    }
    get destination() {
      const real = realDestination.get.call(this);
      if (!this.warpGain) {
        this.warpGain = this.createGain();
        this.warpGate = this.createGain();
        this.warpGate.gain.value = holding ? 0 : 1;
        this.warpGain.connect(this.warpGate);
        this.warpGate.connect(real);
        for (const k of ['maxChannelCount']) Object.defineProperty(this.warpGain, k, { value: real[k] });
      }
      return this.warpGain;
    }
  };
  window.warpAudioReal = Real;
  // On a game's first frame: what was held for it ("play"), and with all,
  // what was prepared beside the room ("prepare").
  window.warpAudioShow = all => {
    const ticket = ++generation;
    const pending = c => c.warpAside === 'play' || (all && c.warpAside);
    const reveal = () => {
      if (ticket !== generation) return;
      // The GPU completion callback can precede both browser compositing
      // and the CSS fade. Check the real overlay, including reduced motion.
      for (const id of ['warp-progress','warp-curtain']) {
        const el = document.getElementById(id);
        if (el && getComputedStyle(el).visibility !== 'hidden' && getComputedStyle(el).opacity > 0) {
          requestAnimationFrame(reveal);
          return;
        }
      }
      holding = false;
      for (const c of made) if (c.warpGate && c.state !== 'closed') c.warpGate.gain.value = 1;
      // Start may be released while the game is still fading in.
      for (const c of made.filter(pending)) {
        c.warpAside = false;
        if (!c.warpPaused && c.state !== 'closed') Real.prototype.resume.call(c).catch(() => {});
      }
    };
    if (holding || made.some(pending)) requestAnimationFrame(() => requestAnimationFrame(reveal));
  };
  window.warpDuck = level => made.forEach(c => c.warpGain && c.warpGain.gain.setTargetAtTime(level, c.currentTime, 0.12));
  // A closed context (a game's sound that was dropped, such as the copy a
  // built-in game is prepared with) leaves the list: resuming it throws.
  const resume = () => {
    for (let i = made.length - 1; i >= 0; i--) if (made[i].state === 'closed') made.splice(i, 1);
    made.forEach(c => c.state !== 'running' && !c.warpAside && !c.warpPaused && c.resume().catch(() => {}));
  };
  for (const e of ['pointerdown', 'keydown', 'touchend']) addEventListener(e, resume, { capture: true });
  window.warpAudio = made;
})();
</script>
'''

# The --warp page's buttons: each game switches in the running engine
# (switch_game), without a reload; with the room, "room" goes back to it
# (back_to_room, as Back on a pad).
WARP_PICKER = '''<div id="warp-games" style="position:fixed;top:8px;right:8px;display:flex;gap:6px;flex-wrap:wrap;justify-content:flex-end;max-width:70vw"></div>
<script type="module">
const bar = document.getElementById('warp-games');
const games = await (await fetch('games/index.json')).json();
const room = ROOM;
if (room) {
  for (const g of await window.clubGameLibrary()) {
    if ((g.web_entry || g.builtin) && !games.includes(g.folder)) games.push(g.folder);
  }
}
const current = () => new URLSearchParams(location.search).get('game') || (room ? 'room' : games[0]);
const paint = () => { for (const b of bar.children) b.style.background = b.dataset.game === current() ? '#8fd19e' : '#222'; };
for (const g of (room ? ['room'] : []).concat(games)) {
  const b = document.createElement('button');
  b.textContent = g; b.dataset.game = g;
  b.style.cssText = 'font:12px monospace;color:#ddd;border:1px solid #555;border-radius:4px;padding:4px 8px;cursor:pointer';
  b.onclick = () => {
    if (!window.warp) return;
    const q = new URLSearchParams(location.search);
    if (g === 'room') q.delete('game'); else q.set('game', g);
    history.replaceState(null, '', '?' + q);
    paint(); b.blur();
    if (g === 'room') window.warp.back_to_room(); else window.warp.switch_game(g);
  };
  bar.appendChild(b);
}
paint();
</script>
'''

# Luau games the --warp build serves by default, and folders it leaves out.
WARP_GAMES = ['neon-siege', 'stack-together', 'neon-trails', 'relay-keepers', 'dead-miles', 'warp-theft-auto']
SKIP = {'scripts', 'tests', 'docs', 'build'}
TEXTURES = ['grass_ground', 'forest_leaves_02', 'forest_ground_04', 'rock_face_03', 'gravel_ground_01', 'mossy_rock']

# An old index.html from the browser's cache: load the current build instead
# (a new ?v= in the address is a new page for the cache).
VERSION_CHECK = """
<script>
fetch('version.json', { cache: 'no-store' }).then(r => r.ok ? r.json() : null).then(v => {
  const mine = document.documentElement.dataset.version;
  if (!v || !mine || v.version === mine) return;
  const q = new URLSearchParams(location.search);
  if (q.get('v') === v.version) return;
  q.set('v', v.version);
  location.replace(location.pathname + '?' + q + location.hash);
}).catch(() => {});
</script>"""

parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
parser.add_argument('--serve', action='store_true', help='serve build/web after building')
parser.add_argument('--no-build', action='store_true', help='only serve what is there')
parser.add_argument('--check', action='store_true', help='with --warp: only check that the Rust compiles for the browser')
parser.add_argument('--port', type=int, default=8790)
parser.add_argument('--package', default='app', help='crate of the example (default app)')
parser.add_argument('--example', default='terrain_fly', help='example to build (default terrain_fly)')
parser.add_argument('--glb', action='append', default=[], help='a GLB to copy into assets/, with its NAME.light.bin when present (house_view)')
parser.add_argument('--warp', action='store_true', help='build the Game Room with Luau games (lobbies/game-room/host)')
parser.add_argument('--local-playtest', action='store_true', help='with --warp: mark a local Game Room bundle and include offline F4 reports at /reports.html')
parser.add_argument('--sideways', action='store_true', help='build the Game Room with a Sideways-only shelf in build/sideways-web')
parser.add_argument('--bare', action='store_true', help='with --warp: the games without the room (examples/warp_web.rs)')
parser.add_argument('--games', default=','.join(WARP_GAMES), help='games/ folders to serve with --warp (comma separated)')
parser.add_argument('--luau-only', action='store_true', help='only include the selected Luau games on the browser shelf')
parser.add_argument('--web-game', action='append', nargs=3, default=[], metavar=('MANIFEST', 'ENTRY', 'COVER'),
                    help='with --warp: register a prebuilt HTML game from its gamenight.json, site-relative HTML path outside games/, and cover PNG (or -)')
parser.add_argument('--production-shelf', nargs=2, type=Path, metavar=('BALLKICKERS_REPO', 'FROG_FIGHTER_REPO'),
                    help='build the full /play/ Game Room shelf, including build/web exports from these two source checkouts')
parser.add_argument('--assets-only', metavar='DIR', help="with --warp: only the room's files and the games (no wasm, no page) into DIR: the Android host's bundle (build-android-host.py)")
args = parser.parse_args()
if args.local_playtest and (not args.warp or args.production_shelf or args.bare or args.assets_only):
    parser.error('--local-playtest requires a local --warp Game Room build')
if args.check and not args.warp:
    parser.error('--check requires --warp')
custom_shelf = bool(args.web_game or args.luau_only or args.games != ','.join(WARP_GAMES))
if args.sideways:
    if args.warp or args.production_shelf or args.assets_only or args.bare or custom_shelf:
        parser.error('--sideways selects a focused Game Room shelf')
    OUT = ROOT / 'build/sideways-web'
    args.warp = True
    args.games = ''
    custom_shelf = True
if args.production_shelf:
    if args.bare or args.assets_only or args.luau_only or args.games != ','.join(WARP_GAMES):
        parser.error('--production-shelf builds the full browser lobby; use --web-game for a custom shelf')
    args.warp = True
if args.assets_only:
    OUT = Path(args.assets_only).resolve()
if args.warp:
    args.package, args.example = ('warp', 'warp_web') if args.bare else ('game-room-host', 'browser')


def files_version(src, files):
    """A game's version when its gamenight.json names none: a hash of its files,
    so beta feedback is grouped per build."""
    h = hashlib.sha256()
    for f in files: h.update(f.encode()); h.update((src / f).read_bytes())
    return 'build-' + h.hexdigest()[:10]


def wasi_sysroot():
    """Include and library folders of wasi-libc and libc++ for wasm32."""
    roots = [Path(os.environ['WASI_SYSROOT'])] if os.environ.get('WASI_SYSROOT') else [Path('/usr')]
    for root in roots:
        for triple in ('wasm32-wasi', 'wasm32-wasip1'):
            inc, lib = root / 'include' / triple, root / 'lib' / triple
            if (inc / 'string.h').exists() and (lib / 'libc++.a').exists():
                return triple, inc, lib, lib, [inc / 'c++/v1']
            # wasi-sdk 34+: libc++ in lib/<triple>/noeh, its headers in
            # include/c++/v1 and include/<triple>/noeh/c++/v1.
            if (inc / 'string.h').exists() and (lib / 'noeh/libc++.a').exists():
                return triple, inc, lib, lib / 'noeh', [inc / 'noeh/c++/v1', root / 'include/c++/v1']
    sys.exit('Luau needs wasi-libc and libc++ for wasm32: apt install wasi-libc libc++-dev-wasm32 libclang-rt-dev-wasm32 (or WASI_SYSROOT=wasi-sdk/share/wasi-sysroot)')


def luau_env(env):
    """Compile Luau against wasi-libc and libc++, without C++ exception
    support. Lua errors use setjmp/longjmp instead (LUA_USE_LONGJMP), which
    clang lowers to WebAssembly exception handling (-wasm-enable-sjlj), so a
    Lua error unwinds to its pcall and the game carries on as natively; the
    runtime for that is script/web (setjmp.h, sjlj.c, longjmp.s). Only a
    C++ exception (a Luau compile error) still stops the game
    (script/src/web.rs). Hands the linker one libstdc++.a (what mlua-sys
    asks for) holding libc++, libc++abi, libc and that runtime."""
    triple, inc, lib, cxxlib, cxxinc = wasi_sysroot()
    cxx = ROOT / 'target/web-cxx'
    cxx.mkdir(parents=True, exist_ok=True)
    ar = shutil.which('llvm-ar') or next((shutil.which(f'llvm-ar-{v}') for v in range(30, 14, -1) if shutil.which(f'llvm-ar-{v}')), None)
    if not ar: sys.exit('llvm-ar is needed to combine libc++, libc++abi and libc')
    clang = os.environ.get('CC_wasm32_unknown_unknown') or shutil.which('clang')
    if not clang: sys.exit('clang is needed for wasm32')
    sjlj = ROOT / 'engine/crates/script/web'
    subprocess.run([clang, f'--target={triple}', '-O2', f'-isystem{inc}', '-c', sjlj / 'sjlj.c', '-o', cxx / 'sjlj.o'], check=True)
    subprocess.run([clang, f'--target={triple}', '-mexception-handling', '-c', sjlj / 'longjmp.s', '-o', cxx / 'longjmp.o'], check=True)
    # The runtime first, so a newer wasi-libc's own setjmp does not win half of it.
    script = ('CREATE libstdc++.a\n' + f'ADDMOD {cxx / "sjlj.o"}\nADDMOD {cxx / "longjmp.o"}\n' + ''.join(f'ADDLIB {(lib if name == "libc.a" else cxxlib) / name}\n' for name in ('libc++.a', 'libc++abi.a', 'libc.a'))
              + 'SAVE\nEND\n')
    (cxx / 'libstdc++.a').unlink(missing_ok=True)
    subprocess.run([ar, '-M'], input=script, text=True, cwd=cxx, check=True)
    env['LUAU_CXXFLAGS'] = f'--target={triple} ' + ''.join(f'-isystem {d} ' for d in cxxinc) + f'-isystem {inc} -I {sjlj} -DLUA_USE_LONGJMP=1 -mllvm -wasm-enable-sjlj -fexceptions -fignore-exceptions'
    env['RUSTFLAGS'] += f' -L {cxx}'


# Rust games built into the page's engine (lobbies/game-room/host/src/builtin.rs):
# `root` is what files.json is relative to (the game fetches
# games/NAME/files.json and those files), `files` globs below it, and its
# shelf entry: `meta` a gamenight.json (cover.png beside it) or the fields
# inline with `cover`.
RUST_GAMES = {
    'sideways': {
        'root': 'games/sideways',
        'files': [f'assets/cars/{name}.glb' for name in ('asti_stradale', 'mv6', 'toyama_xr')]
                 + ['assets/meshes/rock_moss_set_01.kmesh', 'assets/trees/cards/*.glb']
                 + [f'assets/textures/{name}_albedo.jpg' for name in ('forest_leaves_02', 'forrest_ground_03', 'grass_ground',
                                                                      'forest_ground_04', 'rock_face_03', 'gravel_ground_01',
                                                                      'stone_wall_04', 'mossy_rock')]
                 + ['assets/sky/sky_2k.hdr'],
        'texture_limit': 1024,
        'meta': 'games/sideways/gamenight.json',
        'cover': 'games/sideways/assets/gamenight/cover.png',
        'licenses': ['assets/licenses/CREDITS.txt', 'assets/licenses/LICENSE-CC-BY-4.0.txt', 'assets/licenses/OFL-BarlowCondensed.txt'],
    },
    'spellstorm': {'root': 'games/spellstorm/app/assets', 'files': ['kits/**/*', 'characters/**/*', 'sounds/**/*'],
                   'meta': 'games/spellstorm/store/gamenight.json'},
    'spaceracer': {'root': 'games/spaceracer', 'files': ['rules/*.luau'] + [f'assets/source/assets/{n}.png' for n in ('office-facade', 'corporate-posters', 'city-billboards', 'paint-wear')] + ['assets/trees/*.glb'],
                   'id': 'spaceracer', 'title': 'Space Racer', 'players': {'min': 1, 'max': 4, 'keyboard': True},
                   'cover': 'games/spaceracer/assets/source/assets/gamenight/cover.png'},
    # Keyboard and mouse or a controller: not playable on keys alone (no 'keyboard').
    'growing-guns': {'root': 'games/growing-guns', 'files': ['mods/base/*.luau', 'sounds/*.luau', 'assets/characters/player-rig.json', 'assets/characters/player.anim.bin'],
                     'id': 'growing-guns', 'title': 'Growing Guns', 'tagline': 'Fast arena FPS: the loser of each round picks the upgrade.',
                     'players': {'min': 1, 'max': 4, 'mouse': True}, 'cover': 'games/growing-guns/cover.png'},
}


def copy_games(names):
    """games/NAME for each Luau game, with files.json (its files),
    games/index.json (the names) and games/library.json (the room's shelf:
    the store id, folder, title and player counts from gamenight.json): the page fetches these."""
    import recordings
    out = OUT / 'games'
    browser_games = []
    for manifest, entry, cover in args.web_game:
        meta = json.loads(Path(manifest).read_text())
        game_id = meta['id']
        if not re.fullmatch(r'[a-z0-9][a-z0-9-]*', game_id):
            sys.exit(f'Invalid HTML game id: {game_id}')
        target = (OUT / entry).resolve()
        if (not target.is_relative_to(OUT.resolve()) or target.is_relative_to(out.resolve())
                or not target.is_file() or target.suffix.lower() != '.html'):
            sys.exit(f'{entry}: place the exported HTML inside {OUT} and outside its generated games/ folder')
        image = None if cover == '-' else Path(cover)
        if image and (not image.is_file() or image.resolve().is_relative_to(out.resolve())):
            sys.exit(f'{cover}: choose a cover file outside {out}')
        browser_games.append((meta, target.relative_to(OUT.resolve()).as_posix(), image))
    shutil.rmtree(out, ignore_errors=True)
    library = []
    for name in names:
        src = ROOT / 'games' / name
        if not (src / 'main.luau').exists():
            sys.exit(f'games/{name}: not a Luau game (no main.luau)')
        # Stage verified game-only bytes directly into the output. A clean
        # checkout can build from a private worker's cooked directory.
        required = recordings.stage(src, out / name)
        files = sorted(str(p.relative_to(src)).replace(os.sep, '/') for p in src.rglob('*')
                       if p.is_file() and p.relative_to(src).parts[0] not in SKIP
                       and (p.suffix != '.md' or p.stem.upper() in {'CREDITS', 'LICENSE', 'NOTICE'})
                       # Store media (clip, cover, screenshots) and editor types: not played.
                       and p.relative_to(src).parts[:2] != ('assets', 'gamenight') and not p.name.endswith('.d.luau'))
        for rel in files:
            if rel in required:
                continue
            (out / name / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(src / rel, out / name / rel)
        files = sorted(set(files).union(required))
        (out / name / 'files.json').write_text(json.dumps(files))
        # The cover (portrait PNG, 360x480) for the room's catalog; the rest
        # of the store media stays out.
        cover = src / 'assets' / 'gamenight' / 'cover.png'
        if cover.exists(): shutil.copy(cover, out / name / 'cover.png')
        # A gameplay screenshot for the room's TV (the store's gameplay.png).
        shot = src / 'assets' / 'gamenight' / 'gameplay.png'
        if shot.exists(): shutil.copy(shot, out / name / 'screenshot.png')
        kb = sum((out / name / f).stat().st_size for f in files) / 1024
        print(f'build/web/games/{name}: {len(files)} files, {kb:.0f} KB')
        meta = json.loads((src / 'gamenight.json').read_text()) if (src / 'gamenight.json').exists() else {}
        players = meta.get('players', {})
        lo, hi = players.get('min', 1), players.get('max', 4)
        library.append({'id': meta.get('id', name), 'folder': name, 'title': meta.get('title', name), 'tagline': meta.get('tagline', ''),
                         'players': f'{lo}-{hi}' if lo != hi else str(lo), 'min_players': lo, 'max_players': hi, 'has_cover': cover.exists(), 'has_screenshot': shot.exists(),
                         # Keyboard play (players.keyboard) and keyboard+mouse play (players.mouse) the game declares: the host
                         # tells a keyboard player when a game is made for controllers.
                         'keyboard': players.get('keyboard') is True, 'mouse': players.get('mouse') is True, 'shared_keyboard': players.get('shared_keyboard', 1),
                         # Bots the game brings itself (game.toml): they fill seats people leave empty.
                         # An open beta (gamenight.json "beta": true): the room labels it and asks the table for feedback afterwards.
                         'beta': meta.get('beta') is True, 'version': str(meta.get('version') or files_version(out / name, files)),
                         'bots': tomllib.loads((src / 'game.toml').read_text()).get('bots', 0) if (src / 'game.toml').exists() else 0})
    for name, game in ({} if args.luau_only else RUST_GAMES).items():
        # A Rust game built into the engine (lobbies/game-room/host/src/builtin.rs):
        # its files, files.json relative to its root, and its shelf entry.
        if (args.sideways and name != 'sideways') or (name == 'sideways' and (args.assets_only or args.bare)):
            continue
        src = ROOT / game['root']
        files = sorted({str(p.relative_to(src)).replace(os.sep, '/') for pattern in game['files'] for p in src.glob(pattern)
                        if p.is_file() and p.suffix not in ('.md', '.txt')})
        if name == 'sideways':
            maps = [rel.replace('_albedo.', suffix) for rel in files if '_albedo.' in rel
                    for suffix in ('_normal.', '_rough.')]
            files = sorted(files + [rel for rel in maps if (src / rel).is_file()])
        if not files: sys.exit(f'{name}: no files match {game["files"]} in {game["root"]}')
        for rel in files:
            target = out / name / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            if game.get('texture_limit') and target.suffix.lower() in ('.jpg', '.png'):
                from PIL import Image
                with Image.open(src / rel) as image:
                    limit = game['texture_limit']
                    if '_normal.' in rel or '_rough.' in rel:
                        limit //= 2
                    if max(image.size) > limit:
                        image.thumbnail((limit, limit), Image.Resampling.LANCZOS)
                        image.save(target, **({'quality': 90} if target.suffix == '.jpg' else {}))
                        continue
            shutil.copy(src / rel, target)
        if name == 'sideways':
            # Native grass uses the tuft at the bottom right of the Poly Haven atlas.
            from PIL import Image
            atlas = src / 'assets/grass'
            tuft = 'assets/grass/tuft.png'
            with Image.open(atlas / 'grass_medium_01_diff_2k.jpg') as colour, Image.open(atlas / 'grass_medium_01_alpha_2k.png') as mask:
                crop = (1160, 1778, 1674, 2048)
                patch = colour.crop(crop).convert('RGBA')
                patch.putalpha(mask.convert('L').crop(crop))
                (out / name / tuft).parent.mkdir(parents=True, exist_ok=True)
                patch.save(out / name / tuft)
            files.append(tuft)
        for rel in game.get('licenses', []):
            (out / name / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(src / rel, out / name / rel)
        (out / name / 'files.json').write_text(json.dumps(files))
        meta = json.loads((ROOT / game['meta']).read_text()) if 'meta' in game else game
        cover = ROOT / (game['cover'] if 'cover' in game else game['meta'].rsplit('/', 1)[0] + '/cover.png')
        if cover.exists(): shutil.copy(cover, out / name / 'cover.png')
        shot = cover.with_name('gameplay.png')
        if shot.exists(): shutil.copy(shot, out / name / 'screenshot.png')
        kb = sum((out / name / f).stat().st_size for f in files) / 1024
        print(f'build/web/games/{name}: {len(files)} files, {kb:.0f} KB (built in)')
        players = meta.get('players', {})
        lo, hi = players.get('min', 1), players.get('max', 4)
        library.append({'id': meta.get('id', name), 'folder': name, 'title': meta.get('title', name), 'tagline': meta.get('tagline', ''),
                         'players': f'{lo}-{hi}' if lo != hi else str(lo), 'min_players': lo, 'max_players': hi, 'has_cover': cover.exists(), 'has_screenshot': shot.exists(), 'bots': 0, 'builtin': True,
                         'keyboard': players.get('keyboard') is True, 'mouse': players.get('mouse') is True, 'shared_keyboard': players.get('shared_keyboard', 1),
                         'beta': meta.get('beta') is True, 'version': str(meta.get('version') or files_version(out / name, files))})
    for meta, relative, cover in browser_games:
        game_id = meta['id']
        if any(g['id'] == game_id or g['folder'] == game_id for g in library):
            sys.exit(f'Conflicting HTML game id: {game_id}')
        game_dir = out / game_id
        game_dir.mkdir(parents=True)
        # The story editor asks every game on the shelf for editable Luau files.
        (game_dir / 'files.json').write_text('[]')
        if cover:
            shutil.copy(cover, game_dir / 'cover.png')
        lo, hi = meta['players']['min'], meta['players']['max']
        library.append({'id': game_id, 'folder': game_id, 'title': meta['title'], 'tagline': meta.get('tagline', ''),
                        'players': f'{lo}-{hi}' if lo != hi else str(lo), 'min_players': lo, 'max_players': hi,
                        'has_cover': bool(cover), 'beta': meta.get('beta') is True, 'bots': 0, 'web_entry': relative, 'keyboard': meta['players'].get('keyboard') is True, 'mouse': meta['players'].get('mouse') is True, 'shared_keyboard': meta['players'].get('shared_keyboard', 1)})
        names.append(game_id)
    if args.production_shelf:
        extra = [g for g in library if g.get('web_entry') and g['id'] in ('ballkickers', 'frog-fighter')]
        for game in extra:
            shutil.copyfile(out / game['id'] / 'cover.png', OUT / 'godot' / game['id'] / 'cover.png')
        (OUT / 'godot/library.json').write_text(json.dumps(extra), encoding='utf-8')
    (out / 'index.json').write_text(json.dumps(names))
    # Measured cost per GPU (app::bench) for the room's "May stutter here".
    fit = json.loads((ROOT / 'lobbies/game-room/hardware-fit.json').read_text())['measured']
    for game in library:
        bench = {gpu: m['games'][game['id']] for gpu, m in fit.items() if game['id'] in m['games']}
        if bench: game['bench'] = bench
    (out / 'library.json').write_text(json.dumps(library))

if args.check:
    env = dict(os.environ, RUSTFLAGS='--cfg getrandom_backend="wasm_js"')
    luau_env(env)
    subprocess.run(['cargo', 'check', '--locked', '--target', 'wasm32-unknown-unknown', '-p', args.package,
                    *(['--example', args.example] if args.bare else ['--lib'])], cwd=ROOT, env=env, check=True)
    sys.exit(0)

if args.assets_only:
    # What the Android host fetches from its APK (app::android::fetch): the
    # games, the shelf, the covers and the baked room light.
    OUT.mkdir(parents=True, exist_ok=True)
    copy_games([g for g in args.games.split(',') if g])
    subprocess.run(['cargo', 'run', '--release', '-p', 'game-room', '--', 'bake-light', '--out', str(OUT / 'room-light.bin')], cwd=ROOT, check=True)
    sys.exit(0)

if not args.no_build:
    if args.production_shelf:
        from pack_godot_web import pack_games
        exports = []
        for name, repo in zip(('ballkickers', 'frog-fighter'), args.production_shelf):
            manifest = repo / 'gamenight.json'
            cover = repo / 'assets/gamenight/cover.png'
            if json.loads(manifest.read_text(encoding='utf-8'))['id'] != name or not cover.is_file():
                sys.exit(f'{repo}: expected the {name} manifest and cover')
            exports.append((name, repo / 'build/web'))
            args.web_game.append((manifest, f'godot/{name}/index.html', cover))
        pack_games(exports, OUT / 'godot', refresh=True)
    lock = (ROOT / 'Cargo.lock').read_text()
    version = re.search(r'name = "wasm-bindgen"\nversion = "([^"]+)"', lock).group(1)
    bindgen = shutil.which('wasm-bindgen')
    found = subprocess.run([bindgen, '--version'], capture_output=True, text=True).stdout.split()[-1] if bindgen else None
    if found != version:
        sys.exit(f'wasm-bindgen {version} is needed (found {found}): cargo install wasm-bindgen-cli --version {version} --locked')
    # 4 MB of stack in place of wasm's 1 MB (a desktop's main thread has 8): a
    # Renderer and a game are large values, and naga reads the shaders on top
    # of the loading code that holds them.
    env = dict(os.environ, RUSTFLAGS='--cfg getrandom_backend="wasm_js" -C link-arg=-zstack-size=4194304')
    target_dir = ROOT / env.get('CARGO_TARGET_DIR', 'target')
    if args.warp:
        luau_env(env)
    # The Game Room's host is a library crate (lobbies/game-room/host, lib
    # `browser`); the others are examples.
    host = args.package == 'game-room-host'
    what = ['--lib'] if host else ['--example', args.example]
    subprocess.run(['cargo', 'build', '--release', '--target', 'wasm32-unknown-unknown', '-p', args.package, *what], cwd=ROOT, env=env, check=True)
    OUT.mkdir(parents=True, exist_ok=True)
    wasm = target_dir / ('wasm32-unknown-unknown/release/' + ('' if host else 'examples/') + f'{args.example}.wasm')
    subprocess.run([bindgen, '--target', 'web', '--no-typescript', '--out-dir', str(OUT / 'pkg'), str(wasm)], check=True)
    # The Game Room's page is Splitscreen Club's own (branded loading screen,
    # the log and game buttons only with ?debug); the others are the engine's.
    room = args.warp and not args.bare
    template = ROOT / ('lobbies/game-room/host/web/index.html' if room else 'engine/crates/app/web/index.html')
    page = template.read_text().replace('terrain_fly', args.example)
    if args.warp:
        page = page.replace('<title>Terrain fly</title>', '<title>Warp</title>')
        page = page.replace(f"import init from './pkg/{args.example}.js';", f"import init, * as warp from './pkg/{args.example}.js';\nwindow.warp = warp;")
        # The Game Room's page imports the engine itself, once it knows the browser can.
        if not args.bare:
            page = page.replace('<title>Warp</title>', '<title>Splitscreen Club</title>')
        page = page.replace('</body>', WARP_PICKER.replace('ROOM', 'false' if args.bare else 'true') + '</body>').replace('</head>', AUDIO_UNLOCK + '</head>')
    # Without cache headers from the server a browser keeps an old build:
    # every file the page and the engine fetch carries this build's
    # version (?v=, app::web::fetch adds it), and a page that finds a newer
    # version.json (never cached) loads itself again under the new version.
    version = subprocess.run(['git', 'rev-parse', '--short', 'HEAD'], cwd=ROOT, capture_output=True, text=True).stdout.strip() or 'dev'
    version += '-' + time.strftime('%Y%m%d%H%M%S', time.gmtime())
    page = page.replace(f"./pkg/{args.example}.js'", f"./pkg/{args.example}.js?v={version}'").replace(f"'pkg/{args.example}_bg.wasm'", f"'pkg/{args.example}_bg.wasm?v={version}'")
    page = page.replace('<html lang="en">', f'<html lang="en" data-version="{version}">', 1)
    page = page.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n<meta http-equiv="Cache-Control" content="no-cache">' + VERSION_CHECK, 1)
    if room:
        page = page.replace('src="web-catalog.js"', f'src="web-catalog.js?v={version}"')
        page = page.replace('src="error-report.js"', f'src="error-report.js?v={version}"')
        page = page.replace('src="freeze-watch.js"', f'src="freeze-watch.js?v={version}"')
        page = page.replace('src="gamedev.js"', f'src="gamedev.js?v={version}"')
        page = page.replace('src="voice.js"', f'src="voice.js?v={version}"')
        page = page.replace('src="strangers.js"', f'src="strangers.js?v={version}"')
        if not args.production_shelf and custom_shelf:
            page = page.replace('<html lang="en"', '<html lang="en" data-custom-shelf', 1)
    # These four generated files are local-only. A later normal build in
    # the same output directory must not package the previous test's page.
    report_files = ('local-reports.js', 'reports.html', 'reports.js', 'reports.css')
    if args.local_playtest:
        page = page.replace('<html lang="en"', '<html lang="en" data-local-playtest', 1)
        page = page.replace('<script src="freeze-watch.js', f'<script src="local-reports.js?v={version}"></script>\n<script src="freeze-watch.js', 1)
        for name in report_files:
            shutil.copy(template.parent / name, OUT / name)
    elif (OUT / 'reports.html').is_file() and 'data-local-playtest' in (OUT / 'reports.html').read_text(encoding='utf-8'):
        for name in report_files:
            (OUT / name).unlink(missing_ok=True)
    (OUT / 'version.json').write_text(json.dumps({'version': version}))
    (OUT / 'index.html').write_text(page)
    if room:
        (OUT / 'fonts').mkdir(exist_ok=True)
        for name in ('bungee-regular.ttf', 'outfit-600.ttf', 'outfit-800.ttf', 'bungee-LICENSE.txt', 'outfit-LICENSE.txt'):
            shutil.copy(ROOT / 'lobbies/game-room/assets/fonts' / name, OUT / 'fonts')
        shutil.copy(ROOT / 'lobbies/game-room/assets/splitscreen-club-icon.png', OUT)
        # qrcode-generator 1.4.4 (MIT, Kazuhiko Arase): the loading screen's QR code.
        shutil.copy(ROOT / 'lobbies/game-room/host/web/qrcode.js', OUT)
        # The room's picture behind the first loading card (engine/tools/room-poster.cjs).
        shutil.copy(ROOT / 'lobbies/game-room/host/web/room-poster.jpg', OUT)
        shutil.copy(ROOT / 'lobbies/game-room/host/web/web-catalog.js', OUT)
        shutil.copy(ROOT / 'lobbies/game-room/host/web/error-report.js', OUT)
        # The freeze watch: Hang on / Sorry cards and the hang report.
        shutil.copy(ROOT / 'lobbies/game-room/host/web/freeze-watch.js', OUT)
        shutil.copy(ROOT / 'lobbies/game-room/host/web/gamedev.js', OUT)
        shutil.copy(ROOT / 'lobbies/game-room/host/web/voice.js', OUT)
        shutil.copy(ROOT / 'lobbies/game-room/host/web/strangers.js', OUT)
        shutil.copy(ROOT / 'lobbies/game-room/host/web/game-worker.js', OUT)
        shutil.copy(ROOT / 'lobbies/game-room/host/web/job-worker.js', OUT)
        shutil.copytree(ROOT / 'lobbies/game-room/host/web/stories', OUT / 'stories', dirs_exist_ok=True)
    (OUT / 'assets').mkdir(exist_ok=True)
    if args.example == 'terrain_fly':
        for name in TEXTURES:
            for kind in ('albedo', 'normal'):
                shutil.copy(ROOT / f'games/sideways/assets/textures/{name}_{kind}.jpg', OUT / 'assets')
    if args.warp:
        copy_games([g for g in args.games.split(',') if g])
    if args.warp and not args.bare:
        # The room's light, baked here on every core: the page would take
        # most of a minute on its one thread.
        subprocess.run(['cargo', 'run', '--release', '-p', 'game-room', '--', 'bake-light', '--out', str(OUT / 'room-light.bin')], cwd=ROOT, check=True)
        print(f"build/web/room-light.bin: {(OUT / 'room-light.bin').stat().st_size / 1e6:.1f} MB")
    for glb in args.glb:
        shutil.copy(glb, OUT / 'assets')
        # Its light baked ahead (house_view --bake-out NAME.light.bin), so
        # the tab doesn't bake on one thread. Hosts that serve no binary
        # files take base64 NAME.light.txt instead (base64 -w0).
        light = Path(glb).with_suffix('.light.bin')
        if light.exists():
            shutil.copy(light, OUT / 'assets')
    size = (OUT / f'pkg/{args.example}_bg.wasm').stat().st_size / 1e6
    print(f'build/web: {args.example}_bg.wasm {size:.1f} MB')
    # A zstd sidecar compressed ahead (level 19, 8 MB window: every browser
    # decodes it), for Caddy's `file_server { precompressed zstd }`: 18.5 MB
    # over the wire instead of 22.7 MB from on-the-fly zstd (28 November).
    wasm_out = OUT / f'pkg/{args.example}_bg.wasm'
    if shutil.which('zstd'):
        subprocess.run(['zstd', '-q', '-f', '-19', '-T0', str(wasm_out), '-o', f'{wasm_out}.zst'], check=True)
        print(f"build/web: {wasm_out.name}.zst {Path(f'{wasm_out}.zst').stat().st_size / 1e6:.1f} MB")
    else:
        Path(f'{wasm_out}.zst').unlink(missing_ok=True)
        print('build/web: no zstd here, so no precompressed wasm')

if args.serve:
    class Handler(SimpleHTTPRequestHandler):
        def end_headers(self):
            self.send_header('Cache-Control', 'no-cache')
            super().end_headers()
    server = ThreadingHTTPServer(('127.0.0.1', args.port), partial(Handler, directory=str(OUT)))
    print(f'Open http://localhost:{args.port}/', flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
