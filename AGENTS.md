<<<<<<< HEAD
# Warp Game Engine

Warp is a Rust game engine for couch games (up to four players on one screen)
built for fast iteration with AI: everything is code and text, simulations
replay bit for bit, rendering runs headless, and a running game can be
inspected and changed over MCP. Its focus is procedural outdoor worlds.
Start with [engine/docs/README.md](engine/docs/README.md) (the docs index),
[engine/docs/overview.md](engine/docs/overview.md) and
[engine/docs/status.md](engine/docs/status.md) (what works now, what is open).

One Rust workspace, with Cargo.toml and Cargo.lock at the repository root.

## Publishing splitscreen.club/play/

Never copy, rsync, untar or symlink anything into `/play/` or
`/srv/gamenight/play-releases/` on the server, from any machine or session.
`/play/` only changes through the release pipeline in
[engine/docs/play-release.md](engine/docs/play-release.md): push to main, the
*Play release candidate* workflow builds and checks that commit (including the
two-seat Apache in Warp Theft Auto), and the prod monitor installs the
candidate with `promote-play.py` after Joep's yes. Previews go to
`/playtests/GAME/NAME/` (same document, section 3).

## Map

| Path | What it is |
| --- | --- |
| `engine/crates/kern` | Engine core: a game is a deterministic `Sim` in fixed ticks; state digests, divergence search, value traces. |
| `engine/crates/render` | The renderer (wgpu): headless by design, renders into textures. Clusters/LOD, shadows, GI, sky and fog, procedural terrain (`terrain_field`, `procedural_terrain`), grass (`meadow*`), trees and vegetation (`vegetation_asset`, `plant_recipe`, `foliage_*`, `voxel_*`), HUD, debug UI widgets. Shaders in `src/shaders/`. Many GPU probes in `examples/`. |
| `engine/crates/app` | The game shell: window, fixed tick, input, split screen, HUD, headless capture and `bench`. Built-in keys: F3 stats overlay unless the game uses F3 (`stats.rs`), F10 debug menu (`debug.rs`), F11 fullscreen, F12 feedback screenshot (`screenshot.rs`). Example games in `examples/` (`terrain_fly`, `hello`). |
| `engine/crates/audio` | Synthesised engine and effect sound. |
| `engine/crates/physics` | Rapier rigid bodies with enhanced determinism. |
| `engine/crates/body` | Bodies that move without hand animation: a standard skeleton, built-in motion-captured clips (CC0), `Gait` (what to blend from what a body does, pace from leg length), rigs of rigid pieces. |
| `engine/crates/assets` | Asset import for scenes. |
| `engine/crates/architecture` | Buildings inside and out from glTF (AtomicBuildings, IFC via IfcConvert): room bake grid, room and outside shots. Guide `engine/docs/architecture.md`. |
| `engine/crates/net` | Online play over iroh (QUIC). |
| `engine/crates/splitscreen-club` | Native Splitscreen Club client (party host, seats, wire contract). |
| `engine/crates/script` | Luau scripting host with hot reload. |
| `engine/crates/live` | Live control of a running game over MCP. |
| `engine/crates/warp` | The `warp` executable: runs games made only of Luau scripts, synth patches and assets. `kit/` is the game kit (Luau libraries every game can `require`, guide `engine/docs/kit.md`), `templates/` the games `warp new --template` writes. |
| `engine/tools/vibe-eval` | The vibecode eval: prompts a model to make games from `prompts.json` and scores them headless (`vibe-eval.py --help`). |
| `engine/tools/vibe-studio` | The service that makes a couch game from a prompt during a Splitscreen Club session: Claude writes it with the kit, bots playtest it, it fixes what fails (README there). |
| `engine/docs/` | Guides that describe how things work now, `status.md`, and `renderer-switches.md` (every `KERN_*` variable). |
| `engine/docs/log/` | The development log: dated experiments, measurements and session notes (`*-rNN.md` are iterations). Evidence, not current docs. |
| `engine/tools/` | Python diagnostics: frame budgets, hitches, scenario replay. |
| `games/sideways/` | The rally game: `sim` (simulation), `app` (renderer integration, the `cli` package builds the `sideways` executable), `determinism` (`gdcompat`: deterministic math/RNG, not Godot), assets, scenarios, tools. |
| `games/growing-guns/`, `games/spellstorm/` | Rust games with `sim` and `app` crates. Growing Guns is a port of the Godot game (github.com/ontola/growing-guns); its README's status tables say how far the port is: update them in the same commit as any change a player would notice (a test checks modifiers, settings, knobs and the card count). |
| `games/hello-warp/`, `neon-siege/`, `neon-trails/`, `stack-together/` | Luau games run by `warp run games/NAME` (no Rust). |
| `lobbies/game-room/` | Splitscreen Club's lobby game. Its [DESIGN.md](lobbies/game-room/DESIGN.md) is the UI design guide for all club chrome (browser host, lobby HUD, catalog, overlays, engine start menu): read it before drawing any UI. |
| `website/` | Static site generator for the engine's site. |
| `build/` | Ignored output: screenshots (`build/screenshots`), captures, caches. |

