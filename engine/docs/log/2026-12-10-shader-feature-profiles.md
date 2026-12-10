# Shade feature profiles and per-entry constants, 10 December

Step 4 (Feature profiles) of the [shared shade plan](../shared-shade-plan.md),
measured with the same report as the
[baseline](2026-12-09-shader-sharing-baseline.md): which pipelines does each
game share with the Splitscreen Club room, and with the games opened before
it, once the shade constants no longer follow each scene exactly?

## What changed

- **Per-entry constants.** Every pipeline made from the shade module gets
  only the override constants its entry point can read. The set is what naga
  keeps when it compacts the module to that one entry point (the same
  compaction `process_overrides` runs before a backend writes it): overrides
  read in the call graph, in other overrides' initialisers, in array sizes
  and in workgroup sizes. Leaving the others out (WebGPU then uses their
  defaults) cannot change the kernel. The table comes from the game-free
  text, which is the same for every game, so it is parsed once per process
  (about 120 ms natively: parse, validate, one compaction per entry). A game
  with its own surface still passes the whole list to the kernels made from
  its own text (they are unique to it anyway).
  What the entries read (feature constants only):

  | Entry | Feature constants it reads |
  | --- | --- |
  | `classify`, `bake_sky_visibility`, `rsm_filter1/2/4`, `shade_compact_lamps` | none |
  | `rsm_gather` | clustered lights |
  | `fog_inject` | irradiance, clustered lights, world terrain, foliage pages |
  | `shade_compact_ambient`, `shade_compact_light` | irradiance |
  | `terrain_coarse` | field regions, field roads |
  | `shade_voxels` | world terrain, foliage pages |
  | `shade_compact`, `shade_compact_surface`, `shade_simple` | irradiance, field regions/roads, foliage pages |
  | `shade`, `shade_full_*` | all 16 |

  So the compact path reads only one of the material features (irradiance).
- **Profiles** (`KERN_SHADE_PROFILES`, `shade_features.rs` `PROFILES`): the
  scene's features are rounded up to the smallest of two fixed profiles.
  The data decided the list. The feature constants of the shade pipelines
  in the baseline logs (browser profile) were:

  | Scene | Features |
  | --- | --- |
  | room | foliage, irradiance |
  | hello-warp, neon-siege, neon-trails, stack-together, downhill-rush, relay-keepers | none |
  | dead-miles | foliage, skin and hair |
  | warp-theft-auto | foliage, irradiance, skin and hair (and clustered lights) |

  and, from the baseline's notes on the Rust games (not rerun here): cars,
  tracks and terrain for Sideways, skin and hair plus procedural rock for
  Growing Guns, clustered lights for Spellstorm. So `base` = foliage,
  irradiance volume, skin and hair: the room and all eight Luau games land
  there. `vehicles` = every roundable feature (plus cars, tyre tracks,
  terrain, grass): the driving and terrain games. A separate `plain`
  profile would have kept six Luau games apart from the room, which is the
  thing this step is for.
- Rounded are only features the shader reaches through a material flag of
  that feature, or through the irradiance volume (its lookups return at once
  without one): foliage, irradiance, skin and hair, cars, tracks, terrain,
  grass. Exact as before: grass shade, world terrain, foliage pages and
  meadow (resources made for the scene), field regions and roads (terrain
  style blocks), surface low detail (quality), procedural (it also lights
  molten debris by the instance flag 128 that no material announces, so a
  scene without ROCK or LAVA materials but with such instances would change),
  and `FEATURE_CLUSTERED_LIGHTS` (light lists and the RSM). Passes are still
  chosen from the scene's exact features (split shade, shade classes, coarse
  terrain, close sun clipmap); only the constants are rounded.
- Default: on in a browser (wasm32) and with the compact shade; off for the
  native full shade, which wants the leanest kernel (register pressure,
  `shade-split-plan.md`) and has a disk pipeline cache. `=1`/`=0` forces it.
- **The room's shade text.** The room never calls `set_game_surface`, and
  `shaders::source("game_surface.wgsl")` then returned the built-in surface
  without the `warp_` library in front, while every game (the `warp` runtime
  installs a surface) and the game-free text have it. So the room's `shade`
  module (hash 11efaac2) was its own and no game could ever share the room's
  `shade` pipeline, whatever the constants. It now gets the library like
  everyone else: the room's shade text is the game-free text (cf89355a).
- `reload_shaders` rebuilt shade, classify, rsm and fog with a list of its
  own that lacked `FEATURE_CLUSTERED_LIGHTS` (default false), `SHADE_PROBE`,
  `LIGHT_TILES` and the other switches: a reload in a game with clustered
  lights dropped their shading. It now reuses the renderer's own list.
- `KERN_SHADE_FEATURES=+cars,+terrain,...` (new): forces features into the
  constants only, to check that each is image neutral.

