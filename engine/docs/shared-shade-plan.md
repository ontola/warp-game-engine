# Shared shaders across games (plan)

Status: plan, 9 December 2026; steps 2 and 4 done, step 3 in part
(10 December 2026, see step 3). Goal (Joep): a game opened from the
Splitscreen Club room should compile almost nothing, because the big shade
kernels are the same for every game and already compiled by the room.

## Where we are

- One shading path for every game: visibility buffer, then the `shade`
  compute kernels (`shade.wgsl`, 4,500 lines; the chain of 26 files that
  `shaders.rs` joins is about 9,400 lines). Games add hooks only:
  `game_surface`, `game_glow`, `game_lighting`, a mask and a sprite hook.
- The game's `surface.wgsl` is pasted into that chain, and the `FEATURE_*`
  override constants are derived per scene (`shade_features.rs`). So every
  game has its own shade module text and its own constants, and every
  pipeline made from it (shade, rsm, fog_inject, classify, terrain, voxels)
  is a cache miss in the browser: 4 to 6 s cold per game per browser
  (`browser.md`), and the shade pipelines are most of the loading bar.
- The split into surface, terms and light kernels exists
  (`KERN_SPLIT_FULL_SHADE`, `shade-split-plan.md`) but is off in the
  browser and off for scenes with cars, terrain, grass, tracks or meadow.
  Firefox uses the compact shade, whose split (`KERN_SPLIT_SHADE`) is opt-in.
- Game surfaces repeat each other: 6 files, about 2,900 lines, own hash and
  noise in each (`pm_`, `dm_`, `ss_`, `sr_`, `dr_` prefixes).

## Target

| Kernel | Source | Compiled |
| --- | --- | --- |
| light, terms, rsm, fog, classify | engine only, no game text | once per browser, by the room |
| engine surfaces (plain, terrain, cars, foliage) | engine only, a few fixed feature profiles | once per profile |
| game surface | the game's `game_surface` plus the shared library | per game, small |

A game that defines `game_glow` or `game_lighting` changes the light stage,
so it keeps a light kernel of its own. That is the price of those hooks and
the loading report must show it.

## Steps

1. **Measure.** A pipeline log (label, entry point, hash of module text,
   hash of constants, compile ms) and a report over all games: which
   pipelines two games share, and what a game costs after the room. This is
   the number every later step is judged by.
2. **Game-free module.** Build a second shade module from the chain with the
   built-in (empty) game surface and use it for every pipeline whose entry
   point cannot reach `game_surface`, `game_glow` or a custom
   `game_lighting`. A test proves reachability from the WGSL call graph.
   Pictures must not change.
   *Done 9 December 2026* (`shaders::GameFree`, tests in
   `shaders.rs` `game_free`). Game-free for every game: classify,
   `bake_sky_visibility`, `fog_inject`, `rsm_gather`/`rsm_filter*`,
   `terrain_coarse`, `shade_compact_ambient`, and the far grass, voxel
   forest and grass selection modules. Only without a custom `game_glow`
   and styled light: `shade_compact_light`, `shade_compact_lamps`. Only
   without styled light: `shade_voxels`. Not game-free: `shade`,
   `shade_simple`, `shade_compact`, `shade_compact_surface` and
   `shade_full_surface`. Glass and meadow still build from the game's
   chain. (The full split's light and terms kernels and the near grass
   followed in step 3.) Headless lavapipe frames (`warp script`, 640x360,
   ticks 60 and 120) of hello-warp, neon-siege, downhill-rush, dead-miles
   and painted-meadow, and of neon-siege/downhill-rush on the single
   kernel and the compact paths (split 0, 1, 2), are identical before and
   after (max difference 0). A game with a custom surface parses the
   game-free text once per process for the call graph (about 60 ms native).
