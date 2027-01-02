# Running in a browser

`terrain_fly` builds for the browser: wasm32 with wgpu's WebGPU backend,
drawn into a canvas. It is a prototype: it loads, builds the world and runs
its frame loop in Chrome. The cull shader now compiles there, but a drawn
frame has not been confirmed since (see Open). It uses the same renderer as the native
build, without threads, gamepads, the F10 menu, screenshots, HDR or
adaptive quality.

## Sideways

Sideways is a built-in Rust game on the `--warp` Game Room shelf. The browser
host fetches its rally assets under `games/sideways/assets/` and presents each
driver's view with the shared WebGPU renderer. The build needs Python Pillow
(`python3-pil` on Debian/Ubuntu) to size the rally textures for the browser.

For a focused shelf, build and serve the Game Room from the repository root:

```sh
python3 engine/tools/build-web.py --sideways --serve
# Open http://localhost:8790/?game=sideways
```

The output is in `build/sideways-web/`. Serve the whole directory over HTTPS
or localhost. [Sideways](../../games/sideways/README.md#play-in-a-browser).

## Small updates for a dedicated playtest

After building a single-game Game Room shelf, package it against a local copy of
the exact previous deployed shelf. Use separate directories. For example:

```sh
python engine/tools/cache_web_shelf.py build/web --previous ../previous-web --report ../playtest-bytes.json
```

The packer keeps existing HTTP cache keys for identical assets and assigns each
new or edited asset its SHA-256 key. The page can fetch smaller gzip copies of
the engine and large game files from any static server. It checks the browser's
existing raw-file cache first. The byte report records both build stamps, the
game's file count and sizes, the cold engine transfer, and the changed game
payload. Other HTTP content encoding and browser cache residency can reduce the
actual transfer. Keep the previous shelf for the next packaging run.

## Build and open it

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked   # the version in Cargo.lock
python3 engine/tools/build-web.py --serve
```

Then open http://localhost:8790 in Chrome or Edge (WebGPU needs localhost or
HTTPS). `?style=alpine` and `?seed=2` pick the world; trees are off unless
`?trees=1` (cooking them freezes the page for minutes, see Open). Hosts
that pass only a fragment get the same from words in it: `#alpine-trees`.
Click to capture the mouse; WASD and the mouse fly, F2 to F9 work as
natively, Esc releases the mouse.

The page shows a progress bar until the first frame: the wasm download
(with bytes), the ground textures, building the world, WebGPU setup and
the first upload. The log sits in the corner.

`build/web` holds `index.html` (from `engine/crates/app/web`), `pkg/` (the
wasm and its JavaScript) and `assets/` (the ground textures). Any static
host serves it.

## Luau games: Splitscreen Club in a browser

`build-web.py --warp` builds Splitscreen Club for the browser: the Game
Room lobby first (`lobbies/game-room/host/src/lib.rs`), then the Luau
games on its shelf, all on one engine download. Each Luau game is only its
folder of scripts (Neon Siege 120 KB, Stack Together 46 KB). Build and
serve it:

```sh
sudo apt install wasi-libc libc++-dev-wasm32 libclang-rt-dev-wasm32   # Luau's C and C++ library
python3 engine/tools/build-web.py --warp --serve
```

`build-web.py --warp --check` only compiles it, without wasm-bindgen: CI
runs that on every pull request that touches what the lobby is made of.

Open http://localhost:8790/ (`?players=3` for three seats at the start,
default none: until someone joins, the page asks for a controller or the
QR code; `?game=neon-siege` starts in that game; `?cloud=URL` names the
Splitscreen Club cloud, `?cloud=off` plays without one). A small host lives in the page instead of a
Splitscreen Club host: the room's commands (Play at the TV or the shelf,
queue, skip, Resume) reach it through `Lobby::outbox`, it loads the game
with `warp::web::load` and swaps it in with `app::web::switch_keeping`,
which keeps the room as it was, its scene still on the GPU
(`app::web::Parked`). Back (Select, Tab on the keyboard) or the game's own
Quit brings the room back with `app::web::resume` (`app::web::on_exit`):
its first frame comes 5 to 10 ms after Back on an M5 Pro, where uploading
the room again took 5 s. Back keeps the game paused, also on the GPU, so
the TV offers Resume as at home (and starting that game again resumes it,
its first frame in about 10 ms). The queue starts with
every game and never runs dry (a started or skipped game goes to the end).
The room's light is baked ahead by `game-room bake-light` into
`room-light.bin` next to the page (`Options::light_cache`): baked on the
page's one thread it took 44 s, with the file the room is built in 2 s.