## Method

- Build: branch `shared-shade/profiles` on top of ec5182f (the base), release
  builds of `warp` and `game-room`. Cloud container, 4 shared cores, no GPU,
  lavapipe (Mesa 25.2.8), two other agents building on the same cores.
- Report: `python3 engine/tools/shader-share-report.py --profile browser|compact
  [--shade-profiles on] --target DIR --out DIR`, then `--compare BEFORE AFTER`.
  Before: the base binaries with their defaults. After: this branch with
  `--shade-profiles on` (in a browser that is the default; natively the
  compact shade has it on by default too, the full shade off). Rust games
  were not rebuilt (four shared cores); the report's `--rust` still works.
- New columns: "Shared with earlier" counts a pipeline as shared when the room
  or any game earlier in the list made the same key (room, hello-warp,
  neon-siege, neon-trails, stack-together, downhill-rush, dead-miles,
  warp-theft-auto, relay-keepers): a browser's shader cache persists, so the
  second game a player opens counts too.
- Create ms are lavapipe CPU compile times under load: relative only. The
  sharing counts (hash equality) are exact.

## Result, browser profile (before > after)

| Game | Shared with room | Own | Own create ms | Shared with earlier | Own after earlier | Its ms |
| --- | --- | --- | --- | --- | --- | --- |
| room | 45 of 45 | 0 | 0 | 45 | 0 | 0 |
| hello-warp | 31 > 35 of 42 | 11 > 7 | 35,558 > 25,625 | 31 > 35 | 11 > 7 | 35,558 > 25,625 |
| neon-siege | 31 > 34 of 42 | 11 > 8 | 36,213 > 30,665 | 35 > 35 | 7 > 7 | 35,785 > 30,636 |
| neon-trails | 31 > 35 of 41 | 10 > 6 | 6,473 > 354 | 36 > 36 | 5 > 5 | 681 > 327 |
| stack-together | 31 > 35 of 41 | 10 > 6 | 5,700 > 514 | 36 > 36 | 5 > 5 | 635 > 487 |
| downhill-rush | 31 > 34 of 42 | 11 > 8 | 34,090 > 34,186 | 35 > 35 | 7 > 7 | 33,725 > 34,152 |
| dead-miles | 31 > 34 of 44 | 13 > 10 | 8,004 > 10,640 | 32 > 35 | 12 > 9 | 7,971 > 10,613 |
| warp-theft-auto | 31 > 33 of 74 | 43 > 41 | 117,255 > 56,984 | 34 > 36 | 40 > 38 | 117,153 > 56,915 |
| relay-keepers | 31 > 35 of 42 | 11 > 7 | 29,614 > 23,183 | 42 > 42 | 0 > 0 | 0 > 0 |

## Result, compact profile (before > after)

| Game | Shared with room | Own | Own create ms | Shared with earlier | Own after earlier | Its ms |
| --- | --- | --- | --- | --- | --- | --- |
| room | 44 of 44 | 0 | 0 | 44 | 0 | 0 |
| hello-warp | 31 > 34 of 40 | 9 > 6 | 1,838 > 419 | 31 > 34 | 9 > 6 | 1,838 > 419 |
| neon-siege | 31 > 33 of 40 | 9 > 7 | 1,821 > 1,422 | 34 > 34 | 6 > 6 | 1,672 > 1,384 |
| neon-trails | 31 > 34 of 40 | 9 > 6 | 2,879 > 359 | 35 > 35 | 5 > 5 | 612 > 332 |
| stack-together | 31 > 34 of 40 | 9 > 6 | 1,719 > 416 | 35 > 35 | 5 > 5 | 423 > 390 |
| downhill-rush | 31 > 33 of 40 | 9 > 7 | 2,926 > 1,356 | 34 > 34 | 6 > 6 | 2,738 > 1,331 |
| dead-miles | 31 > 33 of 43 | 12 > 10 | 3,489 > 4,352 | 32 > 34 | 11 > 9 | 3,457 > 4,321 |
| warp-theft-auto | 31 > 33 of 65 | 34 > 32 | 8,778 > 9,443 | 34 > 36 | 31 > 29 | 8,705 > 9,380 |
| relay-keepers | 31 > 34 of 40 | 9 > 6 | 2,028 > 342 | 40 > 40 | 0 > 0 | 0 > 0 |

## What is shared now, and what is not

- **Shared by every game and the room** (same key in all nine logs):
  classify (`shade sky tiles`), `bake sky transmittance` and, except
  warp-theft-auto (clustered lights), `fog_inject`; with them the 31 generic
  passes of the baseline. The RSM gather and filters take no or one constant
  (clustered lights), so they now have one key in every game that has them.
