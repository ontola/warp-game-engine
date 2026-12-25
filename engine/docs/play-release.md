# Releasing splitscreen.club/play/

The Game Room and its games ship together at `/play/`. GitHub checks the
bundle. The host pulls the newest eligible main push every five minutes
once [the timer is installed](../tools/host/README.md). No per-release
approval is needed. Never copy files into `/play/` or
`/srv/gamenight/play-releases/` by hand. Previews go to `/playtests/`.

```
push to main ──► Play release candidate workflow (GitHub, public repo)
                 build-web.py --warp from that commit
                 play-release.py checks (incl. two-seat Apache, crew tests)
                 ──► prerelease play-<12 hex>: warp-web.tar.gz + release.json
host timer       ──► promote-play.py auto
                     checks release, run, job, main, every check, SHA-256
                     /srv/gamenight/play ──► play-releases/<12 hex>-<stamp>
                     public /play/version.json checked, else switched back
```

## 1. Candidates

The [release workflow](../../.github/workflows/play-release.yml) watches
the shared engine, web build and check tools, Game Room, games in the
default shelf and build configuration. When adding a game to the shelf,
include its folder in the workflow's push paths. The
[CI selection tests](../../.github/scripts/test_ci_scope.py) compare them
with `build-web.py`. Unrelated labs, documentation, examples and native-only
tools stay out of the release queue. The guide to
[native and Club checks](building-and-running.md#what-ci-runs) covers those
changes. Every candidate still tests all games on the shelf in both
browsers, including changes in pushes that the queue combined.
One build runs at a time and finishes even when main moves; GitHub keeps
only the newest waiting build. The checks of a build run beside the next
build. The workflow splits one candidate over parallel jobs:

- `bundle`: `play-release.py build --bundle-only` builds the Game Room on a
  clean checkout, checks its files (`version` to `wta-apache` below) and
  packages the archive before any other check runs.
- `native`: `play-release.py native`, the Collateral Damage crew tests
  against the bundled game.
- `smoke` (one job per shard, `SHARDS` in `play-release.py`):
  `play-release.py smoke --shard NAME`. On SwiftShader Sideways and Space
  Racer take minutes each, so they have their own Chromium jobs;
  `chromium-rest` takes every shelf game no other shard names (and the
  follow checks), `firefox` takes all of them. Each shard boots the room
  first.
- `release`: `play-release.py finish` merges the stages' checks (a check
  that ran in several shards, such as `browser:room`, passes only where it
  passed in all), fails a stage or shelf game no job checked, compiles every
  shard's shaders through DXC and writes `release.json`.

A manual run (Actions, *Play release candidate*, *Run workflow*,
optionally with a commit on main) produces a candidate for manual use. With
*dry_run* it tests the workflow on any branch and publishes nothing.
`python3 engine/tools/play-release.py build --native-tests --browser --hlsl --firefox`
still runs every check in one go on your own machine. When every check passes
the workflow publishes the prerelease
`play-<first 12 hex of the commit>` with:

- `warp-web.tar.gz`: build/web under one top folder `warp-web/`
- `warp-web.tar.gz.sha256`
- `release.json`: the commit, the build version (`<short sha>-<UTC stamp>`,
  as in `/play/version.json`), the run id, every check and the archive's
  SHA-256

A failed check publishes nothing; the run's summary lists the checks. The
newest 15 candidates are kept. The repository is public, so the host
downloads them without a token.

Release checks (`play-release.py`, each a line in `release.json`):

| check | what it proves |
| --- | --- |
| `version` | version.json and index.html name this commit |
| `engine` | the wasm, its JavaScript, the baked room light, web-catalog.js and game-worker.js are there |
| `shelf` | games/library.json has every default game (WARP_GAMES and RUST_GAMES in build-web.py) |
| `sideways-web` | Sideways is registered as a built-in Rust game in the Game Room. |
| `files:<game>` | each Luau game ships its tracked runtime files byte for byte. Only [locked recordings](audio.md#required-voices-and-private-originals) can add files. Missing clips, extra paths and SHA-256 mismatches fail the check. |
| `wta-apache` | Collateral Damage has the two-seat Apache with all eight `assets/apache` files, glTF buffers, `apache_hud`, the airframe and seat mounts in `vehicles`, both boarding roles in `mobility` and the crew display in `instruments`. |
| `browser:room`, `browser:<game>` | `play-smoke.cjs`: Chromium with WebGPU (SwiftShader, in a virtual X display) boots the Game Room, then plays every game on the shelf and goes back, failing on a panic, GPU error, console or page error, failed request, the crash notice, no first frame, or a blank picture. Screenshots in the run's `play-smoke` artifact |
| `firefox:room`, `firefox:<game>` | the same smoke test in Playwright's Firefox with WebGPU switched on (`dom.webgpu.enabled`), on Mesa's lavapipe Vulkan: Firefox's and Zen's wgpu and naga instead of Chrome's Dawn and Tint. A grey or one-colour picture fails (fewer than 8 colours on a 32x32 grid). Screenshots in `shots-firefox` |
| `webkit:*` (not blocking yet) | [its own workflow](../../.github/workflows/webkit-smoke.yml) on a `macos-26` runner runs, after each published candidate, the same smoke test in Playwright's WebKit (Safari's engine, WebGPU on Metal; Linux WebKit has no WebGPU). It reports in the run summary and the `webkit-smoke` artifact; the candidate is published without it until it has passed reliably. Real Safari through safaridriver gets no WebGPU adapter on the runner, so this is WebKit 26.x, not the newest Safari |
| `hlsl` | `hlsl-check.py`: every WGSL module the browser compiled in that run goes through naga's HLSL output and DXC, as Firefox does on Windows (the 26 November Zen failure) |
| `native:…` | The Collateral Damage crew tests cover pilot, gunner and vehicle handover. Two more tests play both Collateral Damage arrests from the bundled game with an empty audio cache, checking voice start, jaw curves and subtitle timing. |