Dependencies point one way: games depend on the engine, never the reverse.
Keep engine APIs independent of Sideways; a game supplies assets and settings.
Engine examples may read Sideways' asset files (textures, `.kmesh` trees) but
copy any game-owned data (such as recipe values) instead of depending on it.

New game code starts in Luau and moves to Rust when it loops over many
things per tick; see [engine/docs/luau-or-rust.md](engine/docs/luau-or-rust.md).

## Running things

```sh
cargo run --release -p app --example terrain_fly -- --style alpine   # procedural terrain flight
cargo run --release -p app --example terrain_fly -- --bench 120       # headless, GPU time per pass
cargo run --release -p cli --bin sideways                             # the rally game
cargo run --release -p warp -- run games/hello-warp                   # a Luau game
```

Feedback loop with a playtester: F4 opens Warp’s feedback overlay. Click or tap a point, or press Esc. The capture writer saves `build/screenshots/<game>-<ms>.png`
plus a `.json` with the game's state, camera, GPU, fps and debug-menu settings,
and copies the image to the clipboard, for every game on the `app` shell
(Sideways included). Each capture is also noted in
`<temp>/warp-live/feedback.jsonl`; the live MCP tool `feedback` (in every
`--live` game and in `warp-mcp`, also with no game running) returns the
newest captures, image and JSON together. `terrain_fly --from <that.json>`
puts the camera back where it was. F10 opens the engine debug menu (render and
light switches, LOD, render height, GPU pass times; games add their own).

For a Sideways F12 bug report, call MCP `feedback` with `diagnostics: false`
to locate the PNG, then use the JSON beside it. Sideways also accepts F12 for the shared F4 overlay. The player clicks or taps the problem, or presses Esc to skip marking. If the JSON has `player_point`, run `warp inspect F12.json` to inspect that point directly. Choose the command by task:

- Identify a tree, car or material under a pixel: `warp inspect F12.json --pixel X Y` returns JSON. Use original PNG coordinates.
- Isolate a lighting artifact on a static surface: `warp relight F12.json --without gi --without shadow_strength` uses the player point or `--pixel X Y`. Read `lighting.json` for source-triangle agreement, repeat stability and brightness. Open `comparison.png` for the crops.
- Reproduce handling or check a physics change: `warp compare F12.json --baseline main --state-only`. Read `comparison.json` for baseline agreement and the first differing tick in the captured window.
- Compare the rendered drive and per-pass timings: omit `--state-only`. The output includes synchronized before/after clips.

