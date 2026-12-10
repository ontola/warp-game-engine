# Low tier: only the pipelines its frame draws with, 10 December

Quest 2, phones and tablets run the low tier (`forward.rs`,
`forward_lit.wgsl`; [graphics tiers](../graphics-tiers.md)). The
[shader sharing baseline](2026-12-09-shader-sharing-baseline.md) ("Low
tier") found that a low-tier renderer still built the visibility buffer's
pipelines, which its frame never runs, made its sky and depth prepass from
the module with the game's surface, and made every pipeline twice, for
Rgba8Unorm and Rgba8UnormSrgb. This entry is the change and its check.

## Method

- Build: branch `shared-shade/low-tier`, base f63d066 ("before"), after
  caca3da (commits 847c095, 6e412ca, dcaa81c, 3be9fd7, 0e95525, a27bae7,
  a589685, caca3da). Release builds of `warp` and `game-room`.
- Machine: cloud container, 4 shared cores (Intel Xeon 2.3 GHz), no GPU,
  Vulkan through lavapipe
  (`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`). Two other
  agents built on the same cores, so every ms below is a software compile
  on a busy machine, not a GPU driver's; the counts are exact.
- Pipelines: `KERN_PIPELINE_LOG=<file>` with `KERN_FORWARD=1`, for
  `warp script games/NAME script.json` (640x360, 60 ticks, capture, 60
  ticks walking, capture) and `game-room shot`.
- Sharing: `engine/tools/shader-share-report.py --profile forward`
  (`KERN_FORWARD=1` plus the Android host's phone defaults and the
  browser's limits), once with the before binaries and once with the after
  ones, then `--compare`.

## What a low-tier renderer creates

Create calls of the whole run (pipeline log, `KERN_FORWARD=1`; "without app
shell" leaves out the window's presentation, HUD geometry and text):

| Game | Create calls before > after | Without app shell | Create ms (lavapipe) |
| --- | --- | --- | --- |
| Game Room | 56 > 10 | 54 > 8 | 17,282 > 82 |
| hello-warp | 54 > 10 | 51 > 7 | 9,264 > 85 |
| neon-siege | 56 > 11 | 53 > 8 | 12,636 > 148 |
| downhill-rush | 56 > 11 | 53 > 8 | 13,613 > 96 |
| dead-miles | 59 > 12 | 56 > 9 | 20,604 > 2,349 |

Every run's renderer logged `graphics tier: low (forward_lit)`, before and
after.

Gone on the low tier (each where the scene has it):

- the shade module and its kernels: `shade` (full or split: surface, terms,
  light terms), sky tiles (`classify`), `fog_inject`, `bake_sky_visibility`
  (also the module text and its game-free parse);
- cull (`cull`, `finalize`, `scatter`, `prepare_tree_phase`,
  `recover_tree_clusters`), raster (`raster`, `raster depth`, both opaque
  twins), RSM;
- post: `taa`, `tonemap`, HDR bloom (extract, horizontal, vertical), SSSR
  (resolve, temporal, composite), reflection mips (2), froxel fog
  integrate, glass (`transparent car surfaces`, 2);
- the auto exposure meter (`histogram`, `adapt`), reflection probe capture
  (`down`, `prefilter`), canopy density (fill, giant crown fill, filter),
  the occlusion depth pyramid (`copy_depth`, `reduce_depth`) and tree
  history, exhaust, wheel particles, strand hair (2, dead-miles);
- the low tier's own second format: `forward lit` with `fs_srgb` (2),
  `forward lit sky` with `fs_sky_srgb`, the second `forward lit depth`, and
  `minimal forward` (2), which the per-pixel low tier never drew with.

Kept:

- `forward lit` opaque and blended (`vs` + `fs`): the only pipelines with
  the game's surface;
- `forward lit sky`, and `forward lit depth` where the game has a surface,
  from `forward_lit.wgsl` with the engine's surface
  (`shaders::forward_lit_game_free`): the same text in every game. The
  `vs` stage of `forward lit` comes from that module too (0e95525): the
  depth prepass and the shading then run the same vertex code, as they did
  before the split (the shading tests GreaterEqual against the prepass);
- `forward bloom` (3), weighted skinning (dead-miles), `screen mip` (the
  room's screens), and the app shell's presentation, HUD and text;
- `plant wind` (one small compute pipeline, about 7 ms here): its bind
  group is made from the pipeline's own layout and its buffer is read by
  the motion passes; not worth untangling for 7 ms.

Pipelines that only the visibility buffer reads are `VbOnly` (frame.rs): on
the low tier they are None and reading one panics, so a path that still
reached one would show at once instead of drawing wrong.

## Sharing with the room (`--profile forward`)

Distinct pipelines and own create ms per game, before > after (the room
runs first; "own" is what the room did not make):

| Game | Created (renderer) | Pipelines | Shared with room | Own / ms | Low tier own / ms | Shade module own / ms | Other own / ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| room | 57 (52) > 13 (8) | 53 > 10 | 53 > 10 | 0 > 0 | 0 > 0 | 0 > 0 | 0 > 0 |
| hello-warp | 52 (49) > 10 (7) | 50 > 9 | 50 > 9 | 0 > 0 | 0 > 0 | 0 > 0 | 0 > 0 |
| neon-siege | 54 (51) > 11 (8) | 51 > 10 | 44 > 8 | 7 / 2,505 > 2 / 81 | 5 / 131 > 2 / 81 | 2 / 2,374 > 0 | 0 > 0 |
| neon-trails | 52 (49) > 10 (7) | 50 > 9 | 50 > 9 | 0 > 0 | 0 > 0 | 0 > 0 | 0 > 0 |
| stack-together | 52 (49) > 10 (7) | 50 > 9 | 50 > 9 | 0 > 0 | 0 > 0 | 0 > 0 | 0 > 0 |
| downhill-rush | 54 (51) > 11 (8) | 51 > 10 | 44 > 8 | 7 / 1,775 > 2 / 41 | 5 / 71 > 2 / 41 | 2 / 1,704 > 0 | 0 > 0 |
| dead-miles | 57 (54) > 12 (9) | 54 > 11 | 44 > 8 | 10 / 9,747 > 3 / 678 | 5 / 1,801 > 2 / 674 | 2 / 7,908 > 0 | 3 / 38 > 1 / 3 |
| relay-keepers | 52 (49) > 10 (7) | 50 > 9 | 50 > 9 | 0 > 0 | 0 > 0 | 0 > 0 | 0 > 0 |
| warp-theft-auto (medium) | 69 (66) > 69 (66) | 67 > 67 | 39 > 4 | 28 / 8,809 > 63 / 10,291 | 0 > 0 | 2 / 4,552 > 5 / 4,033 | 26 / 4,257 > 58 / 6,258 |

All create ms of a run (shared ones included): the room 6,063 > 48,
hello-warp 4,278 > 48, dead-miles 10,763 > 698.

A low-tier game's own compile is now its surface's two `forward lit`
pipelines (opaque and blended, one format) and nothing else; the four
games with the built-in surface make nothing the room did not. Dead Miles'
large surface still costs about 0.34 s per pipeline on lavapipe, half of
what it cost with both formats.

Warp Theft Auto falls back to the medium tier here, and it used to find 39
of its pipelines (cull, raster, TAA, tonemap and so on) already made by the
low-tier room, which made them for nothing. Now it makes them itself: 35
more own pipelines, about 1.5 s more on lavapipe, against about 6 s less in
the room. In a browser or with a persistent pipeline cache that is a
cache miss the first time a medium-tier game follows a low-tier room on the
same device; every low-tier game and the room itself are cheaper.

## Pictures

Before (f63d066) against after, max channel difference over both captures
of hello-warp, neon-siege, downhill-rush, dead-miles and `game-room shot`:

- `KERN_FORWARD=1`: 0 everywhere, twice (two sessions).
- default path: 0 for the four games; the room 0 against the before
  binary's second and third runs. The first run of a binary in a session
  differs from later runs by up to 16 levels on 7 to 9 pixels of the room
  (the known first-run noise; seen with the before binary too, 1 level on 2
  pixels), so every room difference was repeated before concluding.
- `KERN_COMPACT_SHADE=1`: 0 everywhere.

## Found while checking the first four commits

- The depth prepass and the shading took `vs` from two different modules
  (dcaa81c): nothing made their positions bit-equal (no `@invariant`), and
  the shading tests GreaterEqual against the prepass. Fixed in 0e95525:
  both take `vs` from the game-free module.
- An OpenXR renderer (after `set_direct_eyes_srgb`) still made the Rgba8Unorm
  pipelines it does not draw with. Both formats are now made on demand: the
  one the renderer draws into with the renderer, the other at the first
  frame into it.
- Requests that would compile visibility-buffer pipelines later, inside a
  frame, on a low-tier renderer: `set_motion_blur` (Space Racer calls it per
  frame), `set_depth_of_field`, `set_upscale` (the Android host's
  `upscale=` query, in its first frame), `prepare_gpu_particles` (Spellstorm,
  at load) and `update_gpu_particles` (first burst). The low tier draws none
  of them; the setters now ignore them and `set_upscale` refuses every mode
  but Native, which the Android host logs and turns off.
- `take_runtime_effects_from` swapped exhaust and wheel particles between
  renderers; between a low-tier and another renderer that would hand the
  other one a pipeline-less pool. It now swaps only within one tier.
- Checked and unchanged: weighted skinning (still made and run), sprites,
  text tags, `fx` and the HUD (drawn by the low tier, untouched), screenshots,
  readback and headless capture (Rgba8Unorm output), picking (refused on the
  low tier before and after), the editor and live control (no path into
  the visibility buffer's frame), `reload_shaders` (skips the shade module
  on the low tier), `Lighting::debug` and diagnostics (their shade variants
  live in the visibility buffer's frame), the browser canvas (copies from
  the Rgba8Unorm output). A renderer keeps its tier for its life.

## Tests

- `cargo test --release --locked -p render --lib -- forward shaders::
  portable wgsl_lint switches`: 39 passed.
- `VK_ICD_FILENAMES=... cargo test --release --locked -p render --lib`: 987
  passed, 94 ignored, 0 failed.
- `cargo check --release --locked --target wasm32-unknown-unknown -p app
  --lib`: ok.
- `python3 -m unittest test_shader_share_report` (engine/tools): 9 passed,
  with the new `test_forward_groups_split_own_pipelines`.

## Not measured: Quest 2

Nothing here ran on a Quest. What should be measured there, before and
after this change, on the same build of the Android host with the same
game (`club.splitscreen.host`, `env=KERN_FORWARD:1` or the default `auto`),
cold (app data cleared, so the driver's and wgpu's pipeline caches are
empty) and warm (second start):

- Load time to first frame: the host's own timing of scene build to first
  presented frame (`renderer: scene built in N ms` and the first frame
  line in `adb logcat`), plus `KERN_PIPELINE_LOG` on the device for the
  create calls and their ms on Adreno 650. Expect the room and the
  built-in-surface games to drop from about 50 create calls to about 10.
- Memory: `adb shell dumpsys meminfo club.splitscreen.host` (Graphics and
  GL mtrack lines) after the first frame, and the driver's pipeline cache
  size. Fewer pipelines save driver memory; GPU buffers and textures the
  visibility buffer allocates without pipelines (reflection probe cubes,
  about 17 MB, HDR and history targets) are unchanged by this work.
- Frame time unchanged: the per-frame path of the low tier is the same code
  (pictures identical); confirm with OVR Metrics Tool or the host's GPU
  line (`GPU N ms`) over a minute of the same scene, before and after, at
  72 and 90 Hz.

## Left open

- The direct eye path (`Renderer::try_render_eye_targets`) uploads no sky
  SH, glow or lights for the per-pixel low tier, which the offscreen path
  does each frame; an XR game on `forward_lit` would draw its first eyes
  without them. Today's XR games use the minimum profile.
- The low tier draws no exhaust, wheel dust, GPU particles or strand hair
  (before and after): games that rely on them for gameplay need a low-tier
  version.
- `plant wind` is still made; the visibility buffer's textures and buffers
  without pipelines are still allocated on the low tier.
