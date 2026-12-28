# Status

Where each part of Warp stands now: what is the default, what is opt-in and
what is still open. This page is rewritten as things change, not appended
to. Dated measurements and the reasoning behind decisions are in the
[development log](log/README.md). Last reviewed 5 November 2026.

## Browser releases

The [Play release pipeline](play-release.md) tests the complete browser
bundle on main. The host supports automatic promotion every five minutes
after [one-time setup](../tools/host/README.md). A failed public version
check restores the previous release. Check the
[live manifest](https://splitscreen.club/play/release.json) for the deployed commit.

## Warp Motion

[Procedural walkers](motion.md) support custom leg layouts and static height queries.
The [motion lab](../../games/motion-lab) exercises both presets, opt-in reactive
Warp Humans and an optional GPU swarm. The swarm is decorative and follows
fixed lanes on a horizontal plane. The human response layer runs locally.
Collateral Damage uses the fitted human rig for jumps, vaults, ledge hangs,
hand-over-hand traverses, pull-ups and getting into and out of parked cars,
with the outside hand pulling the door open and shut. Its players and
patrol officer move their fingers with each action. The five traversal
poses use the existing replicated pose, progress and target fields.
Glass doors in the street entrances open as the player's palm pushes them
(`push` pose). Players vault onto anything solid with a firm top, cars
included, and ride a car standing on its real bonnet, roof or boot
(`balance` pose) until braking, acceleration, turning or wind beat the
grip of their soles.

## Warp Humans

[Pocket Aces](../../games/pocket-aces) opts into
[`humans.at_table`](warp-humans.md#seated-activities-in-luau). Seated players
can lift cards, reach forward, glance at a neighbour, smile and raise one brow.

The [portrait study](../../games/human-portraits) and Collateral Damage's local
and resident pools opt into [correlated anatomy](warp-humans.md#correlated-adult-profiles).
Eight optional shape factors fit in four bytes. Close actors can select
loose waves on the GPU and tinted lids and lips. The fitted and distant
street representations continue to share the same source body.
Collateral Damage uses the optional `tailoring.caricature` setting and the
`pat` pose to bring the pursuing officer into close-up at arrest.
The [two arrest recordings](../../games/warp-theft-auto/assets/audio/CREDITS.md#donut-patrol-arrest)
drive his jaw through `humans.voice` and play offline. The
[recording tools](audio.md#required-voices-and-private-originals) can stage
both clips by hash from private storage. The tracked Oggs remain the default.
Witnesses can report civilian casualties. Dispatch sends another officer if
the first falls before making the arrest. Stopping a criminal on duty earns
a bonus. After the hearing, the player takes a seat in Port Donuts. The
`hold` activity in `humans.seated` lets both hands follow the donut.

[Adult DNA](warp-humans.md#adult-dna) drives crowd instances and fitted actors. Games can set height, weight, muscle, shape, frame, fat distribution, androgen-related traits, facial angularity and age or leave them seeded.

[Sideways roadside spectators](roadside-crowds.md) use Warp Humans by default on desktop and web. Groups at the gates and along the course share a pool of up to 256 people across all views. They cheer as cars approach. Roadside crowds preload the face mesh and use it above 56 internal pixels per person. Grass can hide people and water behind it.

Sideways cars can knock over roadside markers and [spectators](roadside-crowds.md#vehicle-contact). The falling spectators use the shared Rapier human joint limits. Native and browser races blend worn road surfaces and shorten grass at the verge. Gravel roads carry loose stones a few centimetres across beside the wheel lines, drawn in the road material and gone where a pixel is too big to hold one. The terrain material shades exposed beds of rock on steep cuts and damp gravel at the waterline. Streams have a local current, stones and rushes along the banks, and short wakes from moving wheel contacts.

Sideways draws a new route and season on desktop and web. The season sets tree colours, ground cover, snow on the ground and the snow line on distant mountains. Both HDR and procedural skies include the mountain ranges. The nearer wooded hills remain geometry. Woodland ferns and seasonal plants bend under passing cars. The timing gates have flags, marked towers and folding boards that cars can knock over.

[Engine sound](audio.md#gas-engines) in Sideways and Collateral Damage computes the whole engine as moving gas, for every driven car. Distant traffic and browser rivals keep the cheaper pulse model.

[Tyre sound](audio.md#tyre-sound) in Sideways and Collateral Damage uses the shared contact and slip telemetry. The pitch changes with speed and traction. Loose surfaces add a low gravel rumble and wet surfaces damp the rubber squeal.

Distant and medium stadium spectators have a narrower chest and continuous trouser legs that bend around a shared knee. The `human_lod` example captures both body transitions from the front and side.

The [garment settings](warp-humans.md#garments) select top, fit and fabric independently of body DNA. The `human_dna --wardrobe` review shows four combinations on one person. Close tops have garment-specific ease, raised edges and waist folds. Close spectators also pull the cloth with their shoulders. The `--reactions` review shows the three cuts together.

Close spectators and fitted actors have seeded resting expressions, blinks, gaze shifts, brow movements and closed-mouth smiles. Stadium spectators change their gaze, expression and posture when cheering or startled. Fitted Luau humans react to waving, fatigue, impacts and recovery. The `human_dna` example captures idle faces with `--expressions` and crowd reactions with `--reactions`.

Crowd and player hair use directional highlights and filtered strand edges. Afros, locs and straight hair use layered shading and different responses to movement. Fitted heads use GPU springs and spectators use procedural motion. Hair does not collide with clothing.

The [interactive stadium playtest and review](warp-humans.md) use per-view GPU selection, a weighted full-body mesh, facial morphs and three fitted hairstyles with procedural close-up strands. A shared close page is prepared as the camera approaches. Desktop Growing Guns matches use seeded Warp Human players and packed Warp Human stands by default. The earlier spacing is available with `--crowd-density standard`. Spectators receive the roof shadow and local stadium lighting across all detail levels. Shots and explosions act on shared GPU spectator state across views. Close spectators and players blink and shift gaze. Fitted players and Luau humans keep small face previews in RAM. Native interactive sessions stream the full-resolution skin to the GPU. Mouth expression and multi-page eviction remain open.

## Character animation

Splitscreen Club sessions select Warp Humans for seated players and use their profile shirt and skin colours. Growing Guns layers two-bone wrist contacts over its third-person clips using the shared body crate. The headless grip review renders the authored and adjusted poses. During a first-person pickup, the hands close in sequence and visible upgrades grow during the lift. Lava victims and nearby players see both hands rise as the body sinks. Individual finger curls remain open. [Authoring and preview](animation.md)

## Developer captures

The Warp desktop game shell opens a point-selection overlay on F4; the frozen frame stays where and as it was shown (in HDR on an HDR screen), and on an HDR screen the capture adds a PQ HDR PNG beside the SDR one ([HDR output](hdr-and-exposure.md)). Sideways uses the same overlay and also binds F12. Its captures support [fixed-tick driving comparisons, pixel inspection and single-effect lighting comparisons](warp-cli.md#sideways-feedback). Growing Guns feedback includes recent desktop inputs and live edits.

## Target

One 3840 × 2160 output, four players, 120 FPS (8.33 ms per frame). How
close a game gets depends almost entirely on its content:

- **Regular game content: at or near the target, and smooth in play.** RTX
  5070 Ti, Vulkan, native 4K, no upscaling, four views: a full Growing Guns
  match with a packed crowd measured 8.39 to 8.63 ms median GPU time
  ([crowd density](log/2026-11-09-growing-guns-crowd-density.md), 9 November);
  Space Racer is over it with four players: 11.90 ms p50 / 14.04 ms p95 in the city and 12.93 / 14.05 in
  the forest, and 6.0 to 8.5 ms p50 with one player in its five worlds
  ([numbers](log/2026-12-25-spaceracer-4k-after.md), 25 December). CPU
  submission tails are also open there.
- **Dense procedural vegetation: far over.** The Sideways forest and meadow
  route measured about 38 to 44.5 ms of GPU time with DLSS Quality (r27,
  October), and `terrain_fly` is in the same class. That is the cost of the
  vegetation system, tracked in the [vegetation checklist](vegetation-architecture.md);
  it says nothing about split screen in general and is no reason to avoid Warp
  for a four-player game with normal scenes.

Always report the real resolution, reconstruction mode, sample count and scene
with a number.

## Renderer core

The default native [disk caches](processed-texture-cache.md) share a budget
across games of 6 GiB for processed textures (BC7 layers keep only their blocks; generated faces are cached by recipe) and 512 MiB for Vulkan
pipelines. Background cleanup leaves developer-specified cache directories alone.

Games can opt into [artist lighting and per-view image effects](materials.md#artist-lighting-and-image-effects). The Painted Meadow example uses both.

- **Default:** cluster LOD, GPU culling, visibility buffer and compute
  shading, TAA, AgX ([rendering overview](rendering.md)).
- **Render suite** (5 November): `engine/tools/render-suite.py` measures one
  world from fixed cameras and compares runs ([guide](render-suite.md)).
- **Occlusion culling for every category** (5 November): history-first
  two-phase Hi-Z, on by default (`KERN_OCCLUSION=0` turns it off). Any rigid
  opaque geometry hides anything behind it, including the GPU forest; there
  is no wall or tree special case. Tested by
  `gpu_hidden_geometry_of_any_category_is_not_drawn`.
- **Opaque clusters raster without `discard`** (5 November): opaque buckets
  draw first through a pipeline with early depth, alpha-tested ones after.
  Same pixels as before on lavapipe (`gpu_opaque_and_masked_pipelines_draw_the_same_pixels`).
  **Open:** not timed on a real GPU yet; A/B with `KERN_RASTER_SPLIT=0` on the
  Mac and the RTX 5070 Ti.
- **Nobody there** (26 December): the Game Room draws nothing behind a game,
  and after ten minutes without input a hosted game goes back to the room,
  which then goes dark and stops drawing
  ([how](../../lobbies/game-room/README.md#when-nobody-is-there)).
  **Open:** GPU load not measured on the RTX yet.
- **F3 stats overlay** (6 November): every app-shell game shows frame,
  CPU and GPU cost, a nested GPU tree (group, pass, sub-scope), memory and
  game lines ([guide](stats-overlay.md)). The procedural terrain build pass
  is now timed. **Open:** no async cluster/triangle counters yet (they need
  a non-blocking counter readback); not in the browser shell or Sideways'
  own shell; overlay cost not measured on a real GPU yet.
- **Cost per shading step** (24 December): `warp costs`, the MCP tool
  `render_costs` in a running game, a `costs` script
  step and depth 4 of the F3 tree say what textures, sun shadow, sky,
  reflections, lights and fog cost inside each shading pass
  ([guide](render-costs.md)). Checked on an RTX 5070 Ti: the steps add up to
  the pass's time ([log](log/2026-12-24-render-costs-all-games.md)). **Open:**
  not on the low tier, the portable renderer or in a browser.
- **Refraction** (8 November): blended materials with a `Refraction`
  bend the opaque scene behind them in screen space
  ([rendering overview](rendering.md)). Meant for thick or solid glass:
  Sideways car windows had it and dropped it, since 4 mm panes barely bend
  light. **Opt-in** with
  `KERN_REFRACTION=1` or `Scene::graphics.refraction` until checked on
  Mancave; checked on lavapipe only (`refraction_probe`). **Open:** cost on a
  real GPU (a depth copy, a front-depth draw and an HDR copy per view with
  refracting glass), only the nearest refracting surface bends, no caustics
  or coloured shadows.
- **GPU particles** (8 November): `render::gpu_particles` births, simulates
  and draws tens of thousands of sparks, embers and dust on the GPU (compute
  spawn and fixed-step simulation, heightfield ground collision, indirect
  billboard draw after temporal reconstruction; [guide](gpu-particles.md)).
  Growing Guns and Spellstorm blasts use it. **Opt-in** with
  `KERN_GPU_PARTICLES=1`. **Open:** not timed on a real GPU yet (Mancave);
  unsorted, so covering particles must stay faint; no shadows or local
  lights on particles; not in the minimal forward renderer or the browser.
- **Materials and textures** (8 November): per-texture material maps
  (occlusion, roughness, metalness from `_arm`/`_rough` siblings and glTF),
  wet/snow/moss weathering layers per material driven by `Lighting::wetness`
  and `Lighting::snow`, BC7 texture arrays where the device has BC, and
  opt-in texture streaming ([guide](materials.md)). **Open:** no ASTC for
  phones/Quest; streaming is by time, not visibility (no feedback-driven
  residency or eviction); grass, meadow and voxel trees ignore weather;
  terrain, road and rock paths ignore material maps.
- **Authored detail levels for glTF props** (3 December): a
  `NAME.lods.json` beside a model lets the `warp` runtime switch its
  entities between cheaper authored levels by size on screen
  ([guide](warp-cli.md)); the `lod_gate` assets example measures the switch
  sizes in pixels and writes the manifest. **Opt-in** per model (Donut
  Patrol's bench). **Open:** chosen on the CPU per entity each frame (fine for
  hundreds of props, not crowds); textured glTFs keep UV seams under
  cluster LOD only with `warpPreserveShading`, which is not the default.
- **Portable temporal upscaler** (8 November): `temporal-quality`,
  `-balanced` and `-performance` render at 2/3, 0.58 and 1/2 resolution and
  rebuild the output on every GPU, WebGPU included; motion vectors now cover
  skinned meshes, and a foliage selection change no longer resets the
  whole view's history
  ([guide](temporal-upscaling.md)). **Open:** swaying branch voxels have no
  motion yet; no sharpening; not yet timed on a real GPU.
- **Open:** fixed per-frame work for unused features; `frame.rs` still refers
  to Sideways features; new meshes need a new renderer.
- Many experiments remain behind default-off switches; see
  [renderer switches](renderer-switches.md). They are candidates for removal.

## Terrain and world generation

- Procedural terrain from one height function with CPU and WGSL copies,
  GPU patches by projected error ([terrain](terrain.md)). High mountain
  crests retain folded relief at wavelengths of 32 to 512 m. The
  slopes of these folds affect exposed rock, snow and vegetation.
- [Exposed stone](terrain.md#exposed-stone) follows outcrop joints.
  Near rock shelves keep a stable crest and carry fine relief in shading.
  Loose boulders limit their exposed area as the mesh gets coarser.
  [Distant slopes](terrain.md#distant-slopes) retain the lighting of
  terrain folds up to 128 m across through the surface material.
- Done on 5 November: [regions](terrain-regions.md) (step 1 of the
  constrained-generation roadmap), [zones and footprints](terrain-zones.md)
  (step 2), [world overrides](world-overrides.md) (step 3, CPU only).
- Ditches, streams and rivers keep their share of water at every LOD
  (`Sample::film`); ditches are also drawn per pixel up close.
- Swiss valleys have glacial lakes and boulder-strewn rivers. The arboretum
  enables [water optics](water.md) by default, including displaced waves,
  slope-dependent currents, wakes around rocks, refraction and caustics.
  F7 and F8 visit the river and lake in Swiss seed 115. R throws a stone.
  Sideways streams use the same wave response for boulders and tyre wakes.
  Collateral Damage uses it on the sea at East Docks, with `fx.water` for hull
  wash, rotor wash and impacts. Other procedural terrain scenes opt in with
  `Lighting::water` or `KERN_WATER=1`. Mac validation and a choice of water
  colour per region remain open.
- `terrain_fly --town` builds buildings (`GeometryCategory::Structures`) on
  zoned plots.
- **Next:** step 4, hierarchical GPU placement (with a GPU id table for
  overrides). **Open:** the far painted forest and its colour ignore regions,
  zones and overrides; streams and rivers are still drawn per vertex (only
  ditches per pixel); Sideways and SpaceRacer do not use regions. GPU parity
  for regions and zones has been checked on lavapipe only, not on real
  hardware.

## Vegetation (trees and grass)

Owned by the foliage work; its working checklist is
[vegetation-architecture.md](vegetation-architecture.md).

- **[Vehicle tracks in the GPU meadow](vegetation-architecture.md#vehicle-tracks-in-the-gpu-meadow).**
  Cars in desktop and browser Sideways and nearby Luau vehicles press the grass down
  under the chassis and part the blades at the edges. Trails recover over
  1.25 seconds of simulation time. All split views share the same tracks.
- **Baked woodland.** Sideways defaults to `cards`. It shares six forms each of Jeffrey pine, Norway spruce, silver birch and English oak with Space Racer and Collateral Damage. In the full Luau renderer and Sideways, Warp Vegetation derives main and side branch joints from the baked wood. Baked trees and the live GPU forest use two frequencies per branch, set by reach, stiffness, joint phase and planting position. Standard leaves and needles flutter around individual bases at 2.6 to 4.3 Hz. The Luau phone preset and forward rendering keep the rest pose. Both source levels use open foliage and procedural bark. Low and medium graphics add [fitted strips](vegetation-architecture.md#distant-tree-strips) for distant baked trees in textured renderers. The two side views follow the crown profile and share an atlas and a 24-triangle budget with a fitted overhead crown. Masks thin out at grazing angles in camera and shadow passes. A [shared tree shadow map](rendering.md#sun-shadows) keeps distant shadows in the full renderer when no stage or live forest map is configured. See the [shared baker](vegetation-architecture.md#baking-species-for-a-fixed-forest) and [Sideways forest modes](../../games/sideways/README.md#tree-species).
- **Native vegetation without TAA.** The arboretum enables
  `Scene::spatial_vegetation_aa` for full-footprint foliage masks and
  four-sample coverage of windswept grass when temporal reconstruction
  is off. Automatic forests in `terrain_fly` suppress isolated speckles
  around visible branches and voxels while preserving narrow silhouettes,
  even with grass disabled. Other scenes opt in. Fine leaves can look
  softer and some shimmer remains in motion.
  See [native vegetation costs](log/2026-12-22-vegetation-spatial-aa.md),
  [tree motion](log/2026-12-23-tree-motion.md) and
  [filtering gaps in moving crowns](log/2026-12-23-tree-coverage.md).
- **Opt-in card forest.** `KERN_FOREST_CARDS=1` draws the forest of `terrain_fly` and Rotorwash as [baked card trees](vegetation-architecture.md#the-streaming-forest-as-baked-cards) without the GPU forest, in about half the frame time ([numbers](log/2026-12-25-card-forest-timing-and-needle-shade.md)). Open: headset timing, GPU time with shrubs, treetops in the shadow of a far ridge, use beside a meadow.
- **Opt-in tree inspection.** [Terrain Fly's arboretum](vegetation-architecture.md#flying-through-the-arboretum) has F12 controls for four species, three ages, season, wind, detail and ground vegetation. The normal profile uses articulated mesh branches and voxel levels baked from the same trees. Low uses cards and strips. Streamed mesh trees retain their motion history. The desktop GPU cut and **Stroken** fade into the terrain every frame. Distant crowns use the trees' own side and overhead masks. Eye and sun projections use the planted elevations of both the streamed forest and the fixed grove. The sun pass preserves narrow trunk shadows. Close oak and birch leaves use curved two-sided blades. Leaf meshes and voxels share a directional sky response. The far forest uses the sun direction and overhead cover for lighting. Under slot pressure, retained branches and large streamed crowns entering view share priority. The GPU forest can preload fitting catalogs. Dense camera cuts retain fine voxels under mesh budget pressure and use narrow strips for resolved stems. Directional voxel footprints follow resolved twigs and leaves. Small joint rotations fade with projected travel independently of the geometry cut. Nearby branches retain mesh detail through small fluctuations in the error threshold. Streamed crowns resolve in groups. Leaf meshes and voxels share local sky sampling and bounded near shadow offsets. The automatic forest pairs distant crown projections and camera voxels per pixel. The meadow approaches the ground's blade pigment as it fades from 12 to 36 m, including camera height. Past the blades, the terrain material shades clumps and the shadows they cast on one another. Shrubs and flowers stay full size through the grass range and taper farther out at distances that vary by plant. High winds bend trunks more strongly in the shared renderer.
- **Default in `terrain_fly`:** one GPU route for trees and terrain grass:
  shared assemblies, a Nanite-style error-driven GPU cut (each root refines
  until its error is under the pixel target; when slots or splats run out the
  GPU loosens the camera and shadow targets separately), bounded source and
  voxel paging (256 MiB voxel cache, fitted to the device binding limit,
  pages streamed most urgent first), shared poses and a shadow tile cache.
  65536 branch slots by default. Ordinary flights use camera-relative
  tree and shrub fades with extra roots loaded around the visible area.
  The terrain projects the distant trees and their shadows from the
  same spots and respects the regional snow line. Ordinary single-biome
  recipe forests use species silhouettes and a moving grid of root heights for
  [distant trees and their shadows](vegetation-architecture.md#moving-through-a-procedural-forest).
  The desktop arboretum checks the slope across each tree's footprint.
  Tapered crown groups retain relief, parallax and shadows after the
  individual tree masks fade. Distant crowns still need a terrain surface
  behind them and cannot change the skyline.
  Grass cells fade with eye distance into terrain with matching pigment
  and directional tuft shading. Recipe trunks use smooth normals and
  procedural bark. Sub-pixel camera splats are thinned by area (kept with
  probability = disc area, drawn larger), and splat booking is calibrated
  against the splats the raster stored last frame. No CPU near-tree pool.
  `KERN_FOLIAGE_CUT=budget` restores the old budgeted admission.
- **Measured** (6 November evening, RTX 5070 Ti, Vulkan): lowland+grass 720p
  12.2 ms GPU (27.1 ms this morning); render suite at 1440p after streaming
  settles: near 18.7, forest 23.2, hill 17.9, flight 18.2 ms, every voxel
  splat 1 to 2 px, largest cell under 2 px, 0 missing records.
- **Open:** cost (vegetation is far over its 3.5 ms share at 4K/four views:
  selection, voxel splat walking and occluder cull grow with branch slots);
  the first 2 to 4 s after a jump still show coarse balls while pages stream;
  from high up the default style overflows the shadow splat budget and the
  sharp shadow ends in a ring at 1.5 km (`Renderer::set_shadow_reach`); the
  painted far forest past the trees has stepped stand edges; a darker wedge
  of grass-on-grass shadow in the near ground cover. Games (Sideways) still
  use their own meadow path.
- Distant trees freeze to their rest pose between 60 and 90 m
  (`KERN_WIND_FREEZE`), so they match cached sun shadows.

## Shadows and lighting

- Physical units (lux, EV100, nits), procedural atmosphere with multiple
  scattering, height fog with a finite-distance aerosol layer, irradiance
  volumes for interiors, opt-in [volumetric light](volumetric-light.md).
- Opt-in [froxel fog](volumetric-light.md#froxel-fog) (`Lighting::froxel_fog`):
  a medium in a camera froxel grid lit by every shadowed clustered light, the
  sun and the irradiance volume, applied in shade. With native rendering
  and TAA off, both fog and moving-light diffuse bounce use spatial filtering
  within one frame. Glass reads the fog at its own depth. Reflection probe captures
  march it along their rays.
- Luau spotlights can mount on a world entity. Their beams and shadow maps follow its interpolated position and rotation between simulation ticks. [Luau lights](warp-cli.md#functions)
- Luau games can opt into four independently streamed room bakes, shadowed ceiling panels and per-room reflections. [Streamed lighting](interior-light.md#streamed-ground-floors-in-luau)
- Opt-in live reflection probes for rooms ([dynamic-gi.md](dynamic-gi.md#reflection-probes),
  `Renderer::set_reflection_probes`): one box per room, captured by the
  renderer a cube face per frame, box-projected where screen-space
  reflections miss. Doors and lamps show in them within four frames.
- Opt-in live first bounce of moving lights ([reflective shadow maps](interior-light.md#live-bounce-of-moving-lights),
  `ClusteredLight::with_bounce`): a flashlight or swinging lamp lights the
  room around what it hits, tested against a voxel grid of the scene so it
  stays out of other rooms, past a shut 4 cm door too.
- Opt-in [aerial perspective and volumetric clouds](atmosphere.md#aerial-perspective-and-clouds-lightingsky_volume)
  (`Lighting::sky_volume`, on in `terrain_fly`): froxel aerial perspective
  from the sky bake's LUTs, one raymarched cumulus layer with varying
  billow heights and cloud shadows.
  Open: sky from altitude, clouds in skylight and reflections, real-GPU cost.
- [Traced reflections](dynamic-gi.md) (default on, also without TAA): glossy
  surfaces reflect what the frame shows, traced through the depth buffer
  and lit by last frame's image. Open: off-screen hits (terrain surface
  cache), dynamic diffuse bounce (world probes), trees in the trace, grain
  on the inside of the swinging pendant's shade: with the reflector's
  motion in the temporal pass 0.90 against 0.60 for 96 frames averaged
  (fog off); next: temporal moments per pixel (SVGF) for the box instead
  of this frame's noisy 3x3, then more reuse samples where few rays hit
  ([log](log/2026-11-14-shade-grain-ssr.md)).
- **Split full shade pass** (native default, [plan](shade-split-plan.md)):
  material, sun shadow with contact/SSAO, then light as three kernels
  (`KERN_SPLIT_FULL_SHADE`). Growing Guns FULL 1440p on an M5 Pro: GPU
  median 20.2 to 18.1 ms, p95 32.4 to 24.8 ms. The browser splits
  too (`?split_shade=0` turns it off), also in scenes with cars, terrain,
  grass, tracks or meadow (`KERN_SPLIT_CLASSES`), and natively those split
  as well (Collateral Damage with four players in 4K: 16.3 to 14.4 ms), with
  ambient occlusion at half resolution (`KERN_HALF_AO`, 0.4 to 0.6 ms). With
  `KERN_SPLIT_UNLIT` (default)
  frames without local lights run the split too and the unsplit `shade`
  is made only on demand.
- **Static/dynamic sun split** (`Graphics::still_sun_guard_m`: Space Racer, and
  Sideways, where it takes 2.8 ms off a 4K frame): retains GPU source and voxel tree
  casters; exact split/full depth oracle covers still, wind, removal and
  restoration. The next map is drawn ahead in quarters, so driving never
  draws a whole one in a single frame (`KERN_STILL_SUN_STRIPS`). Does not yet skip forest cull/splat work on unchanged pages.
- Sun shadows: dynamic near maps (180 m reach), a camera-independent cached
  sun map for stage scenes (`Scene::stage_sun`) and a camera-anchored far map
  for streamed GPU-forest worlds, plus the forest's shadow tile cache.
- [Automatic exposure and HDR output](hdr-and-exposure.md) (5 November): both
  opt-in. **Open:** a visual check on a Windows HDR and a macOS EDR screen
  before turning them on by default; Sideways' own presenter is SDR only; no
  HDR10/PQ metadata.
- **One sun shadow system** (on by default since 9 November, `KERN_SUN_CLIPMAP=0` for the old maps): eight
  cached, scrolling clipmap levels per view (24 m to 3 km; first level
  grows with height) replace the
  shared and far maps in GPU-forest worlds and, with `Scene::sun_clipmap`, in
  the card forest; one caster history marks damaged
  tiles in every level. **Open:** at 516 m up the clipmap's voxel splats
  cost about 1 ms more than the old maps and hit a refinement limit
  (Mancave, [log](log/2026-11-08-sun-clipmap.md)); Sideways (stage scenes, `far_sun`) and the paged
  foliage sun still use their own maps; a forest stream update dirties 1,200
  to 1,500 tiles in a level at once (20 to 24 ms frames in a 40 m/s flight,
  [log](log/2026-12-02-forest-flight-frame-times.md)).
- [Skin and hair](skin-and-hair.md) (8 November): `SKIN` and `HAIR` material
  flags in the shade pass (wrapped red-shifted diffuse, light through thin
  parts from the sun shadow map, two-lobe skin specular; strand highlights
  for hair). Growing Guns applies the skin material to its Warp Humans. **Open:** screen-space skin diffusion.

## Games

Native Luau games can opt into [versioned, schema-validated local storage](storage.md).

[Chopper Duo](../../games/rotorwash/README.md) is a two-seat helicopter sim on the `terrain_fly` landscape: a cold start by clickable cockpit switches, a flight model with ground effect and SAS, moving-map MFDs, split-screen pilot and gunner, and a story of a first flight that teaches both seats (The New Machine, captions only) and three missions (Hold Fire, Road Home and The Pass) plus three standalone sorties. The crew, Command, ground team and driver share a voiced radio channel. The AI calls out contacts by clock direction. It embeds `terrain_fly` as a module through `Fly::pads`, `Fly::scene_extra` and `Fly::views`. Both cockpits are generated: modelled parts, baked paint and printed switch plates from `data/cockpit.luau`. An AI crew plays the empty seat; the gunner has a TADS sight with day, night vision and thermal pictures (`ViewLook` tint and contrast). It runs in a PC headset with `--vr` (OpenXR, `warp_xr::run_desktop`), first played on a Quest 2 through Virtual Desktop on 2026-12-24; 90 frames a second there is open, as is online co-op.

Luau folder games support local library imports and dependency-aware hot reload ([guide](warp-cli.md#local-libraries)). Games can opt into [player mod data](mods.md#passing-content-to-a-luau-game) through the `mod_content` hook. [Hollowhearth](../../games/hollowhearth/MODS.md) accepts Luau registrations for shared charms, neighbours, quests, surface biomes and optional guardian fights. Terrain changes take effect in a new round.

Luau games can run a side-view falling-sand world with cell collision, lighting and chunk meshes. The optional paper rendering gives fire and gas a torn edge and shapes liquid into thin sheets and pool rims. `cells.sheets` carries individual strips with the local current. Hollowhearth uses these for painted cardboard water, with a Tab toggle for crinkled plastic that refracts the procedural cave wall. One to four local Keepers share the Hearth and a supply store. The Make book shows the recipes and ingredients as cutouts, drawn with `hud.polygon`. Its [Gear page](../../games/hollowhearth/README.md#personal-gear) lets each Keeper wear one of twelve hats and one of six pins. Blade combos, airborne archery, wand echoes and autonomous bees develop over three ranks as the party discovers sites and wins guardian fights. Keepers can craft a Spool hook for swinging and reeling, then add hinged Kite wings for short flights. Each pick stroke moves the cutout puppet and plays a material-specific sound on contact. Jumping, landing, rolling, crafting and building also have synchronized sound effects. The camera splits when they separate and rejoins when they gather. They can extend the house, rest in a Room, recall at dusk, rescue each other and protect the fire from nightly ember moths. Seeded trails and climbable wells connect eight discoverable sites. Each combines destructible platforms, a local wand, a painted set and a two-phase marionette fight. The party records discoveries and victories on a folded field guide. Its journal tracks six errands for Bram, Pip and Lumi. Each neighbour gives the party a wearable item that improves through a second errand and practice. Conversations use a separate view so the other Keepers can keep playing. [Cells](warp-cli.md#cells) · [Hollowhearth](../../games/hollowhearth/README.md)

Luau entities can follow a parent, and native games can resolve named model sockets ([parenting](parenting.md)).

Luau games can generate [multi-level buildings](building.md) from joined
and cut footprints with shared walls. Walkers opt into stair climbing with
`step_height`. [Borgo del Sole](../../games/hill-town/README.md) exercises
tapered plots, an archway and a partial upper floor. Collateral Damage streams
homes, offices and industrial interiors according to their district and use.
In Old Town, winding lanes and two squares connect 28 properties across four former blocks.
Both games use [batched masonry](kit.md#kitmasonry) for architectural details.

- **Sideways** (rally) uses the shared Rust race simulation and Warp renderer on Windows and in the WebGPU Game Room. [Mixed-surface stages](../../games/sideways/README.md#reading-the-stage) link forest bends, hillside switchbacks and open farmland. Gravel, dirt, asphalt and muddy fords affect both tyre grip and the AI speed plan. Each local driver has a chase view. Two drivers can share a keyboard in the browser, including joining a solo stage in progress. [Browser build](../../games/sideways/README.md#play-in-a-browser).
- **[Collateral Damage](../../games/warp-theft-auto/README.md)** runs one to four split-screen players in a seeded city with shared cars, two-seat Apache helicopters, delivery contracts, a day clock and 72 enterable ground floors. Fresh rounds start in Meridian Tower's police station. Read the pinned notes for a bank pursuit or air support, patrol the streets for calls, or accept an undercover assignment. The lift takes players to a voiced scene with three fitted Warp Humans on floor 13 and on to the roof. Street lighting follows the day cycle. Shared damage changes roof contacts, closes rooms and shuts down the affected shop’s lights. Two local players can board the same aircraft as pilot and gunner, each with a controller and a separate view. The GPU shows up to three simplified occupants behind distant ground-floor windows and tracks which have fled or fallen. Procedural masonry and inset window frames have a low-detail material option. Each viewport blends into the furnished room as a walker approaches. Detailed collision, residents and architectural lighting stream around pedestrians. The parks use the native GPU meadow through the Luau `grass.set` API for planted areas and paved cutouts. A seeded layer of native volumetric clouds drifts over all four views and casts moving shadows on the city and its grass. Its sedan, sports coupe and estate use named handling profiles on the same suspension, tyre and drivetrain solver as Sideways. Each model has its own synthesized engine and exhaust. The West Cape Luau layout can be edited from the F2 browser editor during a round. The road mesh, heightfield, grip, minimap and anchored rally objectives follow the edit. A 907 m gravel stage crosses the hills of Mariner Wood. The phone preset uses fewer foliage cards for the same specimens. The standard woodland adds fern and rosette clusters above the moss and leaf litter. Both detail levels use the same trunk collisions. Walkers and wheels share the triangulated ground registered by Luau with `world.heightfield`, and tyres sample the grip of each road. Players can edit and run Luau stories from inside the browser playtest, including a passenger run, a checkpoint race and an arcade contract. World-space markers follow their moving actors and mark the crossing radius of each checkpoint. Each on-foot seat can shoot pedestrians, interior occupants and story characters. Shared hit detection includes distant street residents and awards contract progress to the crew. Hits use ragdolls and effects adapted from Growing Guns. Distant residents share seeded outfits with their fitted actors, and the sedan’s chassis can catch individual ragdoll limbs. Falling Luau Warp Humans briefly flex their hips, knees and arms under the joints’ torque limits. [Measurements and matched office captures](log/2026-11-22-port-meridian-stories.md)
- **Growing Guns** (arena shooter): a port of the Godot game; its README's
  status tables say how far the port is. Native Quest build (OpenXR) is
  experimental: about 107 fps average at full eye resolution and 120 Hz, not a
  stable 120 ([native Quest](quest-native.md)).
- **SpaceRacer:** playable native development port with Luau rules; visual
  and content parity in progress.
- **Spellstorm** has layered combat animation for all 29 enemy kits, six
  distinct boss courts and separate Low and Ultra effect budgets. See the
  [visual guide](../../games/spellstorm/docs/visuals.md) and
  [effects guide](../../games/spellstorm/docs/effects.md). Low still needs
  performance measurements on integrated graphics.
- Splitscreen Club's **Game Room** lobby is being ported.
- **Browser Game Room.** [Automatic graphics](graphics-tiers.md) uses adapter information and sustained frame timings to choose a supported preset for the next game. The room prepares Up Next automatically. Files can download during play. Synchronous scene work still needs time in the room. A parked game can resume between avatar fits. The [local playtest build](browser.md#up-next-and-local-playtests) includes Spellstorm audio and local F4 storage on loopback. Browser freezes report silently when telemetry is enabled.
- **Loading progress.** Hosts measure steps and renderer sections, learn cold and warm timings and report per game, step and GPU ([loading progress](loading-progress.md)). The browser shows activity for steps of unknown duration and counts work when the total is known.
- **Downhill Rush:** the Godot game ported to Luau (`games/downhill-rush`):
  playable with bots, all five landscapes; checked on the RTX 5070 Ti
  (10.0 to 11.4 ms GPU at 4K, desert 8.8) and a Xiaomi 15 (low tier, 60 fps at
  1080 lines, 7 to 8 ms GPU, dips in busy scenes); not on a Quest; synth sound, recordings being picked.
  Its HUD stickers are tilted and animated with `hud.tilt` (any Luau game
  can turn and scale boxes, circles and text).
  Mountains mix seventeen kinds of section (forks, a ridge, one huge ramp,
  traverses, wooden features, a village, falling rock, herds) and have
  weather (clear, fog, rain, dusk); the new parts are checked headless and
  with bots only, not yet played by a person or timed on a GPU.
- **Bombing Bugs:** the Godot game ported to Luau (`games/bombing-bugs`):
  playable with bots, all five gardens, the power-ups, curses, gloats and
  the winner's close-up; synth sound; a lush lawn, an earth bank and rippled
  sand round the pit. Checked headless and on lavapipe only,
  not yet played by a person or timed on a GPU.
- Luau-only games (`hello-warp`, `neon-siege`, `neon-trails`,
  `stack-together`, `downhill-rush`, `bombing-bugs`) run with the
  [`warp` executable](warp-cli.md).

## Platforms

- Windows/Vulkan with an RTX 5070 Ti and DLSS is the main measurement
  machine; macOS (Metal, M5 Pro) is used for interactive work. On Metal a
  fullscreen window in another Space is not presented, so use headless GPU
  pass times there.
- Browser (wasm32, WebGPU): `terrain_fly` builds for the browser
  (`engine/tools/build-web.py`) as a prototype that loads and runs its
  frame loop in Chrome. The cull shader compiles there now; a drawn frame
  is not confirmed yet. No threads, gamepads, F10 menu or
  HDR; trees are opt-in (`?trees=1`) because they are cooked at every load
  ([Running in a browser](browser.md)). Without trees the full renderer
  fits the engine rule of 8 storage buffers per shader stage but needs 21
  sampled textures (spec minimum 16); trees still need more than 8 storage
  buffers in three voxel forest layouts (the rest of the GPU forest fits 8).
  Below that a portable renderer draws terrain and sky only
  (`render::portable`).
- Phones and tablets (Android host, Vulkan): three [graphics tiers](graphics-tiers.md).
  The Android host defaults to `KERN_FORWARD=auto`: the low tier (one forward
  pass; sun shadows only in a game that asks for them) for the Game Room, Spellstorm, Dead Miles and Space Racer's
  city and desert; scenes with crowds, foliage or terrain (Collateral Damage,
  Space Racer's forest) stay on the medium tier. A low-tier renderer makes
  only the pipelines its forward frame draws with, for its one output format
  (about 10 instead of 50 to 60); motion blur, depth of field, upscaling and
  GPU particles are off there ([log](log/2026-12-10-low-tier-pipelines.md)). Tab S9+: Game
  Room 60 to ~116 fps
  ([log](log/2026-11-25-low-tier-tablet.md)).
- The cloud container has no GPU: Mesa lavapipe runs GPU tests in software.
  It proves correctness, not performance.