Seats (`host/src/lib.rs`, `app::web::on_devices`): a seat is free
until a device presses a button or moves its stick; then that device
drives it, in the room and in every game after (the shell routes each
game's seats through the page unless the game binds its own). A device
with no free seat joins as a new player (up to 8), in the room at once and
in the next game. When a seat's pad disconnects, its controller leaves the
party snapshot: the room shows the player asleep with "no controller", and
after its usual 30 s (while the room is on screen) sends `leave_party`. A
player who joined then leaves the table; one of the `?players=` seats (or
a joined one between others) stays as a free seat in its own look. The
same pad coming back in time wakes its player.

Pads (`app/src/web_pads.rs`): Chrome reports most pads with the
`standard` mapping. Others, like an 8BitDo Ultimate over Bluetooth
(`2dc8:3012`: 16 buttons, 10 axes, the d-pad as a hat on axis 9), report
none, and `layout` maps their buttons, sticks and hat by vendor id. Every
connected pad counts.

In a game: a game's own menu (Start, Esc) offers "Back to lobby" in place
of Quit when the page hosts it (`app::host_takes_back`, `Game::take_back`);
the room's menus offer no Quit there. The first game, once its first frame
is on screen (`app::web::on_screen_count`, so not behind its loading card or
curtain), shows a note for 7 s how to get back to the lobby, with the glyph
of what the players hold: Back on a controller, Tab on the keyboard (and
Backspace for the right half of a shared keyboard), both when both are at
the table (`html[data-back-hint]`, `main.rs` `show_back_hint`).
A game is not started while nobody is seated: the room shows its notice
again. The page says what is missing when the browser has no WebGPU (with
Android's own advice: Chrome, or the Splitscreen Club app) or no adapter for
the GPU.

The cloud room (`host/src/cloud.rs`) does what the native host's
cloud bridge (gamenight `crates/gamenight-local-web/src/cloud.rs`) does:
it registers a room with a device id the page keeps in localStorage
(`/v1/lobbies/register`), then polls every 3 s (`/v1/lobbies/poll`) with
the seats and the games this table can play, and registers again after a
401. The reply gives the room code (the room shows it with its QR code, the
join link `{cloud}/?r=CODE`), the profiles waiting at the doors, the
profiles on seats (the player there takes their name, skin, face and
colour) and a game a phone picked (first in the queue, or started at once),
or a change to the queue. A pickup at a door in the room (Y) reaches the
page through `Lobby::outbox` (`room_pickup`) and claims the profile for
that seat (`/v1/lobbies/pickup`). A phone that asks to play on the phone
alone (the cloud's phone seat) gets a player without a controller, which
the page claims for it after the next poll; the room seats it on the
bench with the phones, and it leaves when its profile leaves. The cloud sends no CORS headers, so the
page must come from the cloud's own origin (behind the same web server) or
name it with `?cloud=`; without a cloud the room shows no code and plays on.
To test locally, run `gamenight-cloud` and serve `build/web` and `/v1` on
one port.

The page (`host/web/index.html`, with the room's fonts and icon) is
Splitscreen Club's loading screen until the room's first frame; later
loads (a game) show as a small card at the bottom. `?debug` shows the
engine log and buttons at the top that switch games directly
(`switch_game`) and go back to the room (`back_to_room`).

Resolution follows the native shell: a canvas taller than 1440 lines
starts its 3D view at 1440, and `app::quality::AdaptiveQuality` lowers it
(down to 0.67) while frames miss the game's target (60 fps unless it names
one), logging each change. On a MacBook Pro M5 Pro (Chrome, 2992x1704
canvas) the room is GPU-bound: 19.4 ms a frame at full size with about
5 ms on the page thread, 8.3 ms (120 Hz) at 1080 lines. Every 300 frames
the page logs the frame interval and the page thread's ticks, draw and
encode; `?render=H` fixes the 3D view's height to tell GPU from CPU. `?bench=1` runs
the hardware-fit bench and logs one `BENCH {json}` line per game (see
android-host.md; the browser has no GPU timestamps, so the fit uses frame
times, `"fit_on": "frame"`). As
natively, the lower rungs also drop contact occlusion and then bloom.

Phones get a cheaper preset (`app::web::mobile`): an Android, iPhone or iPad
browser, or `?quality=mobile` or `?quality=low` anywhere (`?quality=full` turns
it off). It also switches the Game Room to its low tier (`Options::low`). The
3D view starts at 540 lines (or `?render=H`, which on a phone is the start
rather than a fixed height) and adaptive quality lowers it from there, and
every frame drops contact and reflection occlusion, traced reflections,
bloom and lens flare. GI stays on: without it a character in a dark corner
of the room has no light at all and turns black. The page logs "phone preset" when
it is on. `--bare` builds `examples/warp_web.rs`
(crate `warp`) instead: the games and those buttons, no room.

`--games a,b` picks which `games/` folders are served (default: the six
Luau games); `games/library.json` is the shelf (titles and player counts
from each `gamenight.json`). Measured 20 November 2026 in Chromium on
SwiftShader (no GPU, so frame times there mean nothing): wasm 27.3 MB,
Neon Siege's files fetched in 0.1 to 0.3 s, scripts loaded and `init` run
in 0.2 to 0.4 s; Play to Neon Siege's first frame 1.5 s; switching Stack
Together to Neon Siege took 0.27 s to load plus 0.17 s to its first frame.
On a real GPU (MacBook Pro M5 Pro, Chrome 156, 22 November 2026): the room
built in 0.8 s and ran at 56 fps at 2800x1626 (median 16.8 ms), Hello Warp
about 113 fps, Neon Siege 109 fps (median 8.4 ms, p95 16.3 ms), Play to
Neon Siege's first frame about 0.27 s, glass on (Chrome offers 32 sampled
textures there). The room looks as it does natively.

How the build differs from native:

- Luau is C++: `build-web.py --warp` compiles it against wasi-libc and
  libc++ for wasm32 (`LUAU_CXXFLAGS`, read by luau0-src) and links one
  `target/web-cxx/libstdc++.a` made of libc++, libc++abi and libc.
  `WASI_SYSROOT` points at a wasi-sdk `share/wasi-sysroot` instead of the
  Debian/Ubuntu packages (wasi-sdk 34 keeps libc++ without exceptions in
  `lib/wasm32-wasip1/noeh`; the script finds it there). On macOS put
  Homebrew's LLVM first on `PATH` (`/opt/homebrew/opt/llvm/bin`, for clang
  and llvm-ar): Apple's clang has no wasm target.
- No C++ exceptions, but Lua errors work: Luau is built with
  `LUA_USE_LONGJMP=1` and `-mllvm -wasm-enable-sjlj`, so clang turns its
  setjmp/longjmp into WebAssembly exception handling (Chrome 95, Firefox
  100, Safari 15.2 and newer). A Lua error (`error()`, a nil index, the
  step limit) unwinds to its pcall and the game shows it as natively, with
  its hooks off until the file changes, and Back still returns to the
  room. wasi-libc before 2024 has no setjmp, so `script/web` brings
  `setjmp.h` and the runtime (`sjlj.c`, `longjmp.s`; both LLVM 18 and
  LLVM 19+ ABIs), linked first in `libstdc++.a`. Only a real C++ throw is
  left, from Luau's compiler (a syntax error): `script/src/web.rs`
  defines `__cxa_throw`, which stops the game with the error's message.
- `script::web::init` runs the C++ static constructors once at start; it
  must come first in `main` (otherwise the linker runs them on every call
  into the module and the page hangs). The same file defines the five WASI
  calls wasi-libc makes (`fd_write` and friends), so the module imports
  nothing from `wasi_snapshot_preview1`.
- `engine/vendor/mlua` is mlua 0.12.2 without its heap dump on wasm32 (it
  used stdio); see its `WARP.md`.
- Game files come through the `vfs` crate (`engine/crates/vfs`):
  `std::fs` natively, in a browser the files the page fetched
  (`vfs::insert`). Writes stay in memory. Game saves (`storage`) are
  in-memory there too (no SQLite).
- `live` (MCP) has no server in a browser; `start` returns an error.
- Glass (transparent surfaces) needs 17 sampled textures per shader stage;
  a browser that offers WebGPU's guaranteed 16 (SwiftShader, many
  GPUs) draws the scene without it and the page logs `no glass`.
