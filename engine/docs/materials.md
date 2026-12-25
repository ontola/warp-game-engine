# Materials and textures

A material (`render::scene::Material`, 32 bytes on the GPU) is a tint, an
albedo texture layer, roughness, metalness, a repeat scale and flag bits. On
top of that a material can have a material map, weathering layers and, for a
game's own looks, a WGSL surface function. Textures are block compressed
where the device allows it and can stream in after the renderer starts.

None of this adds a GPU binding: material maps are extra layers of the
normal map array, and the per-layer and per-material words live in the scene
tables buffer (`material_maps.rs`). The engine rule of at most 8 storage
buffers per stage ([browser](browser.md)) still holds.

## Thin foliage in glTF

The glTF material boolean `extras.warpThinFoliage` enables reflected and transmitted light for leaves and needles. It defaults to `false`. A masked woody twig can share the same atlas and keep an opaque lighting response. The alpha mask controls the silhouette independently. A cutout spray can represent many needles or leaves with one shading normal. Warp weights its direct solar highlight by the projected area and uses roughness to limit the grazing reflection of the group. The diffuse light transmitted through the leaves keeps its source colour. The same filtering applies to the leaf fraction of a foliage voxel.

For masked thin foliage, the raster pass uses a half-alpha cut and samples a slightly finer mip at oblique angles. Embedded leaf atlases with identical encoded bytes share one texture layer across models when there are no companion normal, metallic-roughness or occlusion maps.

When baking masked foliage into an atlas, call `render::cutout_mips::pad_chart_colour` on each chart, including its gutter, before packing. It copies the nearest covered colour into transparent texels and preserves the alpha mask. This keeps ordinary texture minification from mixing the empty background into distant leaves.

## Procedural bark

Set `"extras": {"warpBark": 0.10}` on an untextured, opaque glTF material
for bark with 10 cm plates. The width is in metres, from 0.01 to 1 inclusive.
The base colour tints the plates. Set `metallicFactor` to zero for wood.
Keep `warpSurface` and `warpThinFoliage` off this material.

In Rust, use `render::scene::BARK_LAYER` and set `scale` to the plate width.
Warp samples grain and relief on the undeformed mesh, using the length of
each transformed axis to keep the pattern in metres. The branch and wind
transforms carry relief normals with the wood.

Bark fades to its mean colour where a pixel covers more than about a fifth of a
plate (gone at four fifths), so far trunks do not speckle and skip the cell
search. The scale is in metres of the placed tree: for trees scaled far beyond
life size, scale the material's plates along.

## Procedural car surfaces

Set `"extras": {"warpCar": {...}}` on an opaque, untextured or textured glTF
material to give it the car surface Sideways uses: clear coat, metallic or
pearl flakes, orange peel, swirl marks, scratches, chips, dust, mud and rust.
`kind` is `paint` (default), `rubber`, `metal`, `chrome` or `plastic`;
`finish` is `solid`, `metallic`, `pearl` or `candy`, with `second` the pearl
or candy colour. The numbers `clearcoat`, `coat_roughness`, `flake`,
`flake_size`, `flake_spread`, `orange_peel`, `chips`, `scratches`, `swirls`,
`fade`, `dust`, `mud`, `rust` and `wetness` match `render::GpuCarMaterial`;
`dirt` is the grime colour, `seed` varies the pattern and `body`
(`[x0, x1, z0, z1]`, metres) and `axles` place the grime around the wheels.
The base colour, roughness and metalness come from the material itself.
Warp rejects unknown keys, a texture-array layer or a non-opaque material.

Paint variants that point at the same buffers and nodes (same `.gltf`
geometry, other materials) load their geometry once: `World` keys models by
that geometry and gives each variant only its own material table.

## Material maps

Each texture layer can carry a material map (`TextureSource::orm`) in glTF's
packing: R ambient occlusion, G roughness, B metalness. Each channel
multiplies the material's own value, so a material with `roughness: 1.0`
takes the map's roughness as it is, and a missing map (or a white texel)
keeps the scalar. Occlusion darkens only sky, bounce and reflections, never
the sun.

