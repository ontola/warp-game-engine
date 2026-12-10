# Shader sharing baseline: what each game compiles on top of the room, 9 December

Step 1 (Measure) of the [shared shade plan](../shared-shade-plan.md): before
changing how the shade module is built, which GPU pipelines do the games
share with the Splitscreen Club room today, and what does each game make on
top of it?

## Method

- Build: branch `shared-shade/measure`, commit e411a72 (pipeline log) and
  f115986 (report tool; the analysis as in a0b4d13), on top of 8aa4103.
  Release builds.
- Machine: cloud container, 4 shared cores (Intel Xeon 2.3 GHz), no GPU.
  Vulkan through lavapipe (Mesa 25.2.8, `KERN_ADAPTER=software`). Two other
  agents built the same workspace on the same cores during the runs.
- Log: `KERN_PIPELINE_LOG=<file>` (now in
  [renderer switches](../renderer-switches.md)). A hook in vendored wgpu's
  `Device` writes one JSON line per shader module and pipeline from every
  crate: label, entry point, FNV-1a hash of the module's WGSL text, the
  override constants sorted by name and hashed, and the CPU ms of the create
  call. Each distinct module's WGSL goes to `<file>.modules/HASH.wgsl`.
- Report: `python3 engine/tools/shader-share-report.py --profile browser --rust`.
  It runs the room (`game-room live-shot --ticks 120`), every Luau game
  (`warp script` with 120 ticks, then one 640x360 frame) and the Rust games'
  shots (`sideways shot --frames 120`, `growing-guns shot --views 2
  --seconds 2`, `spellstorm shot`, `spaceracer --shot`), each in its own
  process with a cold cache (`KERN_PIPELINE_CACHE=0`,
  `MESA_SHADER_CACHE_DISABLE=true`). A game's pipeline is "shared" when the
  room made one with the same key: (kind, module text hash, entry point,
  constants hash) per stage. That is what Warp's browser memo
  (`vendor/wgpu/src/backend/webgpu.rs`) and a browser's shader cache can reuse
  at best; layouts are left out of the key (they are engine-built and equal
  across these games).
