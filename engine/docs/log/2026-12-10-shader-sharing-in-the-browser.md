# Shader sharing in the browser, 10 December

The [shared shade plan](../shared-shade-plan.md) says a step is done when
the browser build shows it. This is the first run of branch
`shared-shade/browser` (the game-free shade module, per-entry constants and
feature profiles, the instance count as a run-time word in the cull tables,
the `warp_` library in front of every game surface, the full shade as stage
functions) in Splitscreen Club itself: the wasm32 + WebGPU build, the Game
Room, every game on its shelf opened from the room in one page session.
It answers two questions: does every game still run, and which pipelines
does each game share with the room and the games before it, as the browser
sees them. It compares with the native-run reports in the
[baseline](2026-12-09-shader-sharing-baseline.md) and the
[feature profiles](2026-12-10-shader-feature-profiles.md) logs.

## Method

- Build: `engine/tools/build-web.py --warp` at f63d0660 (branch
  `shared-shade/browser`, on top of origin/main 98920fa4), wasm 54.9 MB.
  Tools: commits 0540b999 and 5c24aff4 (below).
- Browser: Playwright's Chromium 158.0.8127.88 with WebGPU on SwiftShader
  (Vulkan on the CPU), in a virtual X display, 640x360 page, `render=180`,
  two players. Cloud container, 4 cores shared with two other agents
  (load average 4 to 13 during the runs). No GPU.
- One command per run:

  ```sh
  python3 engine/tools/shader-share-report.py --browser build/web --offline \
      [--query tier=full[&split_shade=2]] [--games a,b] [--game-timeout 900] --out DIR
  python3 engine/tools/shader-share-report.py --browser-logs DIR   # the report again
  ```

  It runs `engine/tools/play-smoke.cjs` (boot the room, play each game,
  back to the room, resume, back again) with two logs:
  `--pipelines` (every createXPipeline(Async) the page and its workers ask
  the browser for, with the module text hash, entry point and constants per
  stage, and for an async one the ms until the browser had it) and
  `--pipeline-log` (the engine's own log, `window.warp.pipeline_log(true)`,
  taken with `pipeline_log_take()` at every phase change; page only, not
  game workers). `--offline` answers requests to other hosts locally (this
  machine's network refuses Sentry and the fonts, which the smoke test would
  count as failures). It also keeps every WGSL module the page compiled
  (`--shaders`).
- A key is (kind, module text hash, entry, constants) per stage, as in the
  native reports. "Engine" columns count distinct keys in the engine's log;
  "browser" columns count what reached the browser: Warp's own memo
  (`vendor/wgpu/src/backend/webgpu.rs`) answers an equal pipeline on the same
  device without asking, so a shared pipeline usually never reaches the
  browser at all.
- Compile ms are from the ask to the resolved promise of
  createXPipelineAsync. The page asks for a game's pipelines all at once and
  SwiftShader compiles them in parallel, so the sum overlaps; the longest is
  close to the wall time. Plain createXPipeline (Rust games' extra
  pipelines) compiles at first use and has no time ("-"). SwiftShader on
  shared CPUs: times are indicative only, and frame times mean nothing here.

## What the browser actually ran

SwiftShader offers 16 sampled textures per shader stage. The full shade
needs more, so `frame.rs` (`max_sampled_textures_per_shader_stage <
shade_sampled_textures()`) chooses the compact shade for every renderer,
room and games, whatever the page asks for. In these runs:

- Default page: the room on the low tier (`forward_lit`, as on every GPU
  that is not NVIDIA or AMD), the games on the low tier as well; each
  renderer still builds the compact shade (`shade_compact`).
- `?tier=full`: the room's full lighting renderer, still compact.
- `?tier=full&split_shade=2`: identical engine keys to `?tier=full` in
  every phase (checked key by key). The split switch only splits the full
  shade, which never runs here. `split_shade=1` was not run for the same
  reason.