- Gamepads come from the Gamepad API (`app/src/web_pads.rs`): pads in the
  standard layout, in the order they first press a button, with
  `vibrationActuator` rumble. A browser shows a pad to the page only after
  one of its buttons is pressed.
- On the normal browser path each Luau game owns its mixer and CPAL
  WebAudio context. Entering the Start menu or parking the game in the
  lobby suspends that clock, including scheduled samples. Both conditions
  must clear before it resumes. A new round discards the old audio queue.
  Separate menu and voice contexts keep their own clocks. If the browser
  requires a click or key press to enable audio, the page resumes only
  eligible contexts during that gesture. A gamepad button alone may be
  insufficient. Long frames can still delay mixing on the page thread.

### Building the full production shelf for `/play/`

The live `/play/` comes only from a release candidate: see
[play-release.md](play-release.md).

Build the two Godot games in adjacent checkouts with their Web export tools,
including the game bridge and license files. Each produces `build/web` in its
own repository. From the Warp repository run the production profile:

```sh
python3 engine/tools/build-web.py --production-shelf ../ballkickers ../frog-fighter
```

The profile stages both exports, their covers and one shared Godot runtime
alongside the default Warp shelf. It also works offline with the game
exports, engine build dependencies and toolchain installed. For a custom
selection with already staged HTML files, use
`--warp --games ... --web-game MANIFEST ENTRY COVER`. A plain `--warp`
builds the engine's default shelf. Inspect `build/web/games/library.json`
for the staged game IDs and the
[live catalog](https://splitscreen.club/play/games/library.json) for the
production shelf. Serve the complete staging directory locally to exercise
relative URLs. Each HTML entry is relative to the build directory, for example
`godot/ballkickers/index.html`. Follow the [release runbook](play-release.md)
for previews and production changes.

Production also serves the profile's `godot/` directory persistently under
`https://splitscreen.club/play/godot/`, outside replaceable lobby releases.
The standard `--warp` page at that origin adds entries from `godot/library.json`
when their ID and folder are both new to the shelf. Use the same lowercase
alphanumeric slug with optional hyphens for the ID and folder, with the game
at `godot/<id>/index.html` and cover at `godot/<id>/cover.png`. Offline hosts,
other origins, explicit custom shelves and the native Android host use their
own catalog. A missing,
invalid or slow production manifest leaves the bundled games available.

The browser host opens each HTML game on demand in a same-origin iframe. The
`splitscreen-club-webgame-v1` message channel carries the existing game
protocol's party, seats, controller input and pause/resume messages. Export
pages can also run directly. When WebGPU cannot start the 3D room, its loading
screen offers direct links. This packaging targets the browser on desktops
and phones. The native Android host still loads its native and Luau games.

The game iframe fills the host viewport. The **Back to room** button overlays
its upper-right corner. Resizing the window or rotating the device resizes
the existing iframe and preserves the game session. Use the iframe's own
viewport dimensions to lay out the game. For Godot, the **Adaptive** canvas
resize policy fits the canvas to the iframe. The game's stretch settings and
camera determine how much of the scene is visible inside it.


## Up Next and local playtests

The browser follows the next eligible title and seat count from the first
room presentation. Files stream into the page cache, including during
steady gameplay. The room prepares the scripts, scene and (on browsers
that can compile asynchronously) graphics on the same device. Play can
join preparation already in progress. A different player count, title or
content preset requires a matching scene. Gameplay never runs the next
game's synchronous init in its own frame loop. Jumping straight from game
to game may still need that step after Play.

The browser fits one Warp Human identity per turn during room preparation.
It checks the selection, seats and room presentation before running scripts,
between identities and before creating the final renderer. Resume keeps
the fitted identities for the next visit. Script initialization, attaching
the actors and each renderer construction still run synchronously.

The first room frame of a direct launch cannot release gameplay audio.
The host waits for GPU completion and the loading overlay to fade. The
quality controller ignores the first eight seconds of a game, measured
from its first presentation.

For an offline browser test use `python engine/tools/build-web.py --warp --local-playtest`.
On loopback the room defaults to `cloud=off` unless a cloud is explicitly
selected. A normal build keeps its usual online behaviour.
This includes Spellstorm's recording mix and local F4 / Back + Y reports.
Open `/reports.html` in the same browser profile and origin. The latest
20 reports are stored in IndexedDB. Clearing site data removes them.

## Optional worker experiment

With the explicit worker experiment the browser host builds the next
playlist game in a Web Worker (`worker_game.rs`, `worker-host.js`,
`game-worker.js`, `app::web_offscreen`). Once eligible for preparation,
a worker gets the page's compiled wasm module and an
`OffscreenCanvas` over the room's canvas, with its own GPU device. It loads
the game and draws its first frame unseen, then waits. Play hands the
room's shell a `WorkerGame`. The page forwards controls, joins and player
names to the worker. The worker reports its current seat count and whether
a new player can join, so mid-race joins use the same input routing as on
the page. The worker's canvas shows while controls come and the game waits once they
stop. Its sound renders in the worker 60 ms ahead and goes over a
`MessageChannel` straight to an AudioWorklet node (`audio::device` in a
worker). Measured on an M5 Pro in Chrome: "ready 62 ms after Play".

- On by default only in Chrome and Edge on a Mac. Edge on Windows and
  Chromium's software GPU lost the whole GPU process with the second device
  ("A valid external Instance reference no longer exists"). `?warm=worker`
  forces it, `?warm=off` turns it off. Not on phones (two engines in memory).
- A worker that is not ready, failed, or was built for another player
  count is dropped and the game loads on the page as before; so does a game
  while another couch is online (the WebRTC link lives on the page).
- A cold shader cache still stalls the whole browser's GPU process while
  the worker compiles (4 to 6 s, once per game per browser): Chrome
  compiles every context's pipelines in one process. Async pipeline
  creation (`createRenderPipelineAsync`) is the fix, not done yet.

## Inspecting a running game

Call `window.warp.poll_game_state()` on a Game Room page to request the active
game’s `Game::state()` at the next frame. A subsequent call returns that JSON
string, or `undefined` when a snapshot is unavailable. Each call also requests
another sample. Games that draw to a worker canvas expose the same function in
the worker’s loaded `pkg/browser.js` module. An ordinary play session incurs no
snapshot serialization. The Sideways browser smoke test uses this to measure
each car’s speed and position after sending input through the browser.

## Heavy builds beside the room

A page has one thread, so a scene built in one call stops the room for as
long as it takes. Growing Guns' eight players, their arms and gore, the arena
and the stadium took 3.4 to 4.2 s on an RTX 5070 Ti machine (23 December
2026). Two engine parts take such work off the page:

- `app::web_jobs`: jobs by name in background workers, at most four at a
  time and one fewer than the machine's threads. All but one worker close
  when the queue is empty.
- `render::precook`: the build itself runs in the job on a scratch scene and
  records its heavy steps (`step`: hair, face textures, cluster meshes, cut
  pieces). The page keeps the bytes and runs the same build, which takes the
  recorded results. No second code path, no format per game. What was not
  recorded is computed in place. Wrap the build in `scope` with a key that
  names all it depends on, and check it like
  `a_match_made_ahead_is_the_same_match` (games/growing-guns/app/src/precook.rs).

The rest of the build still runs on the page: split it with
`app::web::yield_to_browser` (`Visuals::build_slowly`). Natively the same jobs
run on threads just before the build: Growing Guns' match built in 1.8 to
2.0 s instead of 3.7 to 4.1 s on a 4-core machine.

In Chromium on the RTX 5070 Ti machine (24 December 2026, cold, medians of
three): the room's longest pause went from 4.9 to 0.75 s, the match was built
in 3.2 instead of 5.4 s and ready in 9.4 instead of 11.7 s. Six or seven
pauses over 0.1 s are left, the longest about 1.5 s after the first.

Every Luau game gets the same (`warp::ahead`). While its files are read, the
people of its `humans` pools (`warp::humans::Pool::key`) and all its models
are made in the workers. After that:

- `init` pauses inside the script (`script::Host::run_slowly`): the step
  budget's interrupt yields the Luau thread once a slice is used up, and a
  long engine call can ask for a pause after it (`script::breathe`). The slice
  is as long as the last pause, 8 to 250 ms, so a slow GPU does not make
  `init` take minutes.
- The scene is made one piece at a time (`LuaGame::next_scene_piece`):
  plants, sky maps, one person, one actor, one street body.
- The stand-in renderer, which only finds out which pipelines a game needs,
  uploads nothing (`wgpu::webgpu::set_skip_uploads`).
- On the low tier the people's coarser meshes come from the workers too
  (`render::fixed_cuts`); the renderer looks them up by content. Dead Miles
  spent 1.3 s on them, twice: the stand-in no longer makes any.

The test `a_game_made_ahead_is_the_same_game` (warp, `ahead.rs`) checks that
Collateral Damage's scene is byte for byte the one built in a single call.
On a 4-core cloud machine with a software GPU the longest step on the page went
from 7.1 s to 0.9 s (the real renderer: skinning buffers and texture mips).

What must stay on the page but is long is written once as an `async` function
that pauses now and then (`kern::slowly`: `pause().await`). A native build
runs it in one go (`at_once`); the page runs a slice, draws the room, and goes
on (`app::paced`, or `app::web::slowly` for work that makes things on the
GPU, which also sets and resets the process-wide renderer switches around each
slice). A slice is as long as the last pause, 8 to 100 ms. Do not keep a lock,
a borrow or a switch across a pause. Used for:

- The renderer (`Renderer::slowly`): pauses between its passes, per skinned
  actor, per mesh and per texture layer. A Rust game names its first scene in
  `Game::first_scene`, so `app::web::draw_ahead` makes the renderer before the
  game appears; `Frame::made` hands it over.
- The stage of Sideways (`Race::with_scenery_slowly`, `scene::build_async`):
  the same race and scene, with a pause per terrain chunk. Its pictures, trees and cars are made in the
  workers meanwhile (`sideways_web::ahead`; the test
  `a_stage_made_ahead_is_the_same_stage`).
- Space Racer's race (`Racer::slowly`) and Spellstorm's arena
  (`View::build_slowly`). The Luau that places Space Racer's scenery pauses
  inside the script (`script::Host::run_slowly` with `slowly::left()`).

Check such a build with `slowly::in_slices`, which stops at every pause, and
`Scene::contents`: the scene must be byte for byte the one made at once.

## Error reports (GlitchTip)

`lobbies/game-room/host/web/error-report.js` sends the browser
host's errors to Ontola's own GlitchTip (monitor.ontola.io, which speaks the
Sentry protocol), without the Sentry SDK: one envelope POST
(`text/plain`, no CORS preflight) per error, each message once, at most
five per page load for ordinary errors. Freeze events have their own
per-interruption rule below. The `DSN` constant identifies the GlitchTip project
`ontola/splitscreen-club-browser-host`; empty sends nothing. Kinds (the `kind` tag): `crash` (an engine panic, via
`window.warpCrash`), `gpu-problem` (a GPU internal error, via
`window.warpGpuProblem`), `gpu-error` (the first other GPU error) and
`device-lost` (both from `app::web::report`), `start-failed`, `page-error`
and `unhandled-rejection`. Each report carries the build
(`data-version` as release and dist), the user agent, the pinned `GPU:`
and limits lines of `#warp-log` with its last lines, canvas and window
size, the game on screen (`data-playing`) and `production` or `local`.
It leaves out the device id, room code, address query and cookies (ids,
codes and queries are scrubbed from the text too). GlitchTip shortens the
sender's IP address before it stores it; through splitscreen.club's relay it
only sees our own server.

Feedback is an ordinary `info` event tagged `soort=feedback` with its own
fingerprint. Its title is `Feedback (<source>)`, without the player's words,
because titles go out in alert mail; the text is in `extra`. GlitchTip stores
Sentry's separate feedback items but shows them nowhere. Copies built before
the move (January 2027) still know the old Sentry address; on splitscreen.club
their reports go through the relay, so to GlitchTip.

Automated tests send nothing, neither errors nor freezes nor load times: the
script stays quiet when `navigator.webdriver` is true, on localhost and on the
live site. A local page a person opens still reports, as `local`.

A browser without `WebAssembly.Tag` (Chrome before 95, Firefox before 100,
Safari before 15.2) cannot import the engine. The page checks this first, says
the browser is too old and offers the HTML games; that is not an error report.

## Browser freezes

The browser host reports freezes separately from manual bug reports.
`cloud=off` disables the cloud room. On localhost telemetry still goes
directly to GlitchTip when enabled, except from automated tests. An empty DSN and file pages disable
delivery. A request or local event ID cannot confirm server acceptance.

- `freeze-watch.js` records each visible frame gap of at least two seconds.
  During the first loading screen and fullscreen holds the threshold is
  ten seconds. Hidden tabs and a displayed crash are excluded.
- During a continuing pause the compositor can show **Loading…** after five
  seconds, or ten seconds when a loading card is already on screen. The
  first frame back clears the indicator. There is no post-freeze prompt.
- After twenty seconds without a heartbeat a worker can send a `hang`
  even if the page never recovers. It answers the recovery message with
  that event's ID. Otherwise the page reports one `freeze` on recovery.
  Repeated interruptions each get their own event, outside the error budget.
- Back + Y or F4 can still attach feedback to the latest event for two minutes.
  Sending the screenshot and report to the room requires a cloud room.
  A loading step unchanged for 45 seconds still offers Reload and Keep waiting.

`?freeze=off` disables the watcher. Run `node --test engine/tools/test_freeze_watch.cjs`
for simulated page and worker clocks with in-memory delivery.

## Preparing graphics: pipelines compile in parallel

Measured in the release check (run 35, 26 November 2026, software GPU): the
room's scene builds on the page in about 1 s; the rest of "Preparing
graphics" (15 s there) is the browser compiling about 40 pipelines after the
first submit, one after the other. Each game's first frame logs both
("scene built here in ... ms", "first frame completed in ... ms (... ms of it
the GPU)"), plus the renderer's slowest sections.

A Luau game started from the room does this while it loads
(`warp::web::load`): the pipelines compile in parallel while the room keeps
drawing, then the real renderer is made ahead (`LuaGame::set_renderer_ahead`,
which needs the game's surface.wgsl in first and init's looks counted as part
of the scene), so its first frame only draws. Joep, 27 November 2026: the
room must never freeze while a game prepares. On CI's software GPU (one run
each, Dead Miles): the game's first frame after the switch went from 41 s to
22 s and the room's own first frame from 23 s to 4 s of GPU time; the
room's longest pause while Dead Miles loaded was 3 to 6 s there (SwiftShader
compiles on the same CPU cores the room draws with). Real GPUs still to be
measured.