- Profiles: `browser` sets `KERN_WEBGPU_LIMITS=browser` and
  `KERN_SPLIT_FULL_SHADE=0`, the way Chrome makes renderers once the room's
  full lighting is in. `compact` adds `KERN_COMPACT_SHADE=1` (Firefox for
  games, and the room's first renderer in every browser). `native` is the
  native default (split shade with terms). Rust games were run in the browser
  profile only.

## Baseline (browser profile)

Pipelines are distinct keys (a pipeline made twice counts once). "Own ms" is
the summed CPU create time of the game's own pipelines on lavapipe.

| Game | Pipelines | Shared with room | Own | Own create ms | Of which shade module | Modules |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| room | 45 | 45 | 0 | 0 (7,640 all) | - | 24 |
| hello-warp | 42 | 31 | 11 | 17,981 | 17,481 | 22 |
| neon-siege | 42 | 31 | 11 | 17,589 | 17,249 | 22 |
| neon-trails | 41 | 31 | 10 | 3,985 | 3,639 | 22 |
| stack-together | 41 | 31 | 10 | 3,173 | 2,846 | 22 |
| downhill-rush | 42 | 31 | 11 | 19,026 | 18,621 | 22 |
| dead-miles | 44 | 31 | 13 | 7,795 | 7,219 | 24 |
| warp-theft-auto | 74 | 31 | 43 | 54,060 | 48,802 | 33 |
| relay-keepers | 42 | 31 | 11 | 17,115 | 16,768 | 22 |
| sideways | 54 | 30 | 24 | 11,504 | 8,226 | 24 |
| growing-guns | 64 | 33 | 31 | 4,650 | 3,837 | 32 |
| spellstorm | 63 | 29 | 34 | 11,356 | 7,004 | 31 |
| spaceracer | 55 | 28 | 27 | 6,139 | 5,140 | 29 |

Other profiles, Luau games (own pipelines / own create ms):

| Game | compact | native |
| --- | --- | --- |
| room (all ms) | 44 pipelines, 3,531 ms | 48 pipelines, 16,394 ms |
| hello-warp | 9 / 1,855 | 14 / 24,873 |
| neon-siege | 9 / 1,852 | 14 / 23,840 |
| neon-trails | 9 / 1,933 | 13 / 11,322 |
| stack-together | 9 / 1,948 | 13 / 10,994 |
| downhill-rush | 9 / 1,787 | 14 / 24,162 |
| dead-miles | 12 / 3,873 | 16 / 15,438 |
| warp-theft-auto | 34 / 5,668 | 46 / 57,123 |
| relay-keepers | 9 / 1,836 | 14 / 24,433 |

In every profile and every game, not one pipeline made from the shade
module is shared with the room. The shade module is 90 to 97 % of a Luau
game's own create time in the browser profile.

## What is shared today

The 31 pipelines every Luau game shares with the room are the engine's
generic passes, whose module text and constants do not depend on the scene:
bloom (3), tonemap, TAA, SSSR (3), auto exposure (2), reflection mips (2),
reflection probes (2), depth pyramid (2), tree pixel visibility history,
froxel fog integrate, plant wind, canopy mass fill/giant crown/density (3),
exhaust and wheel particles, live presentation, HUD geometry, glyphon, and
the four raster pipelines. Together they are 150 to 190 ms of the create
time on lavapipe: cheap. The only expensive shared pipelines are the two
`transparent car surfaces` pipelines for growing-guns and sideways (2.3 to
2.9 s): their module is the shade text with the built-in surface plus
transparency.wgsl, and they take no override constants, so equal text is
enough. That is the effect step 2 wants for the shade kernels.

## Game-specific pipelines and why

Shade module (`shade_mod` in frame.rs and the shade-without-local-lights copy):

| Pipeline | Why it misses the room |
| --- | --- |
| `shade` (entry `shade`, `shade_compact` in compact) | Constants always differ: the room's scene has foliage and an irradiance volume (`FEATURE_FOLIAGE=1`, `FEATURE_IRRADIANCE=1`), no Luau game does. Plus `FEATURE_SKIN_HAIR` (dead-miles, growing-guns, warp-theft-auto), `FEATURE_CLUSTERED_LIGHTS` (spellstorm, warp-theft-auto), `FEATURE_CARS`/`FEATURE_TRACKS`/`SHADE_CLASS`/`TERRAIN_COARSE` (sideways), `FEATURE_PROCEDURAL` (growing-guns). Module text also differs for every game with its own `surface.wgsl` (dead-miles, downhill-rush, neon-siege, warp-theft-auto, spaceracer, spellstorm). hello-warp, neon-trails, stack-together, relay-keepers, growing-guns and sideways have the room's exact shade module text (the built-in surface): only constants keep them apart. |
| `shade` from "shade without local lights" | Every game without local lights makes this second full shade (FEATURE_LOCAL_LIGHTS=0, FEATURE_CLUSTERED_LIGHTS=0) on a thread natively, in the frame in a browser. The room has lights, so it never makes it. It is the biggest single item: 13 to 15 s of lavapipe time for hello-warp, neon-siege, downhill-rush and relay-keepers, 42 s for warp-theft-auto. Not made with the compact shade. |
| `fog_inject`, `shade sky tiles` (classify), `bake sky transmittance` | Same constants as `shade` (the whole `shade_constants` list goes to every entry), so they miss with it, although none of them can reach a game surface. |
| `shade terrain`, `terrain coarse` | Sideways only (terrain scene); the room never makes them. |
| `rsm_gather`, `rsm_filter1/2/4` | Spellstorm and warp-theft-auto only (clustered lights with a reflective shadow map). |
| `transparent car surfaces` | Its module is the shade text plus transparency.wgsl: module text differs for spellstorm and warp-theft-auto. Shared by growing-guns and sideways (built-in surface, no constants). |

Outside the shade module:

| Pipeline | Why |
| --- | --- |
| `cull`, `recover_tree_clusters`, `finalize`, `scatter`, `prepare_tree_phase` | Constants differ in `INSTANCE_COUNT` only (room 1587, games 1024 to 104,795; spaceracer also `RASTER_SPLIT=0`). Same module text. cull and recover_tree_clusters are about 200 ms each on lavapipe, per game. |
| `surface motion` | Every game; the room never draws moving surfaces in this shot. |
| `raster`, `raster depth` | Module text differs for spaceracer and spellstorm (their game mask is in the raster module); constants differ for growing-guns. |
| `sprites`, `fx_*`, `warp humans`, crowd, debris, gpu particles, sky volume, meadow, hair, skinning, spatial cull | Features the room does not use: the room never makes them. Small except `meadow source pipeline` (sideways, warp-theft-auto: 2.5 s each on lavapipe). |

## Would a driver cache already match entries that cannot reach game code?

Natively, wgpu-hal (Vulkan) runs `process_overrides` for the pipeline's
entry point, which compacts the module to what that entry reaches, and
writes SPIR-V for that entry alone. With the room's constants on every
module, the SPIR-V (naga 30 `spv::write_vec`, hashed) of `classify`,
`fog_inject`, `bake_sky_visibility` and `rsm_gather` is:

- equal to the room's for the built-in-surface games and for downhill-rush,
  although downhill-rush's module text differs;
- different for neon-siege, dead-miles, warp-theft-auto and spellstorm, and
  for spaceracer except `classify`. For neon-siege the cause is named
  module-scope `const`s in its surface.wgsl (`BD_NEAR_CELL` and so on):
  naga's compaction keeps them, so they are emitted into every entry point's
  SPIR-V even when nothing reads them. Moving the game text to the end of
  the module does not change that. (The other games were not taken apart.)

So a driver or `VkPipelineCache` keyed by SPIR-V would already match those
entries for some games, if the constants were equal, which they never are
today. A game's top-level `const`s are enough to break it. In a browser the
question is Dawn's (Tint) and Firefox's (naga) caches; Warp's own memo in
vendored wgpu keys shader modules on the full WGSL text, so there only equal
text gives the same module object, and pipelines then still need equal
constants. Step 2's game-free module sidesteps all of this.

## Caveats

- Create ms are lavapipe CPU compile times with two other builds on the same
  four cores: indicative of relative size only, not of GPU or browser compile
  times. A browser compiles in its GPU process, mostly after the create call
  returns. The sharing counts (hash equality) are exact.
- One headless frame after 120 ticks (the Rust shots: their own default
  length). Pipelines made later (a later level, a menu that leads to the
  race, a renderer made when the round starts) are not in this table.
  Spaceracer's and spellstorm's shots may not be their full race scene.
- The browser profile is an approximation: the browser room first draws with
  the compact shade and swaps in the full one later; game hooks, prewarm
  (`pipelines_only`) and lazy pipelines (Firefox) are browser-only. No wasm
  build was made here (no wasm32 target in the container and four shared
  cores), so no browser number. The browser exposes the same log through
  `window.warp.pipeline_log(true)` / `pipeline_log_take()` (app::web), not yet
  exercised.
- Layout equality is not part of the key; equal constants and text with a
  different layout would still be a second pipeline.

## Low tier

Added 10 December 2026: what Quest 2 and phones compile per game.
`shader-share-report.py --profile forward --rust` runs every game (and the
room) with `KERN_FORWARD=1` plus the Android host's phone defaults
(`KERN_COMPACT_SHADE=1`, `KERN_SPLIT_SHADE=1`, `KERN_RSM=0`,
`KERN_PHONE_GI=1`, `app/src/android.rs`) and the browser's limits, so a
scene the low tier cannot draw falls back to the medium tier those defaults
make. The report reads each run's `graphics tier:` line (and `low tier off:`
when the game surface does not compile there). Build: dab7b37 (instance
count already out of the cull key), same machine and caveats as above
(lavapipe, other builds on the cores).