So none of the full-shade work on this branch (the stage functions, the
split kernels, sharing of `shade`, `shade_full_*`, `fog_inject` and the RSM
passes) is exercised by Chromium on this machine. What can be checked
cheaply: the compiled WGSL of the room's shade module (the game-free text)
and of the four game-specific shade modules (neon-siege, downhill-rush,
dead-miles, warp-theft-auto), each entry compiled by Chromium (Tint to
SPIR-V, layout `auto`, override defaults) in a separate page. Every compact
entry, `shade_voxels`, `shade_simple` and `shade_full_surface` compiled (the
latter 15 to 22 s each on SwiftShader). `shade`, `shade_full_light`,
`shade_full_light_terms` and `shade_full_terms` were refused for the limit
only (25 and 22 sampled textures in the compute stage, limit 16), before any
code generation. No WGSL was rejected. Chrome on a real GPU (HLSL on
Windows, MSL on a Mac) was not run; nor were the real constants of those
four entries.

## Smoke test

Green, every game on the shelf, in `play-smoke.cjs` (room, game, back,
resume, back again):

| Run | Games | Result |
| --- | --- | --- |
| default page | room and the 8 Luau games | all ok |
| `tier=full` | room and the 8 Luau games | all ok |
| `tier=full&split_shade=2` | room and the 8 Luau games | all ok |
| default page | spellstorm, growing-guns | all ok |
| default page | spaceracer | all ok |
| default page, `--game-timeout 900` | sideways | ok at load 4 (first try at load 12 red, see below) |

Sideways: the first run, at load average 12, drew its first frame after
379 s (378 s of it GPU, after the submit; more than the smoke test's default
300 s, so a first try failed with "no first frame within 300 s"), and
`resume-sideways` then failed ("did not come back within 240 s"). To see
whether this branch caused it, origin/main 98920fa4 was built the same way
(a worktree, same target folder) and run the same way at load average 3 to
4: first frame after 125 s, resume ok after 48 s. This branch again at load
4: first frame after 119 s, resume ok after 10 s. The release workflow, on a
runner of its own, had 29 s for main. The 379 s was this machine's load,
not the branch. (`play-release.py` already gives each game 600 s.)

Pictures: Warp Theft Auto, Dead Miles, Growing Guns, Space Racer and
Sideways are "picture not checked (software GPU too slow)"; the others have
20 to 340 colours. The "Sorry about that freeze" card is on most shots: the
page measures the SwiftShader pauses. Firefox was not run (Playwright's
Firefox is not installed here and `playwright install` is not allowed).

## Sharing, Luau games, `?tier=full` (compact shade everywhere)

| Phase | Engine keys | of them the room's | new to the session | Browser: new | New ones' compile ms (sum / longest) | Ready after Play ms | First frame ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| room | 43 | 43 | 43 | 43 | 322,020 / 23,638 | - | 33,418 |
| hello-warp | 39 | 39 | 0 | 0 | 0 | 9,212 | 10,300 |
| neon-siege | 39 | 38 | 1 | 1 | 23,690 / 23,690 | 30,720 | 12,580 |
| neon-trails | 39 | 39 | 0 | 0 | 0 | 9,743 | 19,822 |
| stack-together | 39 | 39 | 0 | 0 | 0 | 8,275 | 20,058 |
| downhill-rush | 39 | 38 | 1 | 1 | 29,320 / 29,320 | 33,853 | 20,988 |
| dead-miles | 42 | 38 | 4 | 4 | 86,140 / 33,285 | 48,544 | 18,980 |
| warp-theft-auto | 61 | 38 | 21 | 21 | 446,563 / 80,941 | 97,749 | 41,750 |
| relay-keepers | 39 | 39 | 0 | 0 | 0 | 40,412 | 9,873 |

New per game: neon-siege and downhill-rush only their own `shade_compact`
(their own `surface.wgsl`); dead-miles its `shade_compact` plus skinning and
the two hair passes; warp-theft-auto its `shade_compact`, the meadow (5),
skinning, FX (8), sky volume (4) and the soft FX composite. No game asked
the browser again for a key an earlier phase had made (the memo answered
all of them). The `split_shade=2` run has the same keys in every phase
(new ms there: neon-siege 25,448, downhill-rush 40,585, dead-miles 107,319,
warp-theft-auto 231,038 summed).

## Sharing, default page (low tier)