The page's first game (the room at boot, or a game opened from a link) is
prewarmed in its first frame instead. That stand-in also makes what its
renderer would otherwise make in a later frame (`warm_later_pipelines`:
shade without local lights, glass with motion). Without it Sideways opened
from a link compiled shade, shade terrain and transparent car surfaces a
second time in its first real frame, on the page's thread: about 30 s more
of "Preparing graphics" in Firefox on Windows (Sentry, 30 November 2026).
A game the page shows itself (an HTML game in its own frame,
`Game::shown_by_page`) makes no renderer: the card goes as soon as it is
mounted instead of staying at "Preparing graphics" behind it.

Firefox (and Zen) compiles pipelines one at a time on the thread that draws
the room, so whatever a game compiles while it loads stops the room. Games
there use the compact shade, also the renderer a Luau game makes ahead
(`app::web::game_compact`, `?shade=full` turns it off), and a compact
renderer has no separate shade for frames without local lights (that one
was the full shade after all). Stack Together in Playwright Firefox on
lavapipe, 2 December 2026: 11.1 s of compiling and an 11.5 s still room
before, 2.2 s and 2.5 s after; its first frame 33 s before, 4.2 s after.

The loading bar gives the compile most of its length (from 35% at boot,
30% for a game) and moves by each pipeline's expected cost (the shade
pipelines count 12 times), creeping on while one compiles.