Where they come from:

- `Scene::add_texture(x_albedo.jpg)` finds the siblings beside the albedo:
  `x_orm` or `x_arm` (packed), else `x_ao`, `x_rough` and `x_metal`, packed
  into one (`material_map_beside`). Poly Haven names work too:
  `x_diff_1k.jpg` with `x_arm_1k.jpg`, `x_rough_1k.jpg` and
  `x_nor_gl_1k.jpg` (`sibling_map`).
- glTF assets (`assets::gltf`) pack the metallic-roughness and occlusion
  textures of each material, and their factors become the material's
  roughness and metalness.
- In code, set `scene.textures[layer].orm` to any RGBA image, or build one
  from separate channels with `render::scene::pack_material_map`.

uv-mapped and TRIPLANAR materials sample the map (`orm_w`,
`triplanar_orm` in shade.wgsl). The terrain, road, rock and grass paths have
their own surface models and do not read it.

## Weathering layers

`Lighting::wetness` (rain) and `Lighting::snow` (snow cover) are scene
weather, both 0..1. Each material takes them by its `MaterialLayers`
(`Scene::set_material_layers`, or `Renderer::set_material_layers` at
runtime, no new renderer needed):

| Field | Default | Effect |
| --- | --- | --- |
| `wet` | 1 | How wet it gets: darker by `porosity`, a glossy film everywhere, mirror pools on flat ground. |
| `snow` | 1 | Snow on upward faces; more faces as `Lighting::snow` grows. |
| `moss` | 0 | Moss on upward faces broken up by noise, thinner where the material map is occluded. Independent of the weather. |
| `porosity` | 0.5 | 1 darkens like soil or wood when wet, 0 only gets a film like stone or metal. |

Car paint, roads, lava and emissive surfaces never take these layers. The
road-side terrain (TERRAIN without SURFACE) keeps its own wet look, which
also follows `Lighting::wetness`. Sideways' `wet` weather sets wetness 0.85.
Grass blades, the meadow and voxel trees do not take snow or wetness yet.

## A game's own surfaces

A game adds materials without changing the engine through the SURFACE flag:
`render::set_game_surface(source)` supplies `game_surface` (see
`shaders/game_surface.wgsl`), which turns the shading point into albedo,
normal, roughness, metalness and emission; `layer = -2 - kind` tells the
game's surfaces apart. SpaceRacer and Spellstorm use it, and the `warp`
runtime hot reloads it from a game's `surface.wgsl`. Its result then takes
the weathering layers like any other material.

Kernels that cannot reach a hook the game changed are made from a
game-free shade module: the engine's chain with its own `game_surface.wgsl`
and `game_lighting.wgsl`, the same text for every game, so a browser (and
the native pipeline cache) reuses what the room or another game compiled
(`shaders::GameFree`, decided from the WGSL call graph). Always shared:
classify, the sky transmittance bake, fog injection, the RSM gather and
filters, terrain coarse, the compact split's ambient kernel, far grass,
voxel trees and the grass selection. A game that defines its own
`game_glow` or a `lighting.wgsl` keeps its own light kernels: the compact
light and lamps, and the full split's light and terms (and, with
`lighting.wgsl`, its own voxel shade, near grass and full surface kernel).
The kernels that run `game_surface` (`shade`, `shade_simple`,
`shade_compact` and the surface kernels) use the game's module when the
game has its own surface.

### Numbers packed into uvs

A surface that packs colours or weights into a vertex's uv must not unpack
`s.uv0`, `s.uv1` and `s.uv2` itself: the low tier has only the interpolated
uv, in which packed numbers are noise. Define

```wgsl
fn game_corner(kind: u32, uv: vec2<f32>) -> SurfaceCorner {
    return SurfaceCorner(vec4<f32>(unpack(uv.x), uv.y), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
}
```