- **`shade` itself** is shared with the room by every game whose module text
  is the room's: hello-warp, neon-trails, stack-together and relay-keepers
  in the browser profile (`shade`, 25 constants, the same key), and their
  `shade_compact` in the compact profile. That is the 5 to 7 s (browser) and
  1.4 to 2.5 s (compact) of lavapipe time those games lose. Before, the
  room's text and its foliage and irradiance kept all of them apart.
- **Still unique, and why:**
  - `shade` of neon-siege, downhill-rush, dead-miles and warp-theft-auto:
    their own `surface.wgsl` makes their own module text (steps 3 and 5).
    The same is why these games' numbers barely move or rise: lavapipe
    compile time of their own shade varies by run and by load, and dead-miles
    now compiles irradiance code into its own shade (a bigger kernel, the
    price of the profile for a game whose kernel is unique anyway).
  - `shade` from "shade without local lights" (browser and native full shade,
    not compact): every game without local lights makes it, and the room has
    lights so it never does. With profiles its key is canonical, the profile's
    constants with `FEATURE_LOCAL_LIGHTS=0`: hello-warp and relay-keepers
    have the same key, so the second of them compiles nothing (relay-keepers
    "own after earlier" is 0). It is a whole second compile of `shade`: 25 to
    28 s of lavapipe time on its worker thread, the largest single item a
    built-in-surface game still makes. What it buys at run time is fewer
    registers: about 0.5 ms of shading at 2296x1440 on an M5 Pro
    (`frame.rs`, `shade_unlit`). Dropping it would cost that 0.5 ms per
    frame in every game without lights; keeping it costs one compile per
    profile, which the room can warm (below). Not removed.
  - `cull`, `recover_tree_clusters`, `finalize`, `scatter`,
    `prepare_tree_phase`: `INSTANCE_COUNT` (being removed in another branch).
  - `surface motion`: the room never draws moving surfaces in this shot.
  - warp-theft-auto: clustered lights (`fog_inject`, the RSM), its own glass
    module text, meadow, sky volume, FX and hair pipelines the room never
    makes.

## What the room would have to warm

For a first game with the built-in surface to compile nothing big after
the room, the room would make, in the background:

- in Chrome (full shade, browser profile): the `base` profile's "shade
  without local lights" (`shade` with `FEATURE_LOCAL_LIGHTS=0`,
  `FEATURE_CLUSTERED_LIGHTS=0`); its own `shade` already is the games'. For a
  driving game the `vehicles` profile's `shade` and unlit `shade` as well
  (Sideways also makes `shade terrain` and `terrain coarse`, from exact
  terrain features).
- in Firefox (compact): nothing big; what is left is the cull family
  (`INSTANCE_COUNT`, other branch) and `surface motion`, about 0.4 s of
  lavapipe time.
- Games with their own `surface.wgsl` still compile their own `shade`
  whatever the room warms, until steps 3 and 5 give the light kernel a
  game-free body and the surface a small module.

## Pictures

Headless lavapipe frames, `KERN_SHADE_PROFILES=1` on this branch against the
base commit's binaries, on the default path, `KERN_SPLIT_FULL_SHADE=0` and
`KERN_COMPACT_SHADE=1`:

- hello-warp, neon-siege, dead-miles (`warp script`, 640x360, ticks 60 and
  120): identical on all three paths (max difference 0). hello-warp gets
  foliage, irradiance and skin compiled in, dead-miles irradiance.
- Game Room (`game-room live-shot --ticks 120`, 1280x720): with its three
  bots the room is not deterministic between two runs of the same binary
  (the bots stand elsewhere: up to 228 levels over 190,000 pixels between
  two base runs), so the comparison uses `--bots 0`. Compact: identical in
  every run, before and after. `KERN_SPLIT_FULL_SHADE=0`: the base binary
  and this branch each produce one of two images in repeated runs (up to 5
  levels over 69 pixels apart); one run of each matched the other exactly
  (max difference 0). Default path, four runs each: the base runs differ
  from each other by up to 4 levels (b0a against b0b), and so do the branch's;
  one base run and two branch runs are identical (max difference 0). The
  differences are run-to-run noise that the base binary has by itself, not
  the change.
- Image neutrality of each feature on its own, constants only
  (`KERN_SHADE_FEATURES=+NAME`, hello-warp, `KERN_SPLIT_FULL_SHADE=0`): cars,
  tracks, terrain, grass, procedural, grass shade, world terrain, foliage
  pages, meadow, field regions, field roads, foliage, irradiance and skin
  and hair each leave both frames identical (max difference 0).
- `KERN_SHADE_FEATURES=all` (base binary) does change hello-warp's frames
  (108 levels, about 5,300 pixels: shadow edges and a sphere's surface). That
  switch also switches passes from the features (skin and hair turn on the
  close sun clipmap, terrain the shade classes and coarse terrain), so it is
  not the constants-only check its documentation suggests; the per-feature
  check above is.