Firefox also paints the page on the thread it compiles on. Asked for all
pipelines at once, it painted nothing until the last one was done: Zen on
Windows showed the first loading card at "1 of 43 shaders" for 37 s, and
after going fullscreen a picture cropped to the old window size all that
time (3 December 2026). There the prewarm asks for them one at a time,
each after the one before is done and a frame is painted
(`wgpu::webgpu::set_prewarm_serial`, `?serial=on|off`). The longest pause
is then one pipeline's compile. Collateral Damage from the room in
Playwright Firefox (lavapipe): longest still room 9.4 s -> 3.2 s, its
first frame 25.8 s -> 5.0 s; the compile itself takes longer (9 s -> 19 s)
as the room draws between pipelines.

A still room is still a freeze (Joep, 3 December 2026: the room must never
freeze). Firefox 155 stops every WebGPU frame of the page for each
compile, also one on a Web Worker's own device (measured with a plain
page: 12-13 s still while a worker compiled), and almost every game brings
its own shader code (`game_surface`, `game_mask`, `game_lighting`, scene
counts in override constants: logged per game with `play-smoke.cjs
--pipelines FILE`), so the room can't compile a game's shaders while it is
on screen. With no WebGPU frame waiting, Firefox keeps animating the page.
So there a game started from the room loads behind the page's curtain
(`app::web::curtain`, `warpPage.curtain` in index.html: the game's cover, title,
bar and dots, moved by transform and opacity only): once it has faded in
(0.3 s) the room is no longer drawn, compiles start only then
(`behind_curtain`), and a renderer made behind it presents its first frame
only after a buffer mapped behind its pipelines comes back. It goes with
the game's first frame on screen (`on_screen`) or when the load stops.
Until then the game's clock stands still, in every browser
(`first_picture.rs`, `Hold`): no ticks and no input reach it, while Back and
the page's seats keep working. Growing Guns' match ran eight seconds behind
"Preparing graphics" in Zen, and the bots had shot its player before the
first picture (Joep, 30 December 2026). A game that draws nothing without
ticks gets them.
`?curtain=on|off` overrides (`curtain_wanted`: default Firefox). An HTML
game not opened ahead loads behind it in every browser (its engine starts
on the page's thread), and is shown only once it said ready and drew two
frames after start (html-game.js `reveal`; Joep: Ball Kickers went full
screen before it had loaded). Leaving it grabs its canvas for the room's
TV (`takeShot`). `play-smoke.cjs` counts room pauses only while the
curtain does not cover it, and takes pictures of the curtain while the
game compiles: Playwright Firefox (lavapipe), 3 December 2026, Stack
Together, Collateral Damage, Spellstorm, Dead Miles, Neon Siege: longest room
pause 356-475 ms (the room's own frame time there, 300-450 ms), before 1.2-17.5 s;
every curtain picture differs from the one before. Not Sideways there: a
software GPU takes 16 s for each of its frames, and the curtain stood
still for its first one (a frame the page waits for).

Off by default since Joep tried it in Zen the same day: the loading screen
must never wait for a game, it goes to the room ("Getting Dead Miles
ready"). `?cover=on` turns it on: so the first Play needs no curtain there either, the page's first loading
screen stays up past the room's first frame (`app::web::hold_first_cover`,
the room not drawn meanwhile) while the game up next gets ready behind it,
shaders and renderer included ("Getting Relay Keepers ready"). It goes
once that game is prepared (worker_game.rs `ready_ahead`; an HTML game:
once it said ready), with nothing up next, when a game starts, or after
60 s (game-room main.rs `first_cover_check`). Playwright Firefox, 3 December 2026: Relay Keepers ready 3.3 s
after the room, then "ready 63 ms after Play", first frame 956 ms;
Sideways ready 8.7 s after the room, Play 61 ms. Other games are not: a game may keep its own "scene built" state
(Spellstorm then had "no renderer"). In Chrome and Edge the browser host builds such a renderer twice
(`app::web` `prewarm`): first with every pipeline made through
createXPipelineAsync, which the browser compiles in parallel on worker
threads, and invalid stand-ins handed back (that renderer is dropped); once
those settle, for real, when the same pipelines come from the browser's
pipeline cache. `?prewarm=off` builds once, the plain way; `?prewarm=on`
forces it in other browsers. Default on in Chrome, Edge and desktop Safari. The log says "N pipelines compiling in parallel"
and "compiled in X ms". `?shader_salt=N` renames every shader entry point
(`NAME_wsN`), so the browser's caches miss and every pipeline compiles
cold, as on the first visit after a release; a new N gives a new cold run.
Safari's cache ignores entry-point names (Safari 27.2: still warm with a
new salt), so there it does not give a cold run.

## The page

The engine (`app::web`) knows one element of the page, the canvas
`#warp` (without it winit appends its own). Everything else it shows
goes through hooks the page may define on `window.warpPage`; a page
without one simply shows nothing of it:

| Hook | Called with | The page shows |
| --- | --- | --- |
| `progress(fraction, step)` | 0..1 or `null` (done), a line | its loading box |
| `log(text)` | the pinned lines and the last ten | its log box |
| `curtain(title, cover)` | a title and cover URL, or `null` | a curtain over the room while a game loads (Firefox); without this hook nothing hides the room |
| `curtainProgress(fraction, step)` | 0.02..1, a line | the curtain's bar and line |

`engine/crates/app/web/index.html` (the engine's own page) defines
`progress` and `log`; the Game Room's page all four. Other page hooks
(`warpHold`, `warpCrash`, `splitscreenVoice`, ...) are listed where
they are used.

## What the browser needs

- Engine rule (Joep, 6 November 2026): every pass fits 8 storage buffers
  per shader stage, the spec minimum. Data a pass reads is packed into a few
  shared buffers read through WGSL accessor functions (`scene_tables.rs`,
  `topology.rs`, `shade_scratch.rs`, `cull_tables.rs`, the cull `CullDraw`
  binding); optional features keep their own bind group. Check a change with
  `KERN_WEBGPU_LIMITS=spec` ([renderer switches](renderer-switches.md)).
- The GPU forest fits eight storage buffers per stage. Its preparation,
  integration, emission, and surface passes bind their own inputs. The
  budgeted refinement mode still requires ten. The default refinement
  path and both sun splat pipelines fit eight.
- At WebGPU's guaranteed sixteen sampled textures the renderer uses compact
  material lighting. Terrain, textured meshes, bark, voxel trees, and
  directional shadows use the GPU scene and its visibility buffer. The
  wider material layout enables the full lighting effects on devices that
  support it. `KERN_WEBGPU_LIMITS=spec` and `=mac` exercise those limits on
  a native adapter. These runs do not exercise a browser's shader compiler.
- The page caps storage buffers at ten (no trees, `app::web`) on WebKit and
  on Windows, `?trees=1` tries anyway, `?trees=0` caps anywhere. Windows
  (Chrome 158, Edge, Zen; D3D12) drew frame 1, then took 59 s over frame 2
  and lost the device ("A valid external Instance reference no longer
  exists"), Sentry SPLITSCREEN-BROWSER-HOST-8, 26 November 2026. Which pass
  stalls is not known yet.
- Devices below eight storage buffers or sixteen sampled textures can use
  the three-buffer procedural terrain renderer. `KERN_PORTABLE=1` selects
  it explicitly.
- Optional features are used when there: timestamps natively (not in a
  browser: Chrome 156 on an M5 Pro, Dawn on Metal, lost the device with
  "Insufficient Memory" as soon as a pass wrote timestamps, so
  `render/src/gpu.rs` leaves them out on wasm32 and a browser build has no
  GPU pass times); `primitive_index`
  (meadow visibility) has a fallback. There is no pipeline cache.

## How the build differs

- `app::web` is the shell: it takes the canvas `#warp` (or adds one),
  requests the adapter and device asynchronously
  (`Gpu::for_surface_async`), and draws on the browser's frame callbacks.
  The canvas has no sRGB format, so the shell renders into an sRGB view of it.
- No threads: `render::par::scope` is `std::thread::scope` natively and runs
  each spawned job at once in a browser. `terrain_fly` builds scenes,
  forests and sun bakes inline there (`background`), which stalls the page
  while it works; `app::web::yield_to_browser` lets the progress bar paint
  before each long step. Warp games' own background work (skin maps, plant cooks)
  runs inline there too, and recorded samples are not fetched (the synth
  sounds play).
- Texture layers always stream in a browser (`texture_stream.rs`): a new
  renderer starts with each layer's small mips and `Stream::pump` bakes one
  layer a frame, so a scene is up in well under a second instead of the
  20+ s it took to bake every layer and Warp Human face at once. Faces bake
  at 128 texels on the body they already have (no refit or age settling,
  which took ~1.6 s a face) and once per page: a renderer rebuilt mid-game (a new look
  when a player joins) reuses them. Every renderer build of 500 ms or more
  logs its slowest steps (`renderer built in ...`), and every layer that
  took 50 ms or more logs `texture layer N baked in ...`. Mips there are
  plain 2x2 averages (`texture_mips::resize`), without the linear-RGB
  cutout pass, and the arrays stay RGBA8 (no BC7 encoding): each took
  seconds a layer on the page thread.
- Joining mid-game: a controller nobody plays with that is touched in a
  game shows "Press A to join this game" (the keyboard: Enter), or, when
  the game's `app::Game::takes_joins` is false, that A joins from the next
  game. A then seats them in the party and the page calls
  `app::web::player_joins`, which hands the running game
  `app::Game::player_joins(name, color)` before its next tick; the new
  player drives the game's next player in controls order. Luau games take
  up to four people through the page's seats and their `player_joined`
  hook; Spellstorm adds a wizard with random tomes; other Rust games keep
  the player for the next game. Under the desktop host (the daemon) the
  same happens without the page: the daemon seats a spare controller that
  presses A, and the game shows the hint itself as a toast
  (`splitscreen_club::party::Party::watch_joins`, `app::Game::notice`).
  Luau games and Spellstorm declare `participation` with `instant_join`
  (`Party::offer_joins(true)`) and take the new seat from `party_updated`;
  Space Racer and Growing Guns say "you play from the next game".
- Loading screen: no tagline; with `?game=NAME` it names the game and shows
  its cover (from games/library.json) while everything loads. The page
  registers the cloud room itself while the engine downloads
  (`window.splitscreenRoom`, POST /v1/lobbies/register with the device id
  in localStorage) and shows the phone QR code and room code at once
  (qrcode.js, qrcode-generator 1.4.4, MIT); the engine takes that token over
  (cloud.rs `register_early`) instead of registering again.
- Time comes from `web_time::Instant` (`std::time::Instant` natively).
- Files: the page fetches the textures first and hands them to
  `render::files::preload`; `render::files::read` and `open_image` find them
  by file name. Natively these read the filesystem.
- meshoptimizer's cluster LOD builder is C++ that needs parts of the C++
  standard library; `engine/vendor/meshopt` supplies them on wasm32 (see its
  `WARP.md`), and `render/src/web.rs` supplies `operator new`/`delete`.

## Open

- Trees: their cooked assets are cached on disk natively (`build/cook-cache`,
  about 260 MB for one forest); a browser cooks them at every load.
- Shaders are compiled by the browser's own WGSL compiler (Tint in Chrome),
  which runs WGSL's uniformity analysis; naga does not. In `cull.wgsl` lane 0
  decides whatever guards a barrier and shares it with
  `workgroupUniformLoad`. Other modules have not been checked the same way.
  Test in Chrome after changing a compute shader with barriers.
- Tint also follows WGSL's grammar where naga is lenient: operators the
  grammar keeps apart need parentheses (`(a * b) ^ c`, not `a * b ^ c`;
  likewise `&` with `|`, a bitwise operator or shift with anything else,
  chained comparisons, `&&` with `||`). One such expression in shade made
  the whole lighting pass invalid in every browser. `render::wgsl_lint`
  checks every `.wgsl` in the repository and the renderer's inline WGSL for
  it in the normal test run (`cargo test -p render --lib wgsl_lint`).
- Measurements and the feasibility check:
  [log entry](log/2026-11-05-browser-feasibility.md).
