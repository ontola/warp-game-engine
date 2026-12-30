# Graphics tiers

Warp renders the same scene on three tiers. A game does not choose a
renderer; it describes its scene, and the host picks the tier from the
device and the game's frame target (see gamenight-internal
`docs/strategy/hardware-fit.md` for the choice, and the plan "Mobiel
renderpad voor Warp" for the reasoning).

| Tier | Name in the catalog | Renderer | Made for |
| --- | --- | --- | --- |
| high | Ultra | Visibility buffer, full shade pass, dynamic GI, shadows, TAA, HDR bloom | Desktop GPUs (Mancave, strong Macs) |
| medium | Standard | The same, with the phone preset (compact and split shade pass) | Mid-range laptops, tablets as fallback |
| low | Mobile | Forward renderer with per-pixel light (`forward.rs`, `forward_lit.wgsl`) | Tile GPUs: tablets, phones, Quest, weak laptops |

Today the low tier is chosen with `KERN_FORWARD=1` (on Android:
`env=KERN_FORWARD:1` in the host's query). The Android host defaults to
`KERN_FORWARD=auto`: the low tier wherever the scene has no terrain, grass,
foliage, crowds or debris, and the game's surface compiles
there. `env=KERN_FORWARD:0` turns it off. The renderer logs its choice, for
example `graphics tier: medium; low tier wanted but skinned meshes`. The
automatic choice per device comes with the hardware-fit work.

Measured on a Samsung Tab S9+ (Adreno 740, 120 Hz), Game Room, 25 November
2026: the medium tier 722 lines, GPU 14 ms, 60 fps; the low tier 1172 lines,
GPU 7.7 ms, about 104 fps.

## The graphics level

`app::graphics::chosen()` is the player's or tester's choice of level for a
run: `WARP_GRAPHICS=high|medium|low` (or `3|2|1`) natively, `?graphics=` in
the browser and on the Android host (the older `?quality=full|mobile|low`
reads too). `None` means nobody chose; the host then picks from the device. A native
game that wants the browser's choice asks `app::graphics::native_level()`:
the chosen level, else high on a discrete GPU and medium on an integrated
one (Apple silicon, Intel), from `render::gpu::adapter_kind()`. Spellstorm
plays its low tier there, as in the browser: an M1 Pro drew its full scene
at 1080p in 90 ms and the low tier in 16 ms (19 December 2026).
medium and low turn on the browser's phone preset (`app::web::mobile()`). A
game maps the level onto its own content switches instead of adding a
parameter of its own: Growing Guns plays FULL on high, LOW on medium and
MINIMUM on low (`Graphics::for_level`).

## Automatic browser starts

The Game Room describes each game's supported content presets and workload
in `host/src/quality.rs`. `app::graphics::automatic::Session` plans a scene
before loading it. Both background preparation and Play use this plan. A
prepared scene is reusable for the same game, seat count and content level.
A paused scene keeps its plan. The browser log records the selected preset,
reason and initial resolution rung.

WebGPU may provide only a vendor and architecture. These supply an initial
hint when the description is empty. Without a usable hint the first estimate
is conservative. Phones and software rendering keep the lighter preset.
Growing Guns Auto starts at LOW or FULL. On a desktop GPU the browser does
not name (every one in Firefox and Zen, Apple's too) and without earlier
evidence it tries FULL (`Profiles::trial`): behind the loading screen, with
the match standing still, the shell times about 40 frames (fewer on a slow
device) and asks the game
(`Game::probe_scene`, `Game::probed`). A game that finds FULL too slow
builds LOW before the player sees anything. The log says "the full scene
takes ... ms a frame here". Another game joins in by answering those two
calls in a browser and setting `trial` in `quality.rs`. Games with fixed content such as
Collateral Damage can still adapt their resolution.

The session compares presented frame intervals with the current frame
budget and accounts for resolution reductions. Loading, compilation,
background preparation, hidden tabs and manual tuning do not train the
estimate. After 45 settling frames, two slow 90-frame windows signal
pressure. Three comfortable windows at the top rung are needed to raise the
estimate. These thresholds are starting values for playtesting.

A fast forward-rendered lobby cannot qualify a heavy game. A game can
inform another with a comparable workload and seat count. Its own history
takes priority on the next visit. After High fails, the same game and seat
count stay on the lighter preset for the tab's lifetime. Existing in-game
resolution control and between-round safeguards remain active. Nothing is
persisted or sent by the estimator.

## Why the low tier is cheap

A phone or tablet GPU draws the frame in small tiles in fast on-chip
memory. As long as everything happens in one render pass, depth and colour
never leave the chip. The high tier's compute passes per pixel each write
and read main memory, and one large shading kernel runs fewer threads at
once on Adreno (measured on the Tab S9+, 25 November 2026: texture, GI and
lights were each cheap, together in one kernel slow).

Meshes are drawn from a coarser cut: nothing moves more than 0.1 m, or 1.5%
of the mesh's radius if that is less, so a bike keeps its handlebar.

The low tier draws every visible mesh once, in one pass, with a small
fragment shader:

1. the material's tint times its albedo texture layer, or the game's own
   `game_surface` (`SURFACE`), or a car part's colour, metal and clear coat,
2. the sky's irradiance (its SH) plus the room fill, or where there is one
   the room's baked light: the irradiance probes from
   `Renderer::set_irradiance_volume` as one 3D texture, three filtered taps,
3. every spot and local light, without shadows, and of the clustered lights
   the 32 nearest the cameras,
4. the sky in what is glossy: its SH at the mirror direction (a blurred
   reflection) by Fresnel,
5. emission,
6. light beams of `Lighting::volumetric` (the analytic in-scatter of
   `volumetric.wgsl`, three samples, nearest 16 lights),
7. exposure, AgX, contrast and saturation, straight to the display format.

Where no mesh is, the sky's SH as a soft gradient. Glow (`forward_bloom.wgsl`) then works on the finished image at an eighth of
its size. Sprites, text tags and `fx` draw as on the other tiers.

## What a low-tier renderer creates

The tier is decided when the renderer is made (`Renderer::new`) and holds
for its life (a renderer made later decides again). A renderer on the low tier (or on the minimum profile,
`Graphics::minimal_forward`) draws every frame with `forward.rs` and makes
only what that frame reads:

- `forward lit`, opaque and blended (`fs`, or `fs_srgb` for sRGB eyes): the
  only pipelines with the game's `game_surface` in them;
- `forward lit sky`, and with a game surface `forward lit depth` (the depth
  prepass), from `forward_lit.wgsl` with the engine's own surface
  (`shaders::forward_lit_game_free`), the same text in every game, so a
  game shares them with the room; the vertex stage of `forward lit` comes
  from that module too, so prepass and shading run the same vertex code;
- `forward bloom` (3), or `minimal forward` instead of the `forward lit*`
  pipelines on the minimum profile;
- what draws on every tier: weighted skinning, sprites, text tags, `fx`,
  the HUD and the window's presentation; and still `plant wind` (one small
  compute pipeline, whose bind group the renderer makes from it).

Its own pipelines are made for one output format: Rgba8Unorm, which the
window, the browser canvas and headless captures copy from, or
Rgba8UnormSrgb when `render::frame::set_direct_eyes_srgb(true)` was called
before (the OpenXR runner, `xr/src/android.rs`, draws straight into sRGB
eyes). A frame into the other format makes that format's pipelines in that
frame (an unannounced sRGB eye, an offscreen diagnostic on XR).

It makes none of the visibility buffer's: no shade module or kernel, cull,
raster, RSM, froxel fog, TAA, tonemap, HDR bloom, screen-space reflections,
reflection mips or probe capture, glass, auto exposure meter, occlusion
pyramid or history, canopy density, exhaust, wheel particles or strand
hair. Requests that would make such pipelines later are ignored on the low
tier: `set_motion_blur`, `set_depth_of_field`,
`prepare_gpu_particles`/`update_gpu_particles`; `set_upscale` refuses every
mode but Native; `reload_shaders` reloads nothing it draws with. Measured on
lavapipe with `KERN_FORWARD=1` (10 December 2026,
`log/2026-12-10-low-tier-pipelines.md`): the Game Room creates 10
pipelines instead of 56, Dead Miles 12 instead of 59.

## Material primitives

On the low tier each material falls into one of a few primitives. The flags
a game already sets decide which; there is nothing extra to declare. Pick
the cheapest one that gives the look.

| Primitive | How to get it | Cost on the low tier | Notes |
| --- | --- | --- | --- |
| Glow | `LAVA` flag: colour times `scale`, no light at all | Cheapest | Neon, screens that light up, signs |
| Lit colour | Default: tint, `layer: -1` | One probe lookup plus the light loop | Walls, furniture, simple props |
| Lit texture | `layer` set to an albedo layer | Plus one texture tap | Posters, wood, painted screens (`Screen`) |
| Lit plus glow | `EMISSIVE` with `scale` | As lit, plus an add | A lamp shade that is lit and glows |
| Cutout | `ALPHA_TEST` with a texture | As lit texture, plus discard | Leaves, fences. Costs more on tile GPUs; use sparingly |
| Glass, cards | `BLEND` (`set_material_blend`, `set_material_additive`) | As lit, drawn after the opaque meshes without depth write, premultiplied; additive adds | Glows and halos as additive emissive cards |
| Two-sided | `TWO_SIDED` | Same | The normal turns towards the camera |
| Game surface | `SURFACE` with `game_surface` | Whatever the surface costs | Gets `SURFACE_LOW_DETAIL = true`: branch on it for the cheap version. Reads only `view.cam`, `light.sun_dir/sun_color/anim`, `aux_word`, `instances`, `albedo`, `samp` and `sky_irradiance` |

The sun casts shadows on the low tier only in a game that asks for them:
`light.set{low_shadows = 70}` in Luau, `Lighting::low_tier_shadow_m` in Rust,
in metres from the camera. One 2048 depth map holds that part of the view, so
fewer metres give sharper shadows and fewer casters to draw. Without it there
is no map, no pass and no look-up.

The distance fog is drawn: the height haze (`fog_height_m`, what the Luau skies
use) with the same colour as on the other tiers but no shadows through the
air, and the plain one (`fog_start`, `fog_end`) towards the tier's own soft sky.

What the low tier leaves out: shadows of lamps, highlights of lights
(roughness only fades the sky's reflection), normal and material maps,
`TERRAIN` materials, foliage, grass, terrain, crowds and debris, exhaust,
wheel dust, GPU particles and strand hair (weighted
characters are skinned by the same compute pass as on the other tiers), and a game surface that reads more than listed above (Warp Theft
Auto's reads the sky's radiance and GI). Such a scene stays on the medium
tier until the low tier supports it.

## Checking a game on the low tier

- Desktop: `KERN_FORWARD=1` before starting the game, or for the Game Room
  `KERN_FORWARD=1 game-room shot --out room.png`.
- Android: `adb shell am start -n club.splitscreen.host/android.app.NativeActivity --es query "cloud=off&env=KERN_FORWARD:1"`
  (and `fps=120` for 120 Hz).

Compare with the same shot without the switch. What carries gameplay (an
attack's telegraph, a pickup's glow) must stay visible on every tier.

## Light first, then full (browser)

On a GPU the browser names as NVIDIA or AMD, in Chrome, Edge and desktop
Safari, the Game Room and Luau games start on the low tier and move to the
full one once (`app::web::light_first`). The full tier's pipelines take
Chrome 13-36 s on a first start, the low tier's 0.4-3 s.

- The game's scene builds the full tier's pipelines as stand-ins under the
  loading card (`app::web::compile_behind`); the browser compiles them while
  people play.
- Once they are ready the game waits up to 10 s for a moment nobody plays:
  its first frame, the menu, or coming back from the room. Then it makes its
  renderer again on the full tier (`warp::game::full_now`), in one longer
  frame.
- A scene rebuilt meanwhile (a new look) compiles in the background again
  first. Moving with a pipeline missing would freeze the page while the
  browser compiles it.
- A scene the low tier cannot draw (foliage, wind, a crowd, debris, or a
  game surface that does not compile there) starts on the full tier, as Warp
  Theft Auto does. The built-in Rust games choose their own level.
- `?light_first=off` or `?tier=full` waits for the full tier; use it for
  comparisons and captures.

The GPU checks hold every game to a limit on its first start
(`engine/tools/play-smoke-load.cjs`).

## The quality slider

The graphics level above is chosen once, at start: it decides which
pipelines and content a game builds, and changing it would rebuild them
(a hitch). The one exception is the move above, which nobody waits for. On top of it sits the quality slider (`app::quality::Slider`),
which only moves knobs that rebuild nothing: the 3D render resolution
(through the upscaler, the HUD stays sharp), grass reach and count,
contact occlusion and bloom. These are the rungs of `app::quality::LADDER`,
8 levels from 100% down to 67% render scale; it can move mid-game.

- Dynamic on (the default): the controller adapts on frame time, but never
  above the slider's level. `auto` is no cap.
- Dynamic off: the ladder stays at the slider's level, whatever the frame time.

Set it with `WARP_QUALITY_SLIDER=auto|85|auto:85` natively,
`?quality_slider=` in the browser and on the Android host,
`window.warp.set_quality_slider("auto:85")` from a page (per module, like
the pipeline log), or live in the F2 menu under Rendering ("Dynamic
quality" and "Quality"). A game that pauses adaptation
(`Game::fixed_quality`) keeps the slider's level.
