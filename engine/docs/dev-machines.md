# Working in the cloud, on Mancave and from captures

How to set up, build, look at your change and measure it on the machines Warp
is developed on. For the tests and script format themselves see
[building and running](building-and-running.md).

## Cloud container

Four CPU cores, 15 GB of memory, no GPU, usually a shallow clone
(`git fetch --unshallow` before you search
history).

```sh
apt-get update -q && apt-get install -y -q libasound2-dev libudev-dev pkg-config mesa-vulkan-drivers libvulkan1
cargo fetch --locked
cargo build --release --locked -p warp --bin warp      # then use target/release/warp
```

- Without `apt-get update` first, the install finds no packages. Without
  these packages the `app` crate does not build (ALSA and udev) and there is
  no Vulkan device.
- `mesa-vulkan-drivers` is lavapipe, a software Vulkan device.
  `KERN_ADAPTER=software` picks it. If a tool still finds no adapter, set
  `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`.
- Pictures from lavapipe are right. **Its frame times mean nothing**: time
  the GPU on Mancave, and say which one a picture or number came from.
- A first release build of `warp` takes about 8 minutes. The whole workspace
  with the many `theft_auto_*` test binaries takes 20 to 30 minutes. Name
  the package and test you need. Run a long build in the background and read
  or write code meanwhile.
- Give each worktree its own `target/`. Sharing one leaves stale artifacts
  ("no `x` in the root").
- Do not merge or edit sources while tests run; shader tests read them.
- `pip install bpy` gives headless Blender (Python 3.13) for the prop recipes.

## Previews

Pictures without a window. Look at the picture before you call a visual
change done, from more than one angle and light.

| Game | Command (add `KERN_ADAPTER=software` without a GPU) |
| --- | --- |
| Any Luau game | `warp script games/NAME FILE.json --out DIR [--seed N] [--players N]` |
| Collateral Damage | the same with `games/warp-theft-auto`, scripts in its `scripts/` |
| Growing Guns | `growing-guns script games/growing-guns/scripts/smoke.json --out DIR`, or `growing-guns shot --out s.png --views 4 --seconds 4` (package `growing-guns-app`) |
| Sideways | `sideways shot shot.png --size 960x540 --frames 900 --taa 4` (package `cli`) |
| SpaceRacer | `spaceracer --script games/spaceracer/scenarios/native-race.json --out DIR --biome forest` (package `spaceracer-app`) |
| Spellstorm | `spellstorm shot --out s.png --size 1280x720 --biome 0 --at 40` (package `spellstorm-app`) |
| Terrain | `cargo run --release -p app --example terrain_fly -- --shot s.png --style alpine` |
| One procedural terrain, CPU against GPU | `cargo run --release -p render --example procedural_terrain -- --dump --only NAME` |
| The browser page | `node --test engine/tools/test_browser_page.cjs` (about 10 s, no wasm build) |
| A game in the browser | `python3 engine/tools/build-web.py --warp --games NAME`, then `xvfb-run -a node engine/tools/play-smoke.cjs build/web --offline --games NAME` |

A minimal script for a Luau game:

```json
{ "size": [1280, 720], "steps": [
  { "ticks": 60 },
  { "cmd": "lua print(world.count())" },
  { "bench": 10 },
  { "capture": "a.png", "state": "a.json" } ] }
```

- Put `{"bench": 10}` before a `capture`. It draws ten frames without
  ticking, so temporal antialiasing settles; otherwise the picture is blurred.
- `lua CODE` in `cmd` runs in the game's console. `require` does not work
  there: export what you need from `main.luau` in a `debug` table, or put it
  in `state`. `print` shows up in the output.
- Saving a script of the game while `warp script` runs hot-reloads it and can
  fail the run.
- Start small: one angle at 960 x 540, then more. On lavapipe a scene with
  Warp Humans costs a minute or more per capture, a terrain scene 30 to 55 s
  to build, Sideways about 3 minutes per shot.
- `KERN_SHADER_DIR=COPY_OF_SHADERS` tries edits to the shading chain without a
  Rust rebuild.