and read `surface_corner(s).a` to `.d`: the three corners unpacked, then
blended over the triangle. The shade pass does that per pixel, the low tier
in its vertex stage (`forward_corner.wgsl`). Something that is all or nothing
(asphalt, sand) becomes a weight of 0 or 1 to compare with a half. Downhill
Rush, Hexstead and Bombing Bugs do this. A value that is the same on all
three corners may still be read from `s.uv0`.

### The warp_ library

Every game surface, on all three tiers, gets `shaders/surface_lib.wgsl` put in
front of its source (also when the game has no surface.wgsl). Its functions
are pure (no bindings or textures), all start with `warp_`, and a game never
includes or declares it. `uv` and `p` are world metres; `fw` is the pixel
footprint in metres, `max(length(s.dx), length(s.dy))`, so detail fades out
with distance instead of shimmering. The only engine name it reads is
`SURFACE_LOW_DETAIL` (fewer octaves on phones). Do not define your own
`warp_` names or `WarpMat`.

Open water: `shaders/water_surface.wgsl` is put in front the same way.
`warp_water(p, dir, sun, time, fw, depth, bed, deep) -> WarpWater`
(albedo, normal, rough, foam) gives a lake or pond the look of terrain
water: wind waves of three lengths, light refracted to a bed `depth`
metres down and absorbed red first, caustics in clear shallows, a
line of foam at the shore, and glitter: patches about a pixel across each
take one facet of the waves too fine to draw, re-dealt several times a
second, so the sun's path sparkles in the renderer's own sun highlight. Draw it on an opaque plane at the water level
and pass the depth over the bed (SpaceRacer's forest lake reads it from
a texture). Its roughness stays low so the full tier traces the scene's
reflection. On phones (`SURFACE_LOW_DETAIL`) it keeps two swells, two ripple
trains and the glitter, skips the caustics and uses a satin finish,
since the low tier reflects only the blurred sky.

Hashes, `warp_hIO` takes I numbers and returns O numbers, all in 0..1:

- `warp_h11(f32) -> f32`, `warp_h21(vec2) -> f32`, `warp_h31(vec3) -> f32`
- `warp_h12(f32) -> vec2`, `warp_h22(vec2) -> vec2`, `warp_h32(vec3) -> vec2`
- `warp_h13(f32) -> vec3`, `warp_h23(vec2) -> vec3`, `warp_h33(vec3) -> vec3`

Noise and patterns:

- `warp_noise(vec2) -> f32`, `warp_noise3(vec3) -> f32`: smooth value noise, 0..1, one cell per unit.
- `warp_corners(cell) -> vec4`, `warp_cube(cell) -> WarpCube`: `warp_h21` and `warp_h31` at a lattice cell's corners, for about half the sums of separate calls. For noise of your own, such as one that also gives its slope.
- `warp_fade(size, fw) -> f32`: 1 while detail of `size` metres is resolved, 0 once a pixel covers it; multiply fine detail by it.
- `warp_fbm(p, fw) -> f32`: four octaves of noise (two on phones), 0..1, octaves dropped as they get finer than a pixel.
- `warp_noised(vec2) -> vec3`, `warp_fbmd(p, fw) -> vec3`: the same two with their slope in `yz`, per unit of `p`. Use these for bumps: one look-up instead of three height differences.
- `warp_cells(p) -> vec3`: cellular noise, x distance to the nearest centre, y gap to the second nearest (0 on an edge), z a number per cell.
- `warp_near(p) -> WarpNear`: the same search, giving the way to the two nearest centres (`a`, `b`) and the cell (`id`), for bumps without searching again.
- `warp_cracks(uv, size, width, fw, amount) -> f32`: thin broken crack lines over cells of `size` metres, 0..1.

Colour and bumps:

- `warp_srgb_to_linear(vec3)`, `warp_linear_to_srgb(vec3)`: the sRGB curves.
- `warp_luma(c) -> f32`, `warp_shade(c, k, desat) -> vec3`: brightness, and brightness times `k` with `desat` of the colour taken out.
- `warp_tilt(n, t1, t2, gx, gy, strength) -> vec3`: the normal tilted by a height's slope per metre along tangents t1, t2.
- `warp_bump(n, dx, dy, dhx, dhy) -> vec3`: Godot-style bump from the height's change across the pixel.

