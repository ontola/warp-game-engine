# Warp Game Engine

Warp is a Rust game engine for couch games (up to four players on one screen)
built for fast iteration with AI: everything is code and text, simulations
replay bit for bit, rendering runs headless, and a running game can be
inspected and changed over MCP. One Cargo workspace, run everything from the
repository root.

This file is the short version every session needs. It says where the rest is.
Do not read the long guides from top to bottom: several are over 60 KB. Open
the section you need (`grep -n '^#' FILE` lists them).

## Find it

| You want to | Go to |
| --- | --- |
| Know what exists before making an asset, generator or game logic | [INDEX.md](INDEX.md): per game, plus [Find by need](INDEX.md#find-by-need) |
| Make or change a Luau game | The whole API, compact: [`types.d.luau`](engine/crates/warp/starter/types.d.luau). Prose: [warp-cli.md](engine/docs/warp-cli.md#the-luau-api). Ready-made parts: [kit.md](engine/docs/kit.md). Smallest game: `games/hello-warp` |
| Decide between Luau and Rust | [luau-or-rust.md](engine/docs/luau-or-rust.md). New game code starts in Luau and moves to Rust when it loops over many things per tick |
| Make a Rust game | [making-a-game.md](engine/docs/making-a-game.md), [game-api.md](engine/docs/game-api.md) |
| See your change as a picture, without a GPU or window | [Previews](engine/docs/dev-machines.md#previews): one command per game |
| Set up the cloud container, or work on Mancave | [dev-machines.md](engine/docs/dev-machines.md) |
| Understand an odd error, picture or red test | [known-traps.md](engine/docs/known-traps.md), by symptom |
| Know which tests your change needs | `python3 engine/tools/preflight.py` prints them ([below](#before-you-push)) |
| Change people (Warp Humans) | [warp-humans.md](engine/docs/warp-humans.md), [motion.md](engine/docs/motion.md) |
| Change materials, shaders, a game's `surface.wgsl` | [materials.md](engine/docs/materials.md), [rendering.md](engine/docs/rendering.md), [renderer-switches.md](engine/docs/renderer-switches.md) |
| Change terrain, water, trees, grass | [terrain.md](engine/docs/terrain.md), [water.md](engine/docs/water.md), [vegetation-architecture.md](engine/docs/vegetation-architecture.md) |
| Change cars, collision, breakable props, ragdolls | [physics.md](engine/docs/physics.md) |
| Make props, trees or other models | [Asset pipelines](INDEX.md#asset-pipelines), [prop-iteration.md](engine/docs/prop-iteration.md) |
| Know what rendering costs, down to a step inside a shader | `warp costs games/NAME`, or the MCP tool `render_costs` in a running game ([render-costs.md](engine/docs/render-costs.md)) |
| Know where a Luau game's tick time goes, per function and line | `warp profile games/NAME --players 4` ([warp-cli.md](engine/docs/warp-cli.md)) |
| Change sound | [audio.md](engine/docs/audio.md) |
| Draw any UI | [the club's DESIGN.md](lobbies/game-room/DESIGN.md) first |
| Work on the browser, the Game Room, load times | [browser.md](engine/docs/browser.md), [loading-progress.md](engine/docs/loading-progress.md) |
| Act on a playtester's F4 or F12 capture | [Playtester captures](engine/docs/dev-machines.md#playtester-captures) |
| Know what works now and what is open | [status.md](engine/docs/status.md) |
| Anything else | [The guide index](engine/docs/README.md) |
| Know why something is the way it is | [The development log](engine/docs/log/README.md): dated evidence, not current docs |

## Map

| Path | What it is |
| --- | --- |
| `engine/crates/kern` | Core: a game is a deterministic `Sim` in fixed ticks; digests, traces, simple collision. |
| `engine/crates/render` | The renderer (wgpu), headless by design. Shaders in `src/shaders/`, GPU probes in `examples/`. |
| `engine/crates/app` | The game shell: window, fixed tick, input, split screen, HUD, headless capture, scripted playtests. `examples/terrain_fly.rs`, `examples/hello.rs`. |
| `engine/crates/warp` | The `warp` executable that runs Luau games. API in `src/api.rs`, `kit/`, `templates/`, `starter/`, game tests in `tests/`. |
| `engine/crates/{audio,beat,physics,body,assets,architecture,net,live,script,splitscreen-club}` | One line each in [workspace.md](engine/docs/workspace.md). |
| `engine/tools/` | Python and Node diagnostics ([README](engine/tools/README.md)). `vibe-eval` scores model-made games, `vibe-studio` makes one from a prompt. |
| `engine/docs/`, `engine/docs/log/` | Guides on how things work now; dated experiments and measurements. |
| `games/`, `lobbies/game-room/` | The games and Splitscreen Club's lobby. Rust games have `sim` and `app` crates, Luau games a `main.luau`. All in [INDEX.md](INDEX.md). |
| `website/` | Static site generator for the engine's site. |
| `build/` | Ignored output: screenshots, captures, caches. |

Names that differ: Collateral Damage is `games/warp-theft-auto` (also "WTA",
earlier Warp Theft Auto and Donut Patrol), the Sideways app package is `cli`,
and splitscreen.club was called GameNight (`gamenight.json`,
`C:\dev\gamenight-*`).


## Run and check

```sh
cargo run --release -p warp -- check games/NAME --ticks 300          # Luau: errors in seconds, no GPU
KERN_ADAPTER=software cargo run --release -p warp -- script games/NAME FILE.json --out DIR   # pictures, no window
cargo run --release -p app --example terrain_fly -- --style alpine   # procedural terrain flight
cargo run --release -p cli --bin sideways                            # the rally game
```

Someone may be playing on the machine you run on. Measure and verify headless;
open a game window only when a person asks to play, and never start, focus or
kill windows you did not open. Run GPU fixtures serially, without a game
running. More in [building-and-running.md](engine/docs/building-and-running.md).

## Before you push

```sh
python3 engine/tools/preflight.py --fix
```

It takes seconds, repairs the copies that must stay equal, checks docs and
INDEX.md, and prints the compile and test commands CI will run for your
changes. Of the 108 red CI runs of 20 to 24 December 2026, 76 had one of two
causes it covers: a copy that was not updated, or a target nobody compiled.

- **Compile all targets of what you changed**: `cargo check --locked -p CRATE
  --all-targets`. A new field on a public struct breaks `render/examples/*`,
  which `--lib` does not build.
- **Merge `origin/main` first, then test.** CI tests the merge with main, and
  several sessions merge every hour.
- After a failure, re-run only what failed while you fix it.

`main` only takes pull requests whose `CI passed` check is green; a direct
push is refused. Push to a branch, open a pull request and merge it yourself
once the check passes; nobody needs to review it. Combine small commits in one
pull request. Never force push. If main itself is red, fix that first.

## Hard rules

**Never freeze.** No game may freeze the picture, not even for a second. Build
the next level, race or round in the background (worker thread, prewarmed
renderer: `Frame::set_renderer` with a renderer built off the frame) as soon
as nobody is playing anymore, so the input that starts it is instant. Compile
pipelines and upload assets before they are first needed (`prepare_explosions`,
`world.warm`). Only where that is truly impossible, show a loading screen with
a progress bar. Any frame over about 100 ms during play or between rounds is a
bug.

**Fix the cause, in the engine.** No clamps or caps that hide a symptom and
break correct behaviour elsewhere, and no changing a map or test scene to work
around a rendering fault.

**Releases.** Never copy, rsync, untar or symlink anything into `/play/` or
`/srv/gamenight/play-releases/` on the server, from any machine or session.
`/play/` only changes through the pipeline in
[play-release.md](engine/docs/play-release.md). Check the public
`/play/version.json` before reporting a release as live. Previews go to
`/playtests/GAME/NAME/` (same document, section 3).

**Dependencies point one way.** Games depend on the engine, never the reverse.
Engine APIs stay independent of any game; a game supplies assets and settings.
Engine examples may read Sideways' asset files (textures, `.kmesh` trees) but
copy game-owned data, such as recipe values, instead of depending on it.

**Determinism and time.** Physics stays at 120 Hz with four substeps.
Reorganization must preserve simulation output and retained asset bytes. Most
simulations tick at 60 Hz and are watched at 120 Hz: draw anything that moves
between its last two ticks with `Frame::alpha`, or it looks blurred and
doubled. Objects in `render::slots` get this from `Slots::tick` (start of every
tick) plus `Slots::flush_at` (draw); cameras and anything else blend prev/cur
themselves. The `warp` Luau runtime does both for every Luau game.

**Weak devices count.** At most 8 storage buffers per shader stage (the WebGPU
minimum). Heavy features are optional. A detail must look good on a fast PC
and still run on a phone and a Quest 2 ([graphics-tiers.md](engine/docs/graphics-tiers.md)).

**Other people's work.** Preserve attribution, licences and unrelated work.
Never reset or stash another task's changes. Check absolute paths and
dependencies before moves and deletions. Stop only a process you own, verified
by executable path, PID and creation time.

The performance target is one 4K output, four players, 120 FPS (8.33 ms);
regular games are at or near it ([numbers](engine/docs/status.md#target)).
Report resolution, reconstruction, sample count and scene with every
measurement, keep CPU wall time and GPU time apart, and leave out warmup and
readback. The Godot implementation, export pipeline and comparison workflow
are retired.

## Documentation

Docs describe how things work now; the log records how we got there. Update
them in the same commit as the change.

- **Something works differently**: rewrite that part of its guide in place, no
  dated "Update:" paragraphs. Update `engine/docs/status.md` if what is
  default, opt-in or open changed.
- **Something reusable was added, shared or moved**: its line in
  [INDEX.md](INDEX.md).
- **A new guide**: a row in `engine/docs/README.md`.
- **An experiment, measurement or rejected idea**:
  `engine/docs/log/YYYY-MM-DD-topic.md` with commit, machine, scene and
  numbers, listed in `engine/docs/log/README.md`. Never edit an old entry to
  make it current.
- **You lost time on something the next session will hit too**: a row in
  [known-traps.md](engine/docs/known-traps.md). Remove a row once its cause is
  fixed.
- **A new `KERN_*` switch**: declare it in `render/src/switches.rs`, read it
  only through that module, and give it a row in
  `engine/docs/renderer-switches.md` (a test checks both).
- **Growing Guns**: its README's status tables say how far the port is. Update
  them with any change a player would notice.
- `engine/HANDOFF.md` is retired; do not recreate it.