| Phase | Engine keys | of them the room's | new | New ones' compile ms (sum / longest) | First frame ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| room | 52 | 52 | 52 | 324,830 / 21,785 | 26,788 |
| hello-warp | 48 | 48 | 0 | 0 | 5,516 |
| neon-siege | 49 | 43 | 6 | 66,268 / 22,270 | 4,322 |
| neon-trails | 48 | 48 | 0 | 0 | 4,903 |
| stack-together | 48 | 48 | 0 | 0 | 4,639 |
| downhill-rush | 49 | 43 | 6 | 62,637 / 22,570 | 4,048 |
| dead-miles | 52 | 43 | 9 | 73,230 / 26,107 | 8,784 |
| warp-theft-auto | 61 | 38 | 21 | 166,192 / 51,549 | 54,224 |
| relay-keepers | 48 | 48 | 0 | 0 | 4,698 |

On the low tier a game with its own surface also makes its own forward
pipelines (`forward lit`, its depth and sky variants: 5), because the forward
fragment shader holds the game's surface. Games with the built-in surface
share the room's.

## Rust games (default page, each run after a fresh room)

| Game | Engine keys | of them the room's | new | First frame ms |
| --- | ---: | ---: | ---: | ---: |
| spellstorm | 61 | 34 | 27 | 28,885 |
| growing-guns | 54 | 31 | 6 (after spellstorm) | 33,867 |
| spaceracer | 56 | 32 | 24 | 79,294 (during a wasm build) |
| sideways, branch | 46 | 39 | 7 | 118,806 |
| sideways, origin/main | - | - | 15 (browser) | 125,453 |

- Sideways on this branch makes only the spatial cull passes it alone uses
  (`refit_leaves`, `refit_parents`, `spatial_select`, `spatial_dispatch`,
  `cull_spatial`, `sun_spatial_select`, `headlight_spatial_select`). On main it
  also made its own `cull`, `finalize`, `scatter`, `prepare_tree_phase` and
  `recover_tree_clusters` (`INSTANCE_COUNT`): those are the room's now.
  Its `shade_compact` is the room's key: the compact entry reads only the
  irradiance, field and foliage page constants, so the `vehicles` profile
  does not separate it.
- Spellstorm and Space Racer still make their own cull family: they run
  with `RASTER_SPLIT=0`, the room with 1. Spellstorm also its own forward
  pipelines and FX; Space Racer its raster, `shade_compact`, FX, clouds.
- Growing Guns: skinning, hair, particles and its own `shade_compact`.

## Where the browser disagrees with the native reports

- The native "browser profile" (full shade, split off) is not what Chromium
  ran here: on SwiftShader every renderer is compact, so the browser here is
  the native "compact profile", and on the default page the room and games
  are on the low tier as well. Whether Chrome on a real GPU (over 16 sampled
  textures per stage) shares `shade`, the unlit `shade` and the RSM and fog
  passes as the native browser profile predicts is still unmeasured.
- Fewer own pipelines than native compact. Native compact (profiles log,
  after): hello-warp, neon-trails, stack-together, relay-keepers own 6 with
  the room alone (5 or 0 after the earlier games); browser: 0. The native "own" was the cull family
  (`INSTANCE_COUNT`, now a run-time word on this branch) and `surface motion`
  (the room makes it here). neon-siege and downhill-rush: native 7 / 6,
  browser 1. dead-miles: native 9 to 10, browser 4 (9 on the low tier).
  warp-theft-auto: native 29 to 32, browser 21.
- The Luau game's renderer made ahead in the room (`warp::web::load`) did
  not move any work out of the game's phase in these runs: each game's
  pipelines were asked for after Play ("N pipelines compiling in parallel",
  then "renderer made ahead"), and with nothing new to compile the
  built-in-surface games were ready 6 to 10 s after Play.
- Cost of an own shade on SwiftShader: one `shade_compact` takes 22 to 30 s
  (warp-theft-auto 51 to 81 s), against 0.3 to 1.4 s on lavapipe natively.
  The ratio of shared to own matters more in the browser than natively.
- A page reload (`room-again`, Sideways run) asked the browser for the same
  52 keys again and they took as long as the first time (13.5 s against
  11.9 s): SwiftShader in Playwright shows no shader cache across a reload,
  so a reload measures nothing about Chrome's disk cache.

## Not run, not checked

- Chrome on a GPU, Firefox (not installed here), Safari.
- The full shade and its split in any browser (limit above).
- Pictures against main (the smoke test checks only that a picture has
  colours).