3. **Split everywhere.** The surface/terms/light split as the default in
   the browser (full and compact), then for scenes with cars, terrain,
   grass, tracks and meadow (their extra surface values need room in the
   surface target). After this the light kernel is game-free for every game
   without glow or styled light.
   *Light half done 9 December 2026:* the full shade is three stage
   functions in `shade.wgsl`: `full_pixel` (triangle and point, every
   kernel), `full_material` (the material, the only stage that calls
   `game_surface`) and `full_light` (lighting, glow, fog). `shade` calls
   all three; `shade_full_surface` the first two and stores;
   `shade_full_light`, `shade_full_light_terms` and `shade_full_terms`
   load the stored surface and call `full_light`. So those three are made
   from the game-free module for every game without a custom `game_glow`
   or styled light (terms shares the light stage's body, so it has the
   same condition), and `shade_full_surface` for every game without a
   custom surface or styled light. The near grass (`grass_fs`,
   `grass_motion_fs`) is built from the game-free chain with the game's
   style lighting (test `near_grass_reaches_only_lighting`), so it is
   shared by every game without styled lighting. Pictures unchanged
   (lavapipe, see `shade-split-plan.md`). Open: the split is still off in
   the browser (`split_full_shade_mode` 0 on wasm), where the unsplit
   `shade` reaches every hook; and off for cars, terrain, grass, tracks
   and meadow. `reload_shaders` does not rebuild the split pipelines (a
   shader edit reaches them only with a new renderer).
   *Frames without local lights, 10 December 2026* (`KERN_SPLIT_UNLIT`,
   default on in a browser, off natively until the GPU A/B in
   `shade-split-plan.md`): where the split runs, frames without spot or
   local lights run it too, with `shade_full_terms` and the light kernel
   made with `FEATURE_LOCAL_LIGHTS` and `FEATURE_CLUSTERED_LIGHTS` off
   (from the game-free module where the game qualifies, so shared like the
   lit ones; `shade_full_surface` reads neither and serves both). The
   unsplit `shade` and its twin without local lights are then not made:
   no frame path runs them (diagnostics have their own pipeline,
   reflection probe captures run the split), so `shade` is made only if
   something asks. A game with its own surface and no lights now owns
   `shade_full_surface` and nothing else from the shade module; see
   `log/2026-12-10-split-shade-sharing.md`. `reload_shaders` rebuilds the
   split kernels now (with the switch on or off). The browser splits by
   default since 10 December 2026 (`log/2026-12-10-split-shade-in-chrome.md`).
   *Cars, terrain, grass, tracks and meadow, 22 December 2026*
   (`KERN_SPLIT_CLASSES`, on in a browser): those scenes split as well. The
   terrain's surface is a kernel of its own (`shade_full_terrain_surface`),
   the terms and light kernels take all pixels. What a car part and terrain
   store on top (coat, glint; field sun, grass cover, tree shadow) fits in
   words their pixels leave unused. The kernels also hold only their own
   stage now: the terms kernel no light, the light kernel after it no sun shadow
   maps and no contact code, the surface kernels no sky (test
   `the_split_kernels_hold_their_own_stage`).