- To compare one person before and after, keep the pool name the same: it is
  part of the seed.

## Mancave and other shared machines

Mancave (Windows, RTX 5070 Ti) is shared by many sessions and by the people
who play on it. Its disks are nearly full. Use it for GPU times, long builds
and full test runs, but not while someone plays, watches or measures: look
first, and never close the Game Room (that quits the whole host).

- `C:\dev\warp-gg` is the only Warp clone. Do not clone again; add a worktree
  for your task with `git -C C:\dev\warp-gg worktree add C:\dev\wt\<topic>`.
  Reuse an existing worktree for the same topic. When your task is done (its
  commits pushed), remove it with `git worktree remove` in the same session.
- Do not copy a checkout into a dated folder as a baseline; use a worktree at
  that commit and remove it afterwards.
- Crate sources are shared in `%USERPROFILE%\.cargo`, compiled dependencies
  through sccache (`RUSTC_WRAPPER=sccache`, cache in `C:\sccache` on the NVMe
  drive, 30 GB cap; `E:` is a slow HDD). A new worktree's first build reuses
  them. Each worktree keeps its own `target/`; never set a shared
  `CARGO_TARGET_DIR`, parallel builds would block on its lock and overwrite
  each other's binaries.
- Captures and measurements go to `C:\dev\perf\<YYYY-MM-DD-topic>`. Keep only
  what a log entry needs (a few JPEGs and the numbers) and delete the rest
  when the task is done.
- Delete only folders your task created. Anything else needs the owner's
  approval.
- Keep a playtest running during compilation where possible. A build is not
  proof of presentation.

On macOS (Metal) a fullscreen window in another Space is not presented, so its
fps is meaningless; use headless GPU pass times instead.

## Measuring

- Alternate before and after and repeat; a single run on a shared machine is
  noisy. Check that both runs used the tier and switches you think they did.
- Leave out warmup, startup and readback. CPU wall time and GPU time are
  separate, and the savings from omitting geometry do not add up.
- Replays: `engine/tools/run-frame-scenario.py` with
  `games/sideways/scenarios`. JPEG previews are the default; full PNG is for
  pixel tests and captures.
- What a frame costs, per pass and inside the shading passes: `warp costs`
  ([render costs](render-costs.md)).
- More tools: [diagnostics](../tools/README.md), [native
  profiling](native-profiling.md), [render suite](render-suite.md).

## Playtester captures

F4 opens the feedback overlay in every game on the `app` shell. Click or tap
a point, or press Esc. The capture writer saves
`build/screenshots/<game>-<ms>.png` with a `.json` of the game's state,
camera, GPU, fps and debug-menu settings, and copies the image to the
clipboard. Each capture is also noted in `<temp>/warp-live/feedback.jsonl`; the
live MCP tool `feedback` (in every `--live` game and in `warp-mcp`, also with no
game running) returns the newest captures, image and JSON together.
`terrain_fly --from <that.json>` puts the camera back where it was. F3 is the
stats overlay, F10 the debug menu (render and light switches, LOD, render
height, GPU pass times; games add their own).

Sideways also accepts F12. Call MCP `feedback` with `diagnostics: false` to
locate the PNG, then use the JSON beside it. If it has `player_point`, run
`warp inspect F12.json` to inspect that point. Pick the command by task:

- A tree, car or material under a pixel: `warp inspect F12.json --pixel X Y`,
  in original PNG coordinates.
- A lighting artifact on a static surface: `warp relight F12.json --without gi
  --without shadow_strength`. Read `lighting.json` for source-triangle
  agreement, repeat stability and brightness, and open `comparison.png`.
- Handling, or a physics change: `warp compare F12.json --baseline main
  --state-only`. Read `comparison.json` for baseline agreement and the first
  differing tick.
- The rendered drive and pass timings: the same without `--state-only`.

[Files, prerequisites and headless examples](warp-cli.md#sideways-feedback).
For Growing Guns, read `replay.input_history` in the JSON for inputs and
tick-stamped live edits ([replay
workflow](../../games/growing-guns/README.md#replay-a-moment-while-editing-graphics)).