Materials return `WarpMat { albedo, rough, metal, h }` (h: height in metres,
feed it to `warp_tilt` by sampling again a step along each tangent). `tint`
is the entity colour, `ly` 0 at the foot of a wall and 1 at its top:

- `warp_asphalt(uv, tint, fw)`: worn tar, patches, oil, cracks, puddles that mirror lamps.
- `warp_pavement(uv, tint, fw)`: slabs with grout, some cracked or sunk.
- `warp_brick(uv, ly, tint, fw)`: running bond with grime; `warp_brick_bare(uv, tint, fw)` is the bricks alone and `warp_weather(c, uv, ly, fw)` the grime (damp, rain streaks, soot) for any wall colour.
- `warp_plaster(uv, ly, tint, fw)`: render with stains, cracks and bare brick showing.
- `warp_concrete(uv, ly, side, tint, fw)`: pits, cracks, and with `side` form lines and grime.
- `warp_wood(uv, tint, fw)`: planks with grain, knots and gaps.
- `warp_bark(uv, tint, fw)`: ridges and furrows along y, lichen.
- `warp_rust(c0, uv, amount, fw)`: painted metal with rust coming through (`amount` 0..1), flaking rims, scratches.
- `warp_tiles(uv, tint, fw)`: roof tiles in courses, some slipped, moss in the laps.

Constants `WARP_MORTAR`, `WARP_SOOT`, `WARP_EARTH`, `WARP_RUST`,
`WARP_RUST_DARK` and `WARP_BRICK` are colours (vec3) the materials use.

A complete surface with two kinds (`surface = 0` brick, `1` rusty metal):

```wgsl
fn game_surface(s: SurfaceIn) -> SurfaceOut {
    let fw = max(max(length(s.dx), length(s.dy)), 0.0005);
    let side = abs(s.n.y) < 0.7;                       // walls: uv runs along x or z, then up
    let uv = select(s.p.xz, vec2<f32>(s.p.x + s.p.z, s.p.y), side);
    var m = WarpMat(s.tint, s.rough, s.metal, 0.0);
    if s.kind == 0u { m = warp_brick(uv, clamp(s.local.y + 0.5, 0.0, 1.0), s.tint, fw); }
    if s.kind == 1u { m = warp_rust(s.tint, uv, 0.3, fw); }
    return SurfaceOut(m.albedo, s.n, m.rough, m.metal, vec3<f32>(0.0));
}
```

Dead Miles (`games/dead-miles/surface.wgsl`) is the longest example: its
ground, walls, roofs and wrecks are the library materials plus a few of its
own (`dm_`). The shared text is in the plan's step 6
(`shared-shade-plan.md`).

## Shading on simplified glTF meshes

Set `"extras": {"warpPreserveShading": true}` on a glTF material when broad
glossy panels show distorted reflections as the camera pulls back. For
primitives using that material, Warp considers authored vertex normals
alongside position when building lower-detail geometry. Textured materials
also preserve UV seams. The mesh still
simplifies with distance. Leave the field unset to use the default geometric
error metric.

## Artist lighting and image effects

A game folder can contain either or both of these WGSL files. Warp reads
them at game load. Relaunch the game after editing them. Rust scenes supply
the same sources through `Scene::style`.

- `lighting.wgsl` defines `fn game_lighting(s: LightingSample) -> StyledLight`.
  The sample includes world position, shading normal, albedo, the engine's
  lit HDR radiance, direction toward the sun, sun illuminance in lux,
  shadow visibility (0–1), time in seconds, material flags and surface kind.
  Return linear HDR radiance and an integer image-effect tag (0–2047).
  Zero is the untagged group. Fog, hit flashes and exposure follow lighting.
  Ordinary materials and engine terrain report kind -1. A Luau object's
  `surface` supplies its kind. An untextured opaque glTF material can
  declare the same kind with integer `extras.warpSurface` (0–255).