4. **Feature profiles.** Replace the exact per-scene `FEATURE_*` sets on the
   shared kernels with a few fixed profiles (plain, outdoor, vehicles, all),
   so two games with slightly different scenes still share pipelines. The
   room warms the profiles the shelf's games need.
   *Done 10 December 2026* (`KERN_SHADE_PROFILES`, `shade_features.rs`
   `PROFILES`; measurements in
   `log/2026-12-10-shader-feature-profiles.md`). Every shade-module
   pipeline now gets only the override constants its entry point can read
   (naga's compaction to that entry, `shaders::GameFree::constants`), so
   classify, the sky transmittance bake and the RSM filters take no feature
   constant at all, and fog injection only the irradiance and clustered
   light ones. One profile, from the room's and the games' logs: `base`
   (foliage, irradiance volume, skin and hair: the room and all eight Luau
   games). A scene with cars, tyre tracks, terrain or grass keeps its exact
   features: a `vehicles` profile holding everything had only Sideways in
   it, shared nothing, and cost Sideways about 40 s of first frame in
   Chromium on the Mancave (10 December 2026). Only
   features the shader reaches through a material flag (or the irradiance
   volume) are rounded; resource-bound ones (grass shade, world terrain,
   foliage pages, meadow, field regions and roads), `procedural` (it also
   lights molten debris by an instance flag) and `FEATURE_CLUSTERED_LIGHTS`
   stay exact. On by default in a browser and with the compact shade, off
   for the native full shade. The room's own shade text was not the
   game-free text (the built-in surface without the `warp_` library); it is
   now, so the room's `shade` is the one built-in-surface games make.
   Pictures unchanged (lavapipe, max difference 0).
5. **Small game surface kernel.** The game's surface kernel is made from a
   short module (surface inputs, the library, the game's file), not the
   whole chain.
   *22 December 2026* (`KERN_SPLIT_GAME_SURFACE`, on in a browser): the
   surface kernel is the game-free one, the same pipeline as the room's, and
   `shade_full_game_surface` writes the pixels of the game's own materials
   over it. That kernel comes from the whole chain but calls only what it
   needs (`surface_pixel`, `game_material`): a first version that switched the
   engine's materials off by constants still took 6.5 to 8.6 s in Chrome on
   an RTX 5070 Ti, because the compiler goes through everything a kernel
   can call. The test `the_game_surface_kernel_is_small` guards it. Only where
   the full shade is split; `shade_compact_surface` is still one per game.
6. **Shared WGSL library.** Noise, fbm, cells and common materials (brick,
   asphalt, concrete, wood, plaster) in one engine file every game surface
   can call, on all three tiers. Games move to it only where the picture
   stays the same.
7. **Contract and CI.** A surface returns material only (no light of its
   own); CI compiles every game's surface on all three tiers and prints the
   sharing report, failing when a game stops sharing the light kernel.

Steps 1, 2 and 6 do not depend on each other and go first. 3 to 5 follow in
order, each judged by the report from 1.

## Rules for every step

- No picture changes unless the step says so: compare headless frames
  before and after (lavapipe is fine for equality, not for timing).
- WebGPU limits hold: 8 storage buffers and 4 storage textures per stage.
- Timings that decide a default are measured on a real GPU (M5 Pro,
  Mancave) or in a real browser, not on lavapipe or SwiftShader.

## Targets (Joep, 9 December 2026)

- **It must work in Splitscreen Club.** A step is done when the browser
  build shows it: `play-smoke.cjs` green for the room and every game on the
  shelf, and the sharing report taken in the browser
  (`window.warp.pipeline_log`), not only native.
- **Both ends of the hardware range.** High-end GPUs run the full shade
  (smaller kernels there also fix the register spill of
  `shade-split-plan.md`). Quest 2 runs the low tier (`forward.rs`) at high
  frame rate: one small fragment shader per game, so there the rule is that
  nothing in this plan adds work per pixel or per frame to the low tier, the
  library and every game surface compile on it, and its per-game compile is
  measured in the report (`--profile forward`) like the others.

## Baseline (9 December 2026)

`engine/docs/log/2026-12-09-shader-sharing-baseline.md`: no game shares a
shade-module pipeline with the room, and that module is 90 to 97 % of a
Luau game's own create time. Module text is half the cause; the per-scene
constants keep even games with the room's exact text apart (the room has
`FEATURE_FOLIAGE` and `FEATURE_IRRADIANCE`, no game does). Also found:
every game without local lights compiles a second full shade ("shade
without local lights"). `INSTANCE_COUNT` as an override constant made
cull and four more pipelines unique per game; it is a run-time word now
and every game without a game mask shares them. On the low tier
(`--profile forward`) most of a game's own compile is the visibility
buffer's shade pipelines, which the forward frame never runs (log, "Low
tier").
Status 10 December: a low-tier renderer makes none of the visibility
buffer's pipelines, its sky and depth prepass come from a game-free module,
and its pipelines are made for its one output format; its own compile per
game is the game surface's two `forward lit` pipelines
(`log/2026-12-10-low-tier-pipelines.md`).