[Capture files, prerequisites and headless examples](engine/docs/warp-cli.md#sideways-feedback).
For Growing Guns, inspect `replay.input_history` in the F12 JSON for inputs and tick-stamped live edits. [Growing Guns replay workflow](games/growing-guns/README.md#replay-a-moment-while-editing-graphics).

Procedural terrain has one height function in two copies that must stay
line for line identical: `render/src/terrain_field.rs` (CPU: LOD error,
collision, baking) and `render/src/shaders/terrain_field.wgsl` (GPU patches).
Check parity with `cargo run --release -p render --example procedural_terrain
-- --dump --only NAME` (one shot at a time; the full suite reports false
mismatches). Surface shading lives in `shaders/terrain_surface.wgsl`. The forest
(where trees stand, and what a distant forest looks like) is
`render/src/forest_field.rs` with `shaders/forest_field.wgsl`, also line for
line identical (its `gpu_matches_cpu` test checks them); sample the terrain
at a cut above 0, since `x / 0` in the terrain fade is not portable WGSL. Far
mountain shadows are baked (`procedural_terrain::sun_heightfield` into
`Scene::terrain_sun`); keep heightfield heights at the -1e9 sentinel for
procedural terrain, real coarse heights black out pixels in GI/transmittance.

## Checkouts and build output on shared machines

Mancave (Windows, RTX) is shared by many sessions and its disks are nearly
full. Keep one clone per repository and reuse it:

- `C:\dev\warp-gg` is the only Warp clone. Do not clone again; add a worktree
  for your task with `git -C C:\dev\warp-gg worktree add C:\dev\wt\<topic>`.
  Reuse an existing worktree for the same topic. When your task is done (its
  commits pushed), remove it with `git worktree remove` in the same session.
- Do not copy a checkout into a dated folder as a baseline; use a worktree at
  that commit and remove it afterwards.
- Rust: crate sources are already shared in `%USERPROFILE%\.cargo`. Compiled
  dependencies are shared through sccache (`RUSTC_WRAPPER=sccache`, cache in
  `C:\sccache` on the NVMe drive; E: is a slow HDD, 30 GB cap), so a new worktree's first build reuses them. Each
  worktree keeps its own `target/`; never set a shared `CARGO_TARGET_DIR`,
  parallel builds would block on its lock and overwrite each other's binaries.
- Captures and measurements go to `C:\dev\perf\<YYYY-MM-DD-topic>`. Keep only
  what a log entry needs (a few JPEGs and the numbers; large sequences go to
  the project's shared files) and delete the rest when the task is done.
- Delete only folders your task created. Anything else needs the owner's
  approval.

## Rules

Preserve attribution, licenses and unrelated work. Never reset or stash another
task's changes. Check absolute paths and dependencies before moves/deletions.
Commit and push straight to `main` (no pull requests); never force push.

Physics stays at 120 Hz with four substeps. Reorganization must preserve
simulation output and retained asset bytes. The Godot implementation, export
pipeline and comparison workflow are retired.

Games are played on 120 Hz screens while most simulations tick at 60 Hz:
anything that moves must be drawn between its last two ticks with
`Frame::alpha`, or it looks blurred and doubled. Objects in `render::slots`
get this from `Slots::tick` (start of every tick) plus `Slots::flush_at`
(draw); cameras and anything else blend prev/cur themselves. The `warp`
Luau runtime does both for every Luau game.

Someone may be playing on the machine you run on. Measure and verify headless
(`--shot`, `--dump`, `--bench`, unit tests, render examples); open a game
window only when a person asks to play, and never start, focus or kill windows
you did not open.

## Validation and iteration

Run focused checks appropriate to the change:

```sh
cargo check --locked --workspace --all-targets
cargo test --locked -p render --lib
cargo test --locked -p app --lib
cargo test --locked -p cli --bin sideways
games/sideways/tools/test-play-dev.ps1              # Windows
games/sideways/tools/play-dev-windows.ps1 -Restart  # Windows
```

Before pushing a change to the browser host page (`lobbies/game-room/examples/browser/*.js`
or its `index.html`), run its page test: the page scripts in headless Chromium
without a wasm build, failing on any page, console or worker error (about 10 s):

```sh
node --test engine/tools/test_browser_page.cjs
```

Run GPU fixtures serially without a simultaneous game. Stop only an owned
process, verified by executable path, PID and creation time. Keep a playtest
running during compilation where possible; a build is not proof of presentation.

Use engine/tools/run-frame-scenario.py with games/sideways/scenarios for replay.
JPEG previews are default; full PNG is for pixel tests and F12. Exclude warmup,
startup and readback from steady-frame results. CPU wall time and GPU time
are separate. Geometry omission deltas are non-additive. On macOS (Metal) a
fullscreen window in another Space is not presented, so its fps is meaningless;
use headless GPU pass times instead.

Target: one 4K output, four players, 120 FPS (8.33 ms). Regular game content is
at or near it (Growing Guns four views at native 4K: about 8.4 to 8.6 ms GPU; Space
Racer city: about 9 ms) and plays smoothly. Only the dense vegetation stress
cases (Sideways forest/meadow, `terrain_fly`) are far over, at about 40 ms; that
is a vegetation cost, not a split-screen limit, so it is no reason to avoid Warp
for a new four-player game. Report actual resolution, reconstruction, sample count
and scene. No further Godot comparison.

See both READMEs, engine/docs/status.md and, for vegetation,
engine/docs/vegetation-architecture.md.

## Documentation

Docs describe how things work now; the log records how we got there.

- When a change alters how something works, update the guide for that part
  (or write one) in the same commit, and update `engine/docs/status.md` if
  what is default, opt-in or open changed. Rewrite in place: no dated
  "Update:" paragraphs, no "previously" history in a guide.
- Experiments, measurements, rejected candidates and session notes go in
  `engine/docs/log/YYYY-MM-DD-topic.md` (listed in `engine/docs/log/README.md`),
  with the commit, machine, scene and numbers. Never edit an old log entry to
  make it current.
- `engine/HANDOFF.md` is retired; its history is `engine/docs/log/handoff.md`.
  Do not recreate it.
- A new `KERN_*` switch gets a row in `engine/docs/renderer-switches.md`.
  The renderer declares every switch it reads in `render/src/switches.rs` and
  reads it only through that module; a test there fails on a raw
  `var("KERN_...")` or on a declared switch missing from the docs.
=======
# Working on Sideways

A realistic gravel rally game for GameNight, in Godot 4.5 (Forward+, Jolt
physics). Up to four players drive the same stage at once in split screen.
The GameNight game playbook is the general guide:
https://gamenight.ontola.io/docs/playbook

## Where things are

| File | What |
| --- | --- |
| `main.gd` | GameNight lifecycle, players, stage rounds, split screen, Start menu, flags |
| `src/car.gd` | the car simulation: suspension, Pacejka tyres, engine, clutch, gearbox, diffs |
| `src/car_spec.gd` | numbers per car (mass, springs, torque curve, gears) |
| `src/surfaces.gd` | grip per surface (gravel, loose, grass, dirt) |
| `src/stage.gd` | stage layout: centre line, heights, crests, ditches, pace notes |
| `src/stage_builder.gd` | terrain chunks, road ribbon, colliders, tree spots |
| `src/ai.gd` | bot driver (pure pursuit + speed plan) |
| `src/hud.gd`, `src/chase_camera.gd` | per-player instruments and camera |
| `tests/bench.gd` | handling bench: 0-100, top speed, braking, skidpad, handbrake turn |

## The driving model

The ingame `VehicleBody3D` is not used. `Car` is a `RigidBody3D` with our own
forces in `_integrate_forces`: per wheel a ray, spring, damper, bump stop and
anti-roll bar; a combined-slip Pacejka tyre whose slip is a relaxation-length
state; wheels, engine and couplings in four substeps per 240 Hz tick, with
clutch and diffs solved implicitly. The handbrake opens the centre coupling.
Change a number, then run the bench and compare.

## Check every change

    godot --headless --import
    tools/check.sh                                               # parse errors per script
    godot --headless --path . --fixed-fps 240 --script res://tests/bench.gd
    godot --headless --fixed-fps 240 --path . -- --sim 30000 --seed 1 --km 2
    python3 tests/lifecycle.py --godot godot                     # needs websockets

A script with a parse error makes headless runs hang instead of failing.
Untyped values from Dictionaries (`spec.x`) need an explicit type: `var a: float = spec.x`.

## See it without a person

`tools/shot.sh out.png --frames 1600 --seed 1 --at 300 --cam chase` renders
one frame with the real renderer on lavapipe (slow, minutes). `--views 2`
shows split screen with bot drivers. `GAME_TRACE=1` prints what happens;
`GAME_DEBUG=1` prints car state twice a second.

## Rules

- Start playing at once; no setup screen before the first stage.
- Every option is a GameNight setting (`SETTINGS` in main.gd) and sits in the
  Start menu. The menu shows the title, Resume, New stage, then settings,
  with no button hints. Never bind Back.
- Deterministic: global RNG seeded from `--seed`, simulation in `_physics_process`.
- Push to main. Assets: Poly Haven (CC0) textures and sky; credits in CREDITS.md.
>>>>>>> d8e506c5 (Sideways: split-screen gravel rally with a custom tyre and drivetrain sim)