- `finish.wgsl` defines `fn game_finish(pixel: vec2<i32>, center: FinishSample) -> vec3<f32>`.
  Read neighbours using `scene_sample(pixel + offset)`. Each sample
  contains HDR colour, the visible part's tag and reversed device depth
  (nearer is larger, sky is zero). Reads clamp at the edges of the current
  view. Return HDR colour. A finish uses one additional RGBA16F target at
  render resolution per view. Games without a finish use the regular HDR target.

Lighting runs on opaque meshes, terrain, visibility-buffer voxel crowns, grass cards, and
procedural meadow blades, including the meadow's aggregate lighting path.
The simple opaque lighting profile supplies shadow visibility 1. The finish
runs after opaque shading and before separate vegetation, translucency,
temporal reconstruction and tone mapping. Consequently a grass blade from
a later pass covers finished ink naturally. Tags belong to the opaque
image. Later volumetric vegetation and transparent layers keep their own
compositing paths.

[Painted Meadow](../../games/painted-meadow/README.md) supplies a working pair.
The palette, shade bands, brush filter and rules for drawing ink all live
in that game.

## Compression

When the device has `TEXTURE_COMPRESSION_BC` (desktop GPUs; desktop
browsers offer it as WebGPU's `texture-compression-bc`, not tried in the
browser build yet) the albedo, normal and
material map arrays are BC7: a quarter of the memory and bandwidth of
RGBA8. A 2048 square albedo layer with mips takes 5.6 MB instead of 22 MB.
The processed mips are encoded on the CPU (`block_compression`, a port of
Intel's ISPC kernels, with its fastest presets: about 0.1 s per megatexel
on one core for opaque layers and 0.4 s with alpha, 41 to 42 dB PSNR on
Sideways' rock and pine textures) and kept in the [processed texture cache](processed-texture-cache.md)
under a key derived from the mips' key, so a second start reads blocks
instead of encoding.

RGBA8 stays when:

- `KERN_TEXTURE_COMPRESSION=0`;
- the device has no BC support (phones, Quest: there is no ASTC path yet);
- for the albedo array only, the scene has screen layers
  (`Scene::add_screen_texture`), since those are drawn into on the GPU.

## Streaming

A game can set `Scene::graphics.texture_mip_bias` before uploading the scene.
Each step halves the allocated side of the albedo and normal/material arrays.
A bias of one reduces the desktop 2048/1024 arrays to 1024/512 and takes
one quarter of their texture memory. The default is zero. Scenes that draw
into screen layers keep the albedo array at the size required by those screens.

With `Scene::texture_streaming` (or `KERN_TEXTURE_STREAMING=1`; `=0` turns
it off whatever the scene says), the renderer uploads only each layer's
mips from 64 texels down when it is created, and up to four worker threads
build and encode the full chains (`texture_stream.rs`). At the start of
each frame, finished layers are uploaded within a 24 MB budget. Until a
layer is complete, every albedo, normal and material map sample raises its
gradients so it reads no finer mip than is there (`albedo_lod_floor`,
`normal_lod_floor`), so the stage shows slightly soft textures for a moment
instead of black ones. `Renderer::textures_streaming()` counts layers still
coming; `Renderer::finish_texture_streaming(gpu)` waits for all of them.

Native interactive frames stream layers with a procedural generator, including
Warp Human faces. Their CPU previews supply the small mips while a single
worker builds each full albedo and normal pair. Completed jobs wait in a
bounded queue. Headless frames load procedural layers in sequence at startup
so the first capture has the full detail. Sideways also streams ordinary
textures for played windows and the next stage it loads. The browser and
portable terrain renderer upload during scene setup. Screen layers are
always available in full.

All layers eventually have their full mip chains on the GPU. Camera-driven
residency and eviction of unused mips are open.

## Checking it

`cargo run --release -p render --example material_probe -- --out DIR`
renders a small scene of Sideways' textures: `maps.png` with material maps
off and on, `grid.png` dry, wet, snow and moss, and `report.json` with the
albedo format and renderer creation time. `--stream` also saves the first
streamed frame (`stream-first.png`).