Pipelines and create ms (lavapipe) of each game's own pipelines, split into
the low tier's own modules (`forward lit`, `minimal forward`, `forward
bloom`), the visibility buffer's shade module (shade, shade surface, shade
light, sky tiles, bake sky transmittance; game-free or not) and the rest:

| Game | Pipelines | Shared with room | Own / ms | Low tier own / ms | Shade module own / ms | Other own / ms | Tier |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| room | 53 | 53 | 0 | 0 | 0 | 0 | low |
| hello-warp | 50 | 45 | 5 / 3,380 | 0 | 5 / 3,380 | 0 | low |
| neon-siege | 51 | 41 | 10 / 3,857 | 5 / 128 | 5 / 3,728 | 0 | low |
| neon-trails | 50 | 45 | 5 / 2,812 | 0 | 5 / 2,812 | 0 | low |
| stack-together | 50 | 45 | 5 / 2,736 | 0 | 5 / 2,736 | 0 | low |
| downhill-rush | 51 | 41 | 10 / 3,111 | 5 / 77 | 5 / 3,034 | 0 | low |
| dead-miles | 54 | 41 | 13 / 10,949 | 5 / 2,372 | 5 / 8,517 | 3 / 59 | low |
| relay-keepers | 50 | 45 | 5 / 3,058 | 0 | 5 / 3,058 | 0 | low |
| spellstorm | 65 | 32 | 33 / 11,675 | 5 / 2,557 | 5 / 5,926 | 23 / 3,191 | low |
| warp-theft-auto | 67 | 36 | 31 / 12,704 | - | 5 / 4,854 | 26 / 7,851 | medium: its surface reads `sky_radiance` (not in the low tier), and foliage/grass/terrain/crowd/wind, skinned meshes |
| sideways | 53 | 35 | 18 / 4,460 | - | 5 / 2,248 | 13 / 2,212 | medium: foliage/grass/terrain/crowd/wind |
| growing-guns | 65 | 38 | 27 / 2,574 | - | 5 / 2,229 | 22 / 346 | medium: foliage/grass/terrain/crowd/wind, debris |
| spaceracer | 56 | 28 | 28 / 5,516 | - | 5 / 4,343 | 23 / 1,173 | medium: foliage/grass/terrain/crowd/wind |

The low tier's own pipelines: `forward lit` (fragment `fs` and `fs_srgb`),
`forward lit sky` (`fs_sky`, `fs_sky_srgb`), `forward lit depth` (only with
a game surface: the prepass), `minimal forward` (2) and `forward bloom`
(3). The four games with the built-in surface share all of them with the
room. A game with its own `surface.wgsl` makes the five `forward lit*`
pipelines itself: 77 ms (downhill-rush) and 128 ms (neon-siege), but
2,372 ms (dead-miles) and 2,557 ms (spellstorm), almost all in `fs` and
`fs_srgb` (about 1.1 to 1.5 s each), because their surfaces are large. The
low tier has no override constants: module text alone decides.

What it means for Quest 2. The low tier's own per-game compile is small or
nothing for most games; only games with a big surface (dead-miles,
spellstorm) pay seconds, and that is their surface, compiled twice. The
larger per-game cost on the low tier is not the low tier at all: the
renderer still builds the visibility buffer's pipelines when it draws
forward, and the five shade-module pipelines (`shade_compact`,
`shade_compact_surface`, `shade_compact_light`, `classify`,
`bake_sky_visibility`) are half (spellstorm) to all of a low-tier game's own
create time here (2.7 to 8.5 s on lavapipe), none shared with the room, for the
same reason as in the baseline (per-scene `FEATURE_*` constants; the
surface kernel also by text). The frame's forward branch
(`Renderer::frame_output_into`, `if let Some(forward)=&self.minimal_forward`)
returns before cull, raster and shade are encoded, so at least the shade,
surface, light and sky-tile kernels are never run on the low tier; the sky
transmittance bake was not traced. The same holds for the shared cull,
raster, TAA, SSSR and bloom pipelines: shared, so cheap after the room, but
compiled for nothing on the low tier. Whether that is a problem on the
Quest itself was not measured (no device here): on lavapipe a low-tier
game's own compile would drop from about 3 s to near 0 (built-in surface)
or to its surface's two fragment pipelines, if the renderer skipped the
visibility-buffer pipelines on the low tier. Needlessly game-specific on
the low tier, by the same text-or-constants analysis as for shade: (1)
`forward lit sky` and `forward lit depth` cannot reach `game_surface`
(`vs_sky`/`fs_sky*` read only the sky; `fs_depth` returns zero) but are
made from the module with the game's text, so every game with a surface
misses on them (about 3 to 8 ms each on lavapipe: cheap, but cache misses);
(2) `fs` and `fs_srgb` are the same shading for two output formats, and a
run draws into one of them (Rgba8Unorm headless and in the browser, the
sRGB eye targets on the direct XR path), so half of a big surface's compile
is for a format the run never uses. What I would change (not done here,
forward.rs and its shaders are out of this task's scope): make no
visibility-buffer pipelines when the low tier is chosen (frame.rs, its
shade region); make the low tier's sky and depth pipelines from a module
without the game text (forward_lit.wgsl split, like the shade game-free
module); make the `fs`/`fs_srgb` pipeline for the other format only when
it is first drawn with.

## The instance count out of the cull key

Added 10 December 2026. dab7b37 reads the scene's instance count from the
cull tables' header (`cull_tables[1].w`, written once when the renderer is
made) instead of the `INSTANCE_COUNT` override constant. Reports rerun on
ec5182f (before) and dab7b37 (after), same session, same machine (lavapipe,
two other agents building), Luau games, browser and compact profiles. The
cull family is `cull`, `recover_tree_clusters`, `finalize`, `scatter` and
`prepare_tree_phase`: their own pipelines and create ms per game.

| Game | browser before: shared / own | after | cull family own ms before | after | compact before: shared / own | after | cull family own ms before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| hello-warp | 31 / 11 | 36 / 6 | 626 | 0 | 31 / 9 | 36 / 4 | 399 | 0 |
| neon-siege | 31 / 11 | 36 / 6 | 511 | 0 | 31 / 9 | 36 / 4 | 499 | 0 |
| neon-trails | 31 / 10 | 36 / 5 | 385 | 0 | 31 / 9 | 36 / 4 | 471 | 0 |
| stack-together | 31 / 10 | 36 / 5 | 415 | 0 | 31 / 9 | 36 / 4 | 331 | 0 |
| downhill-rush | 31 / 11 | 36 / 6 | 645 | 0 | 31 / 9 | 36 / 4 | 527 | 0 |
| dead-miles | 31 / 13 | 36 / 8 | 333 | 0 | 31 / 12 | 36 / 7 | 317 | 0 |
| warp-theft-auto | 31 / 43 | 36 / 38 | 528 | 0 | 31 / 34 | 36 / 29 | 301 | 0 |
| relay-keepers | 31 / 11 | 36 / 6 | 610 | 0 | 31 / 9 | 36 / 4 | 475 | 0 |

Every Luau game now shares the five cull pipelines with the room (0.3 to
0.65 s of lavapipe create time per game, mostly `cull` and
`recover_tree_clusters`). The games' other own create ms moved by more than
that between the two runs (the shade module, under other builds' load), so
only the cull family's numbers are comparable. In the forward run above
(dab7b37, with the Rust games) sideways and growing-guns share the cull
family too; spaceracer and spellstorm still miss on all five by
`RASTER_SPLIT=0`.

The other constants of the cull and raster pipelines, all left as they are:

- `RASTER_SPLIT` (cull): off with a game mask (spaceracer, spellstorm) or
  bounded draws. A code switch: it decides whether masked clusters get their
  own buckets and draws, read per cluster in `count_cluster` and `scatter`
  (hot), and those games' raster module text differs anyway (the mask is in
  it), so making it a run-time word would put a branch on every cluster in
  every game to share five cull pipelines with two games.
- `CLUSTER_BUCKETS`, `EARLY_GRASS_CULL`, `VIRTUAL_PARALLEL` (cull),
  `DIRECT_BOUNDED` (raster): renderer switches and device paths, equal for
  every game on a device. Code switches.
- `SMALL_CLUSTER_TRIANGLES` (cull): 8, or 12 with the simple cull
  (`simple_mesh_culling` or `KERN_SIMPLE_CULL`), which also selects another
  entry point (`cull_simple`). Follows a code path, not scene data; equal in
  every game measured.
- `VOXEL_FAR_M` (cull and raster): `Scene::voxel_far_distance_m`, per-scene
  data, but 0 doubles as "no far trees" and removes the far-tree replacement
  test from `instance_policy` and from the raster vertex shader (per
  vertex). A run-time value would keep that test in every scene. 0 in every
  game measured, so it splits nothing today; if two forest games with
  different distances appear, split it into a bool override (the code
  switch) and a run-time distance.
- The raster pipelines' constants are equal in every game. The baseline's
  "constants differ for growing-guns" on `raster` was the report's mistake:
  that pipeline is the broadcast raster (`fs_broadcast`, live screen feeds),
  which the room never makes; the report now says so (0721a2f).

Frames: headless lavapipe frames (`warp script`, 640x360, ticks 60 and 120)
of hello-warp, dead-miles and warp-theft-auto (many instances, trees), and
`game-room shot` (640x360), on the default path and with
`KERN_COMPACT_SHADE=1`, are identical before and after (max difference 0)
when both runs are past the session's first run. A session's first run
differed at tick 120 from every later run of the same binary
(warp-theft-auto up to 15 levels, hello-warp 1), as known. `game-room
live-shot` is not repeatable even with one binary (its people move
differently each run), so it was not used for the comparison.