The 26 November regression (release `56346853…`: the Apache built from
primitives, the meshes and optic missing) fails `wta-apache`. A game that
loses the Apache on purpose must change this check in the same commit.

Run the checks yourself before pushing:

```sh
python3 engine/tools/build-web.py --warp
python3 engine/tools/play-release.py check build/web
xvfb-run -a node engine/tools/play-smoke.cjs build/web --shots build/shots   # npm i playwright
xvfb-run -a node engine/tools/play-smoke.cjs build/web --browser firefox    # npx playwright install firefox
```

In each browser, Back requests an asynchronous switch. The smoke test
waits for the host to park the game before asking for Resume or moving on
to a new game. An older bundle can signal this with a fresh room frame.
The resumed game must still have its original title and an active session,
without loading again. `node --test engine/tools/test_play_smoke_room.cjs`
replays slow return transitions using a virtual clock.

`promote-play.py` refuses a candidate unless `browser:room`, `firefox:room`,
`hlsl` and a `browser:<game>` and `firefox:<game>` for every game in the
bundle passed.

What this does not cover: Windows itself (D3D12 drivers, Firefox's GPU
process there). `hlsl` covers its shader compiler; a real Windows run needs
a machine with a GPU.

## 2. Going live

The host's `gamenight-play-sync.timer` runs `promote-play.py auto` every
five minutes. A build may take an hour or more before it is eligible.
The script matches prereleases to recent main pushes by commit and run ID,
in descending workflow run order. It requires a green `release` job with
a successful `Publish the candidate` step. A
manual build, an already live commit or a build behind the live commit
cannot replace production. The script checks ancestry in both directions
along the release path (live → candidate → main), so a newer push during
testing does not block delivery.

The script verifies the archive, preserves `/play/godot/`, switches the
live symlink atomically and checks the public version. A failed public
check restores the previous link. After either this restore or an operator
rollback, `play-releases/AUTO_HOLD` keeps the rejected commit out of rotation
until a newer verified descendant arrives. An explicit successful promotion
also clears the hold. The timer and manual operations share the same lock.

Check the [live build](https://splitscreen.club/play/version.json) and
[manifest](https://splitscreen.club/play/release.json) for the deployed
commit. On the host, use:

```sh
systemctl list-timers --all gamenight-play-sync.timer
journalctl -u gamenight-play-sync.service -n 40
python3 /opt/gamenight-cloud/promote-play.py status
python3 /opt/gamenight-cloud/promote-play.py auto --dry-run
python3 /opt/gamenight-cloud/promote-play.py rollback --dry-run
python3 /opt/gamenight-cloud/promote-play.py rollback
```

To freeze further releases during an incident, run
`systemctl disable --now gamenight-play-sync.timer`. Let any running
promotion finish. Use `python3 /opt/gamenight-cloud/promote-play.py COMMIT`
with a full SHA to recover a specific checked release. The manual
`latest` command follows release listing order and may move backwards.
Resume with `systemctl enable --now gamenight-play-sync.timer`.
The host retains three recent installs, protects the current and previous
release and logs switches in `/srv/gamenight/play-releases/HISTORY`.

## 3. Previews

Build, test and push to main as usual. To let someone try a build before it
is a candidate, put it under `/playtests/GAME/NAME/`. The preview key
(`gamenight_deploy`) is restricted on the host to
`engine/tools/host/playtest-receive.py`, which writes
only below `/srv/gamenight/playtests/`:

```sh
# a whole build folder
tar -czf - -C build/web . | ssh -i KEY root@91.99.156.221 put warp-theft-auto/apache-3
# a few changed files on top of the live /play/ (hard links, the live release is untouched)
tar -czf - -C changes . | ssh -i KEY root@91.99.156.221 overlay warp-theft-auto/apache-3
# rsync into playtests/ (paths are relative to it)
rsync -rtz --chmod=D755,F644 -e "ssh -i KEY" build/web/ root@91.99.156.221:warp-theft-auto/apache-3/
ssh -i KEY root@91.99.156.221 list warp-theft-auto
```

The preview opens at `https://splitscreen.club/playtests/warp-theft-auto/apache-3/`.
A preview that should go live goes to main, becomes a candidate and is
promoted as above.
