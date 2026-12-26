# Rendering overview

The `render` crate is the largest part of Warp (about 50,000 lines, more
than half of it vegetation). This page is a map of what exists and how a
frame is built. [Status](status.md) says what is open,
[renderer switches](renderer-switches.md) lists the `KERN_*` A/B switches,
and the measurements and dead ends are in the [development log](log/README.md).

## Shape of a frame

- **Headless by design.** The renderer draws into textures and reads them
  back. A window is only the `app` crate presenting one of those textures.
  The same path runs on a desktop GPU and on a CPU rasteriser.
- **Cluster geometry with LOD.** Every mesh becomes clusters of up to 128
  triangles in a LOD DAG (meshoptimizer's clusterlod). Groups are
  simplified with locked borders, so any cut through the DAG is crack-free.
  A cluster is drawn when its own error projects to at most a pixel and its
  coarser replacement would project to more (`cluster.rs`).
- **GPU culling and selection.** Culling and LOD selection run per cluster
  on the GPU (`cull.wgsl`). Clusters are sorted into size buckets.
- **Occlusion culling for every category** (`occlusion.rs`). History first,
  in two phases: clusters visible last frame draw first and build a depth
  pyramid; the rest are tested against it and only drawn if they show. A
  probe re-checks hidden clusters every 4 frames. The GPU forest is also
  tested before its selection, against the depth of rigid opaque geometry
  only (terrain, buildings, cars; not deforming or see-through materials),
  so a forest behind a wall is not selected at all.
- **Opaque before masked.** Opaque clusters raster through a fragment stage
  without `discard`, so they keep early depth testing; alpha-tested clusters
  (masked materials, fading grass cards) draw after them through the
  alpha-cut pipeline. A game mask or bounded draws (Quest) use the single
  pipeline.
- **Visibility buffer, compute shading.** Clusters raster into a visibility
  buffer; the main shade pass lights each pixel once, in compute, in HDR
  (`shaders/shade.wgsl`).
- **Shader specialisation.** The shade pipeline compiles only the paths the
  scene's materials and resources can reach (`shade_features.rs`); images
  are pixel-identical to compiling everything. Give a new kind of material
  in `object_material` its own `FEATURE_*` too: code no pixel reaches still
  takes registers from every pixel. A pipeline cache shortens
  later starts. Each pipeline of the shade module gets only the override
  constants its entry point can read (naga's compaction to that entry,
  `shaders::GameFree::constants`), so kernels such as classify, the sky
  transmittance bake and the RSM filters have the same key in every game.
  In a browser and with the compact shade (`KERN_SHADE_PROFILES`), the
  feature constants are rounded up to the fixed profile `base`
  (foliage, irradiance volume, skin and hair: the room and every Luau game)
  where the scene fits in it, so games with slightly different scenes share
  the room's shade kernels at the price of a bigger kernel; a scene with
  cars, tyre tracks, terrain or grass keeps its exact set;
  the native full shade keeps the exact, leanest set.
- **Reconstruction and output.** Temporal anti-aliasing, or upscaling from a
  lower render resolution: Warp's portable temporal upscaler on every GPU
  (`temporal-*` modes) or DLSS (the `dlss` cargo feature), both fed by
  motion vectors that cover skinning and wind
  ([temporal upscaling](temporal-upscaling.md)). Then subtle bloom and AgX
  tone mapping. Native TAA jitters the subpixel sample position while
  masked leaves retain their configured alpha contour across frames. A requested
  mode never falls back silently to another path.
- **Split screen.** `render::split_rects` lays out up to four views; one
  call renders all of them into one output, sharing work such as skinning
  and wind.
- **HUD.** Shapes, text (glyphon) and pictures in a draw list, drawn in
  every view and in headless captures. Barlow and Barlow Condensed ship as
  the default fonts.
- **Runtime pictures.** `render::picture::decode` turns PNG, JPEG, WebP and
  SVG bytes (sniffed by content, bounded) into RGBA; `HudRenderer::set_image`
  uploads one under a `HudImage` id (mipmapped linear, or nearest for pixel
  art) and `HudDrawList::image` draws it with a uv rectangle (negative to
  mirror) and a tint. Uploading needs no renderer rebuild.
- **Screens in the world.** `Scene::add_screen_texture` reserves an albedo
  layer; `screen::Screen::draw` renders a HUD list (2048 square) into it
  and rebuilds its mips on the GPU, after the renderer exists. Put it on
  `primitives::quad` (uv top-left is the list's top-left) with an EMISSIVE
  material for a glowing TV, or a plain one for a printed sign or cover.
- **Sprites.** `Renderer::set_sprites` draws textured quads (billboards
  that turn to each camera, or fixed axes) in HDR after reconstruction:
  pixel art stays crisp, the opaque scene's depth hides them, back to
  front per view. Images come from `set_sprite_image` (pictures, nearest or
  mipmapped) or `set_sprite_texture` with a `sprites::Canvas` (a HUD list
  drawn offscreen: name tags, 3D text, button prompts). Colour is radiance;
  `sprites::irradiance` lights a sprite from the scene's local lights.
  `Sprite.depth_test` defaults to `DepthTest::Fragment`. Optical halos can use
  `DepthTest::Source`: test visibility at the sprite centre, then spread the
  glow over nearby surfaces without slicing the quad against their depth.
  A hidden source still hides the whole halo. Keep normal geometry/particles
  on fragment depth; pair optical halos with `Facing::Screen`.
  `Scene.graphics.sharp_sprites` composes these effects after world motion blur,
  before bloom/tonemapping. This avoids using the background's velocity for
  electrical arcs and tracers; it also leaves exhaust/particle composition sharp.
  The default order is unchanged for other games.

- **Layered terrain.** The five-layer terrain material uses UV.x for
  distance from the road edge in metres. UV.y runs from 1 to 2 for
  rock and soil (one plus the up component of the broad terrain normal).
  Leave it at zero to use the vertex normal. On level ground, extending
  the value from 2 to 3 adds damp gravel and darkens the bed toward
  saturation. The game samples water levels while building terrain, so
  the shoreline needs no separate decal. World-space erosion, bedding
  and fine grit share their coordinates across chunk boundaries.

- **Blended surfaces and refraction.** Materials given
  `Scene::set_material_blend` (glass, decals) or `set_material_additive`
  skip the visibility buffer and draw afterwards in a small forward pass
  (`transparency.rs`, `shaders/transparency.wgsl`), sorted back to front per
  view, lit with the same sun, sky and shadow code as opaque pixels.
  `Scene::set_material_water` uses an untextured tint and two per-vertex
  values. UV.x is signed depth above the bed in metres. UV.y is coverage
  from zero at an open bank or endpoint to one inside. Put the current
  in the raw vertex normal as `[vx, -1, vz]` in metres per second. A
  horizontal unit normal gives a default 0.7 m/s drift. An upward normal
  gives open water. Set `Lighting::time` to interpolated seconds. Use a
  fine grid where the surface should move, for example 0.4 m at a ford.
  Register up to 32 static rocks with `Scene::add_water_obstacle` using
  world coordinates at the waterline and a horizontal radius in metres.
  Grazing angles retain the reflection while the bed stays visible in
  the shallows. See [water](water.md) for the wave and contact model.
  For wakes, sample each moving water contact with `water::Wakes::disturb`
  using a stable source ID, the world-space point on the surface, simulation
  time in seconds and energy from zero to one. Expire old samples at each
  tick and clear on stage changes. Call `Renderer::set_water_wakes` once
  per frame at interpolated presentation time. Up to 32 short segments
  share the scene table across all views. Each fades within 0.9 seconds.
  `Scene::set_material_refraction` adds a `Refraction` (index of
  refraction and thickness: `Refraction::WINDOW` for a 4 mm pane,
  `Refraction::SOLID` for a solid reaching the background). With refraction
  on (`Scene::graphics.refraction` or `KERN_REFRACTION=1`, off by default
  until checked on a real GPU), a view with refracting glass first finds
  the nearest refracting surface per pixel (a depth-only draw over a copy
  of the opaque depth), draws the glass behind it, copies the HDR, then
  draws that surface over the copy, bent, and finally the glass in front.
  The copies, the opaque depth (a read-only attachment) and the front depth
  are an optional fourth bind group with no storage buffers; the phase is
  in the top bits of each sorted entry, so it stays one pipeline. A pane
  bends the ray through its thickness and lets it out parallel; a solid
  bends it once to the background (its inside faces are not drawn). Light
  through the glass loses its Fresnel reflection, takes the glass's hue and
  blurs with roughness; the reflection is kept whole. Only the nearest
  refracting surface bends: glass behind it moves with the background but
  does not bend again. A view without refracting glass draws in one pass.
  Not refracted: whatever lies beyond the screen edge (clamped) and anything
  in front of the glass (falls back to the straight view).
  `refraction_probe` renders a glass ball, slab and pane, also split screen,
  with it off and on.

## Light

### Sun shadows

The sun is shadowed by depth maps that every representation (source
geometry, voxel splats, proxies) casts into:

- **Clipmap levels** around each camera (`KERN_SUN_LEVELS`, 4 by default):
  2048-texel maps in one depth array, level k covering 24 m times 2^k, so a
  texel spans about the same share of the screen at every distance. Shading
  takes the finest level that covers a point and blends finer partial levels
  over it. Outer levels redraw on a stagger (`KERN_SUN_STAGGER`): every
  second, fourth or eighth frame, each view on its own count so that split
  screen spreads them. With the separate shared map below, the outermost levels
  stop where that map is about as sharp and reaches as far: normally the levels
  of 96 and 192 m (`levels_finer_than_shared` in frame.rs; scenes with people end at 48 m
  and lose none). They come back when
  players drive apart, because the shared map then grows. With `Graphics::shadows_follow_movers`
  (on in every Luau game) a level also redraws on any frame in which a
  shadow caster moved inside it, so the shadow of a rider or a car far from
  the camera stays under it instead of trailing up to eight frames behind.
  With three or more views the levels past 12 m take turns, so a far
  shadow is at most one frame late (`KERN_SUN_MOVERS_EVERY`).
  Rust games leave it off until its cost in their scenes is measured.
  Shadow lists reserve room for the largest possible mesh in every
  mutable slot, including slots already occupied at upload. When levels
  use a separate shared map, shading asks that map only for what stands past the
  top of the levels' sun box (about 400 m up the ray), on both sides of each
  detail transition. Closer casters are in the level itself, sharper.
- **The shared map** (4096 texels, about 180 m around the focus), behind the
  levels. In streamed GPU-forest worlds it is cached: its projection snaps to
  whole texels, so camera movement scrolls the retained depth, and
  `shadow_damage.rs` keeps one history of every caster (source instances and
  voxel trees) and marks the 64 x 64 tiles whose casters changed. Only those
  tiles are cleared and redrawn.
  A scene watched from a camera that zooms (a board, an island) fixes the map
  with `Renderer::set_sun_area(Some((centre, radius)))`, in Luau
  `light.set{shadow_area = {at = centre, radius = 170}}`: every shadow in the
  radius then stays the same at any camera distance, instead of fading out as
  the map moves off with the camera. Only near levels with finer texels than
  the map still follow the cameras. Keep the radius small: a texel is the
  radius divided by about 1840 (170 m: 9.4 cm). A scene on the one clipmap ignores it.
- Past it, a far map (below) or the coarse canopy transmittance.

Both read their map through a tent four texels wide, in four compare samples
(`shadow_filter`): round, and no wider than the square of nine it replaced.

**One clipmap (default in GPU-forest worlds since 9 November, and in any scene with `Scene::sun_clipmap`; `KERN_SUN_CLIPMAP=0` restores the separate maps).** Eight
levels per view (24 m to 3072 m from the ground) replace the shared map and
the anchored far map. From high up the first level grows with the camera's
height over its lighting focus (`frame.rs` `clipmap_base`: half extent at
least half the height, at most 384 m, kept within a band), so the levels
cover the visible ground instead of texels far below a pixel, and the
outermost reaches past the drawn trees. Views given exactly the same lighting
focus (`set_lighting_focus`: a headset's two eyes, a sight picture beside
them) share one set: the first of them draws it, the others read it. Every level is cached like the shared map: the same caster history marks
damaged tiles in every level (one pass for all maps, `shadow_damage::MAX_MAPS`
slots), projections scroll, and only damaged tiles redraw. Level 0 redraws
every frame; outer levels keep collecting damage between their staggered
redraws and redraw at once when they move. A skinned body that
takes another pose damages the tiles under its bounds (`Damage::posed`), so
characters keep the cache; only strand hair redraws every level whole. What
carries `NO_SHADOW` damages nothing when it moves. With
`Lighting::small_caster_texels` what spans fewer texels than that neither casts
into nor damages levels of over 10 cm a texel (terrain and trees excepted):
hundreds of cars driving through a town otherwise have its houses redrawn in
every far level (Chopper Duo uses 10). In a scene without a GPU forest,
whole-tree wind redraws those levels to 24 m that a swaying tree shades, half
of them in turn each frame (`SwayingCasters`); wider ones keep the pose they
were drawn in. Such a close level is only read within 3 half extents of the
camera along the sun (`near_level_weight`), so trees deep below an aircraft
cost it nothing. There each level also covers 0.75 of its half extent in
full instead of 0.45, which keeps the trees' own shade crisper. A level that
redraws whole there skips the damage mask, so opaque ground needs no fragment
shader. Leaf cards take at most 0.15 m of receiver bias on any level: a full
texel would lift them out of their own tree's shade far away. Where these
levels cover every drawn tree in full, the terrain's own tree shadows
(`far_tree_cast`) are compiled out (`sun_maps_reach_the_trees`). On a translation by whole texels,
accumulated damage moves with the cached depth (a new tile is damaged when
any old tile under it was). Only exposed strips and dirty tiles need fresh
shadows. A new depth range along the same light axis remaps the cached depth
(orthographic depth is linear) and leaves a deferred level deferred. When
the first level changes, every level whose extent is still in the ladder
keeps its depth and pending damage under its new index, and only the level
new to the ladder redraws. A changed sun direction, a fractional-texel move
or another extent requires the full level. The optional map-texel dither
also forces a full redraw on movement with pending damage.
Outer level centres snap to whole tiles
(32 texels: 3 m at level 1, 96 m at level 6). The
outermost level stands in for the shared map in shading (binding 5,
`shadow_view_proj`); past the outermost level the coarse transmittance applies as past the
far map. Levels span the scene's whole sun depth, so shading reads only the
covering level (no extra shared-map tap up the sun ray). A GPU forest branch
slot marks tiles only for what it casts: its voxels as a sun caster of the
shadow cut, its source while not hidden from shadows. The slots the camera
alone uses, and free slots, mark nothing, however often they are reassigned.
`KERN_SUN_DAMAGE_REPORT=1` prints the dirty tiles per level and the changed
casters ([measurements](log/2026-12-02-forest-flight-frame-times.md)).

**Still scenery in the shared map.** `scene.graphics.still_sun_guard_m = 48.0`
keeps the depth of everything that stands still and draws only the moving
casters over a copy each frame. The still part is drawn again when a camera has
travelled that many metres, so the map covers more ground and its texels grow
(180 m of reach: 9.4 to 12.5 cm). That next map is drawn ahead in a second one,
a quarter a frame (`KERN_STILL_SUN_STRIPS`), and swapped in when it is whole, so
driving never draws all of it in one frame; a camera cut or a changed caster
does. It costs 64 MiB more. Use it for a fixed stage whose casters fill the
map in many layers, such as Space Racer's giant leaf-card trees, or a forest
whose trees stand still past `KERN_WIND_FREEZE`'s distance (Sideways, 16 m); not
where most casters sway in the wind, and it has no effect with a GPU forest. Things that
never cast usefully (water, land under it) should carry `NO_SHADOW`: they stretch
the stage-wide far map (`Scene::stage_sun`) and coarsen its texels.

The same split (`KERN_STATIC_SUN_CACHE=1`, also with a GPU forest) includes both
GPU-published source branches and voxel casters. Reserved branch slots stay
in the dynamic candidate list even while their CPU placeholders are empty;
GPU culling evaluates their current contents. Voxel depth is drawn after the
static-depth seed and dynamic source pass. The split is not a world-page
cache: forest culling and voxel-splat generation still run on redraws. Raw
split/full depth is tested for still frames, wind and population changes.


Baked woodland in the visibility-buffer renderer gets a fitted, camera-
independent depth map of the trees when there is no stage, paged or live
forest shadow system. It holds the alpha-tested rest pose in a single
2048 × 2048 layer (16 MiB plus caster buffers) shared by the views.
The renderer recognizes registered tree meshes and the atlas used by
[distant strips](vegetation-architecture.md#distant-tree-strips).
Only slots currently occupied by those trees contribute. Swapping a tree
for a prop removes the old shadow. Moving a prop or changing the camera
does not redraw the layer. The renderer compares daylight against the
last baked direction, allowing a small angular drift that decreases as
the sun approaches the horizon. Terrain and canopy visibility still apply.
Forward rendering skips this map.

Games can set `Scene::stage_sun = true` for a camera-independent sun-shadow
cache of the generated level. It renders source geometry/alpha once before the
first view, fitting the complete static scene (not only vegetation), and shares
one 4096-square depth map across all views. The map adds 64 MiB plus bounded
caster buffers. Live `Slots` ranges register in `Scene::dynamic_instances` and
are excluded even when empty at creation; direct dynamic instance users must
register their ranges before constructing the renderer. Skinning, rigid-part
animation and car categories are excluded too. Nearby moving shadows remain
in the existing dynamic maps. Distant foliage uses its rest pose.

Camera movement, wind and adaptive camera LOD do not rebake this map. A static
source transform, sunlight direction or alpha threshold change does; replacing
the scene for a new seed creates a fresh cache. `KERN_FAR_SUN_SHADOW=0` disables
it for A/B captures. `KERN_FAR_SUN_LOD` controls the bake's fixed source error.
This is direct sun visibility, not baked indirect GI or local-lamp shadows.
Near-map detail transitions and far-map resolution remain finite. The older
experimental `KERN_FAR_SUN_SHADOW=1` opt-in retains its foliage-oriented fit
unless the scene also opts in; paged foliage sun is a mutually exclusive mode. Streamed GPU-forest worlds
(`terrain_fly`) get a camera-anchored far map by default, and the forest has
its own shadow tile cache that only redraws tiles whose casters changed.

### Clustered local lights

Opt-in with `Graphics::clustered_lights` or `KERN_CLUSTERED_LIGHTS=1`
(off by default until checked on more GPUs). `Renderer::set_clustered_lights`
takes up to 1024 lights a frame, each a `LocalLight` (the same model as
`set_local_lights`) with an optional `LightShadow { id, exclude }`. They add
to the headlights and local lights, which still work.

- Binning: a compute pass sorts the lights into a world-space grid of at
  most 16384 roughly cubic cells, fitted around the lights and clipped to
  600 m around the cameras. Each cell keeps its first 62 lights in the
  order given, so put the important ones first. Shade loops over its
  pixel's cell only.
- Shadows: 256-texel tiles in extra layers of the headlights' shadow array
  (`KERN_CLUSTERED_SHADOW_LAYERS`, 4 layers, 64 tiles by default). A spot
  light up to a 120 degree cone takes one tile, anything wider six (a cube).
  The lights nearest a camera, relative to their range, get tiles; the rest
  stay unshadowed (`clustered_light_stats().dropped_shadows`). A tile keeps
  its depth while its light keeps its `id` and does not move: moved lights
  redraw first, then the oldest tiles, at most
  `KERN_CLUSTERED_SHADOW_FACES` (12) a frame, so a caster that moves past a
  still lamp is a few frames late. `exclude` names the lamp's own
  instances. Every light with a `source_radius_m` gets soft shadows from
  its real size: PCSS, an 8-tap blocker search and 16 bilinear compare taps
  over the penumbra (source radius times receiver minus blocker over
  blocker, between 1.5 and 24 texels: a contact shadow is filtered, not
  stepped); a point light keeps a 4-tap filter. A 2 cm flashlight's
  shadow of a door jamb 1 m away on a wall 4 m away is 6 cm soft. The source radius also sizes the specular
  highlight (a sphere light, Karis 2013's representative point); a light
  with a rectangle or disc face integrates it over the face (LTC area
  light). Cookies,
  angular profiles and light faces (the visible panel or bulb, derived from
  the light): see `interior-light.md`.
- Cost: the light records, shadow faces and cells live in the scene tables
  buffer (shade stays at 8 storage buffers); a uniform in bind group 2 holds
  the grid. Off, shade compiles none of it. Grass and opaque surfaces get
  the lights; transparency, volumetric light and the forward renderer do
  not yet.
- Probe: `cargo run --release -p render --example clustered_lights_probe --
  --out DIR` (400 lamps over a plaza of pillars, 24 shadowed).
- Spellstorm turns it on: every lamp, staff, shrine and spell light, lamps
  shadowed. On an RTX 5070 Ti at 2560x1440 the chapel frame went from 5.94
  to 5.54 ms (shade 5.05 to 4.52, shadow tiles 0.13 ms).

### Terrain shadows during camera motion

Procedural terrain selection includes the shadow a patch can cast onto a
nearby receiver. It projects the patch bounds along the sun direction and
compares terrain error with the camera pixel footprint there and the solar
disc footprint at the caster. The view can therefore keep an off-screen
ridge detailed when its shadow crosses a nearby meadow. Cached clipmap
levels accumulate damage across deferred frames and consume it on the
next draw on the same grid.

### Everything else

- Physical units: sun and sky in lux, exposure in EV100, emissive
  materials in nits. `Lighting::default()` is a sunny day.
- Sun shadows, plus shadowed spot lights for headlights; up to 32
  unshadowed point or spot lights per frame (`set_local_lights`), with a
  `falloff` exponent. Opt-in: up to 1024 clustered lights, some shadowed
  (below).
- A procedural atmosphere bake: Rayleigh and aerosol Mie single scattering
  with ozone absorption on a spherical planet, supplying both the
  background and SH9 sky lighting. The renderer adds the solar disc
  and stars separately to the visible sky.
  See [atmosphere](atmosphere.md).
- Set `Scene::sky_backdrop` to paint distant scenery into an HDR panorama
  or a baked atmosphere. Sideways uses this for mountain ridges with
  negligible parallax. The callback receives width, height, linear RGBA
  pixels, sky rotation, horizon colour and world sun direction. Write
  composited RGB and the fraction of open sky in alpha (1 for clear sky,
  0 for an opaque ridge). Alpha masks the solar disc and stars.
  The renderer paints only the upload copy, after sun alignment, exposure,
  reflection limits and diffuse SH integration. The background and
  reflections show the scenery. The source sky and atmosphere tables
  keep their original radiance. With a backdrop the default 256×128
  atmosphere LUT is bilinearly enlarged to 1280×640 before painting.
  For discrete time or weather changes call
  `Renderer::update_sky_with_backdrop(gpu, sky, light, scene.sky_backdrop.as_ref())`.
  `update_sky` and the continuous `update_daylight` stream use the bare sky.
- Indoor light: `irradiance_volume` probes (an ambient cube per grid
  point) reserved with `Scene::reserve_irradiance_volume` and filled with
  `Renderer::set_irradiance_volume`. Inside the grid they replace sky light
  and the outdoor bounce for diffuse ambient and rough reflections, fading
  out over the outer half cell. `irradiance_volume::BoxRoom::bake` bakes them
  on the CPU from boxes (walls, furniture, emissive tubes) and the local
  lights, with shadow rays and any number of bounces; a game can also
  supply its own probes. Use a black sky for a closed room.
- Height fog with a finite-distance aerosol layer.
- Opt-in volumetric light: in-scattering from chosen local lights and
  scatter-only beams, at half resolution after reconstruction
  ([volumetric-light.md](volumetric-light.md)). Off by default.
- `Lighting::gi` marches foliage and terrain volumes for indirect light;
  without foliage or a heightfield the marches are skipped exactly.
  `scene.mark_solid()` adds near-field contact shading for a handful of
  objects.

## Content systems

- **Primitives and models:** `render::primitives` (cube, sphere, capsule,
  hewn blocks, gradient sky), `ClusterMesh::build` for your own meshes,
  glTF through the `assets` crate. A mesh that is skinned keeps its vertices:
  `build_fixed`, or `build_fixed_levels` with coarser triangles for further off.
- **Dynamic objects:** `render::slots::Slots` reserves instances up front;
  add, move, re-mesh and remove at runtime without a renderer rebuild.
  New meshes or materials still need a new renderer.
- **Live in-world screens:** `Scene::add_live_screen_texture(name, source_view,
  aspect)` reserves a shared layer for an `EMISSIVE | LIVE_SCREEN` material.
  After all views finish, the GPU copies the selected view before HUD into
  mip 2 (512 square) and generates smaller mips, at most 30 times per second.
  Displays sample the layer on the next frame.
  Split-view cropping, aspect fitting, gamma conversion and output resize are
  handled by `screen_feed`. The shared GPU pass is reported as `live screens`.
  The texture array still allocates a full layer; only update/sample cost is
  restricted to the smaller mips. First frame and missing source views are black.
  For headless captures render twice to prime the feed. Growing Guns' example
  is `games/growing-guns/scripts/stadium-tv.json`. A game can supply a
  `BroadcastShot` for a live layer. Its camera renders a selected range of the match's
  live spectators and simple depth-tested backdrop triangles into a small texture.
  The sample number controls when the renderer refreshes it. All player views and
  displays share the result. A scene shot uses the same output and draws the
  current clustered geometry with a coarse LOD and a single forward lighting
  pass. The GPU profile reports the whole alternate-camera pass as `TV audience`
  or `TV battle`, separately from the final shared `live screens` blit.
- **Characters:** weighted GPU skinning, evaluated once per frame before
  all views and shadow maps (`skinning.rs`), fed by `assets::skinned`.
- **Effects:** CPU particles on slots (`particles`), explosions with fire,
  smoke, embers, heat shimmer and lights drawn after TAA (`fx`),
  GPU-simulated debris against an occupancy grid (`debris`), exhaust gas
  and backfire, wheel dust and gravel, persistent lit tyre marks.
- **Terrain:** procedural terrain as GPU patches of one height function,
  with water in ditches, streams and rivers at every distance, regions,
  zones and flat plots ([procedural terrain](terrain.md)). Sideways still
  uses its baked terrain mesh, with normals that follow the rendered
  surface and a heightfield for tracing.
- **Vegetation:** in `terrain_fly`, trees and terrain grass share one GPU
  route: assemblies of shared parts, GPU selection of a complete cut per
  frame, bounded source and voxel paging, shared poses and wind
  ([vegetation checklist](vegetation-architecture.md)). Sideways uses its
  procedural meadow and clustered source trees with alpha-tested crowns,
  plus a distant forest. Distant trees freeze to their rest pose between
  60 and 90 m.
  The recipe forest’s baked mesh fits each leaf to its own plane. A thick
  needle cluster also gets a side projection to preserve the crown from
  different camera angles. A flat leaf uses one quad. [Tree measurements](log/2026-11-24-foliage-card-coverage.md)
- **Buildings:** static opaque structures (`GeometryCategory::Structures`)
  occlude like terrain; `terrain_fly --town` puts them on zoned plots.

## Where it stands

The target is four players on one 3840 × 2160 output at 120 FPS (8.33 ms
per frame). Regular game content is at or near it: four native-4K views of
a full Growing Guns match measured about 8.4 to 8.6 ms of GPU time and Space
Racer's city about 9 ms on the RTX 5070 Ti ([status](status.md#target)).
Only the dense vegetation stress cases are far over: the Sideways forest and
meadow route measured about 38 to 44.5 ms with DLSS Quality. That number
describes the vegetation system, not split screen.

The cost in Sideways' forest is dominated by grass source geometry, tree
raster, dynamic sun shadows and shading. In `terrain_fly` much of the forest
cost is GPU selection and shadow work that does not fall when the view is
blocked. The [vegetation checklist](vegetation-architecture.md) has the
current gates and a per-category budget for the 8.33 ms target.

This is not a complete Nanite or virtual shadow map implementation.

## Known gaps

- New meshes or materials need a new renderer (pipeline compiles take
  seconds); reserve slots up front.
- Fixed per-frame work remains for features a scene does not use.
- `frame.rs` still refers to Sideways features in many places.
- The default look is pale without tuning (AgX, physical units).
- Water is a surface in the terrain only (no simulated water); seeing the
  bed through it is opt-in ([water optics](water.md)). Buildings are plain opaque geometry. Indoor light is a baked probe
  grid: no dynamic GI, light leaks through walls thinner than a cell.

## Further reading

- [Status](status.md) and [renderer switches](renderer-switches.md).
- [Procedural terrain](terrain.md) and the
  [vegetation checklist](vegetation-architecture.md).
- [Live render debug panel](debug-ui.md) and
  [native profiling](native-profiling.md).
- [Development log](log/README.md): every iteration with its measurements.
