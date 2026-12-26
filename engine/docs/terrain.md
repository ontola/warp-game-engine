# Procedural terrain

Warp's outdoor worlds are functions, not stored data. The ground, where
trees stand, what grows where and what each place is for are all evaluated
from a position and a seed, on the CPU and on the GPU alike. A world on
disk is a seed, a few settings and the constraints a game or artist fixes
(a road, a plot, an edit). This page describes how the pieces fit together.
The focused guides go deeper:

- [Terrain regions](terrain-regions.md): several kinds of land in one world.
- [Zones and footprints](terrain-zones.md): what each place is for, flat plots.
- [World overrides](world-overrides.md): artist edits on top of rule placement.
- [Shared terrain visibility](terrain-world-visibility.md): first-hit and sky
  queries against the heightfield.
- [Terrain normals](terrain-surface-normals.md) for the older baked
  (Sideways) terrain mesh.

Try it with the debug flight game (all headless options work too):

```sh
cargo run --release -p app --example terrain_fly -- --style alpine --seed 3
cargo run --release -p app --example terrain_fly -- --track              # a road the land bends to
cargo run --release -p app --example terrain_fly -- --style alpine --regions polder
cargo run --release -p app --example terrain_fly -- --town               # zoned plots with buildings
cargo run --release -p app --example terrain_fly -- --bench 120          # headless GPU pass times
```

## The height function

`render::terrain_field` is the terrain: one function from (x, z) to height
plus surface attributes (`Sample`: rock, scree, wetness, water depth,
water film, moor, snow). It
has two copies that must stay line for line identical:

| Copy | Used for |
| --- | --- |
| `render/src/terrain_field.rs` | Physics and collision, LOD error bounds, baking, placement, tests. Uses only basic IEEE operations, so it is bit-exact on every CPU. |
| `render/src/shaders/terrain_field.wgsl` | Building the visible mesh on the GPU. Agrees with the CPU to within float rounding. |

Check parity after any change, one style at a time (the full suite reports
false mismatches):

```sh
cargo run --locked -p render --example procedural_terrain -- --out build/parity --dump --only NAME
```

The dump uses each patch's input origin and spacing. Exposed ledges
can move the output vertices horizontally, including the corners.

A `terrain_field::Style` sets the shape (lowland, alpine, polder and so on).
On high mountains, folds 256 and 512 m across form spurs along the
skyline. Shorter folds down to 32 m break up their flanks. Their
contribution grows from 630 to 225 m below the snow line (using a
minimum reference elevation of 1000 m for cold lowlands) and fades
with the mesh cut and towards valley and stream floors. The slope
estimate includes the folds, with a softened derivative at each crest.
Rock exposure, snow retention and planting follow this slope. Collision,
shadows and the visible mesh share the elevation.
`render::biome` wraps a style with a vegetation palette and growth amounts
as data, and `biome::Environment` adds the season and hour (palette shift,
seasonal snow, sun position).

## Mesh: GPU patches by projected error

`render::procedural_terrain` keeps no mesh. Every frame the cameras choose a
quadtree of patches (CDLOD) whose cells project to a few pixels. Each patch
is one 128-triangle cluster in a pool reserved up front
(`procedural_terrain::reserve`); a compute pass samples the WGSL function
into a patch when it first appears, and from then on the patch goes
through the normal cluster pipeline (cull, raster, shade, shadow). All split
screen views share one pool. Surface shading lives in
`shaders/terrain_surface.wgsl`.

Two things split a patch: an estimate of its error from one sample at its
centre (`Sample::error`), and for cells of 2 m and up the measured distance
between its triangles and the ground (`surface_error`), which may be
`Settings::measured_error` times as large. The estimate alone misses the crest
and the foot of a cliff, and far domes had teeth of 5 to 8 pixels. Measuring
costs about 0.15 ms a patch, once, spread over threads when there are many. It
is off in a browser, where the selection runs in the frame. With a full pool
(a headset sees the whole circle) it is set to 3 instead of 2.

A view that slowly fills the pool coarsens all ground in steps of 2 %, so that
little of it changes at once; one that is far over goes in one large step.

When a camera crosses the movement or rotation threshold, the CPU selects
the patches required by the view and its sun shadows. It propagates neighbour
splits from fine levels to coarse levels to balance the quadtree. The balanced
leaves provide the edge and corner stitching masks directly. During small
moves, the planner updates stitches on changed leaves and on their affected
neighbours. A large change rebuilds the masks.

A change of detail slides (`procedural_terrain/slide.rs`,
`terrain_slide.wgsl`). Each new patch starts as the ground that was on
screen, read back from the old patches' vertices whatever their level, and
moves into its own shape over `Settings::morph_s` (1 s): position, normal and
surface (rock, snow, wetness). All sliding patches share one clock, so shared
edges stay shut. The next swap waits a quarter of that time and carries
unfinished slides on from where they are. A cut (every view more than 100 m
from the last ones) shows its ground at once, and so does a swap of more than
a third of the pool. When ground gets coarser, detail between the new patch's
points still disappears at the swap itself: that is the jump that is left, and
it is mostly behind a camera that flies forward.

New detail does not redraw cached sun maps: in flight its error is a few of
their texels. After a cut it is tens of metres, so once the ground of a cut is
at rest every map is drawn whole, once (`Renderer::redraw_sun_maps`).

`select_in_background` runs the selection on a worker thread (Terrain Fly
uses it): a frame plans from the last finished selection, so the patches
trail a moving camera by a frame or two. On the web it stays inline.

Out of a view's cone patches are 2.5 times coarser, which refines them in
sight after a quick turn. For a headset pass `TerrainView::all_round`: every
direction alike, so that a turning head changes nothing. That takes more
patches; Chopper Duo uses `cell_pixels` 36 and `error_pixels` 2.25 to stay within
the pool. A view narrower than 65 degrees counts as magnified: only the ground
it shows is chosen for its pixels, and when the pool is full it gives up detail
first, so that a zooming sight leaves the ground of the other views as it was.
Give a small picture in the scene its own height, not the window's.

## Exposed stone

Outcrops and loose boulders are part of the height field. Collision,
plant placement and the rendered terrain sample the same shapes.
The rise of an outcrop before terracing sets how much bedrock shows.
Joints cut into both the height and the exposed patch. Gentle ground
has less ridged relief than a steep cliff.

At cell sizes of a metre and below, the width and joints of the
outcrop stay fixed. On fully exposed, gently sloping shelves the
geometric roughness stops at the 0.5 m sampling cut. A single height
offset preserves the crest. Finer creases affect the shading normal
at fixed world positions. Steep faces keep geometric detail. These
rules also apply to collision and plant placement through the shared
height field.

For cells from 0.25 to 1 m the terrain selector gives shallow exposed
outcrops a minimum error of 0.14 m. This resolves the edges and gaps
earlier in a flight. Finer splits still use the ordinary error bound,
and the patch budget still applies.

A boulder adds a tilted cap with two broken faces to the local soil.
A coarse mesh widens the height sample to catch nearby vertices.
The exposed fraction falls with the square of the original radius
divided by the widened radius, so the stone keeps approximately the
same visible area until it fades out.

The terrain material projects the rock texture and its normals with
the same random turns. Fine seams have shaded edges that fade as the
pixel footprint grows. On gentle slopes the mineral pattern controls
lichen. Loose chips and darker stone meet the soil where grass thins out.
Across those faces a tilted 4.8 m pattern bends the normals and darkens
the cracks, so the blocks still catch light once fine seams filter out.

On cliffs, two sets of inclined strata sample world height as well as
horizontal position. The material uses the noise gradients for the light
and shallow recesses for the colour. This preserves detail on steep faces
where several metres of height project onto almost the same map point.
The interpolated normal of the final mesh exposes bedrock on steep
valley walls even where the site slope still suggests pasture. Snow
thins on near-vertical faces. The strata bend across oblique fractures
and broader beds take over on high or steep walls as the fine pattern
fades. The two sets filter out at footprints of 6 and 30 m respectively.
They leave the patch vertices in place. How much rock a slope shows never
depends on the size of a pixel: zooming in must not turn a green slope grey.
Only noise a pixel cannot hold is filtered out. The crown projection retains
the planting site from before this surface treatment.

A cell knows its rock only at its corners. In the distance the edge of a cliff
would follow the triangles in wedges, so between a bare corner and a green one
noise of 23 and 9 m decides where the grass ends (`field_surface`).

## Distant slopes

The terrain material fills the gap between what a patch can represent
and what a pixel can resolve. It follows the height field's warp, noise
seeds and rotation for folds 128, 64 and 32 m across, then the finer
roughness from 16 m down. It estimates cell spacing from camera range
and the default 24 pixel cell limit at up to 1440p. Slope controls the
strength of the broad folds and roads suppress them. On the high ridges
all three bands follow the folded profile of the mesh. The same noise
gives hollows a darker tone, including under alpine snow. The shading changes
the direction each face presents to the sun, leaving the skyline and
collision surface alone.

The pixel filter accounts for both axes at shallow angles, so detail
can survive across a slope even when it projects to a narrow strip
along the view. As grass blade colours average out, the meadow keeps
the terrain's larger light and dark patches. Each scale fades to its
mean when pixels grow too large to show it.

## Water at every distance

The Swiss style enables `Style::glacial`. Gentle reaches of a river valley
near a lake level widen into a basin. The valley floor blends onto a level
bench before the bed drops below the waterline. The shoreline follows
the local relief, deposits and exposed stones. Narrow reaches vary in
width and bend around gravel bars. Both the CPU and the GPU use this
profile for the ground and resting water surface. Swiss riverbeds contain
fractured boulders, sometimes with a smaller fragment beside them.
They raise the bed before it fills. Exposed caps suppress the distant
water film. `Sample::rapids` carries the influence of that bed into the
wave shader, fading out towards banks and lake basins.

`Sample::current` is a horizontal velocity in metres per second. It runs
along the river or stream, slows in the shallows and vanishes on dry
ground and still water. [Water optics](water.md) describes how the surface
uses the local grade to draw waves and whitewater.

Ditches, streams and rivers are carved into the height function, but a
coarse patch is too coarse to carve a two-metre ditch. So `terrain_field`
also returns `film`: the share of the cell that is under water at full
detail. A strip thinner than the cell widens to it and thins in proportion,
so the share of water is the same at every LOD (test
`water_keeps_its_share_at_every_cut`). Wet banks blend the same way. Close
to a ditch the surface shader also draws it per pixel (`field_ditch`), so
its edge does not step along triangle edges. Beside open water a dry corner
counts as far below zero as it stands above the water (`field_shore`), so the
shore of a lake crosses the triangles where the level meets the bank instead of
running along the mesh in teeth. Cells at the edge of a lake or river count for
`Settings::shore_error` (0.25 of their size) of geometric error: coarser ones drew
a far lake's bays as spikes and a river as loose bright spots. That is about a fifth
more patches at Chopper Duo's camp by the lake. Soil that would only just stand out of a
lake is lowered below its surface in the field itself, so that its shallows hold
rocks and no scraps of grass. Physics, the forest and
placement read the real `water` value and ignore the film.

## Constraints: roads, pads, plots, regions, zones

`render::world_constraints` holds what a game or artist fixes while the
rest stays procedural. Its index buffer is uploaded once and read by the
same function on both sides (`wc_*` in WGSL):

- **Roads.** A race track's road is exactly where and how high the game says;
  the terrain bends to it with cuttings and embankments, rivers stop at it
  and no tree grows on it.
- **Pads and footprints.** Round flat places and flat plots of any outline
  (`Footprint::rect`, `.bare()` for gravel).
- **Regions** (`render::regions`): a palette of up to 256 styles and a 64 m
  grid saying which hold where, blended between up to four per point. One
  style at full weight is bit for bit the single-style world.
- **Rivers** (`render::rivers`): the noise gives a river the height of its
  valley floor, so by itself it climbs wherever the floor does.
  `Rivers::trace(seed, &style, centre, half)` follows the rivers over a
  game's area and moves the land within 420 m of them so that they only
  fall. Where one would cross a pass of over 120 m it runs dry, and a river
  starts on either side. Trace once at load (14 km square takes about a
  second) and give it to `Constraints::rivers`; Terrain Fly takes it as
  `Fly::rivers`. Chopper Duo uses it.
- **Zones** (`render::zones`): tagged outlines with soft density, wealth and
  age fields. They bend nothing; placement rules read them.

## What stands where

- **Forest.** `render::forest_field` (with `shaders/forest_field.wgsl`, also
  line for line identical; `gpu_matches_cpu` tests them) says where trees
  grow and what a distant forest looks like. The projected crown and
  its shadow both test the stand and hedgerow at the candidate trunk.
  Single-biome recipe forests use the [planted elevation](vegetation-architecture.md#moving-through-a-procedural-forest)
  of each candidate. The analytic fallback estimates slope and moisture
  at the ground pixel.
  Narrow rows therefore resolve into trees and gaps. In the desktop
  arboretum the eye and sun project [groups of crowns](vegetation-architecture.md#moving-through-a-procedural-forest)
  after individual trees become too small to resolve. Both the detailed
  arboretum and its projected roots check the rise across 12 m of
  terrain to exclude cliffs missed by the local slope. Group relief
  fades to average cover as the pixel footprint grows.
  The regional snow line limits the forest
  to 250 m below the snow, with a filtered edge. Sample the terrain at
  a cut above 0: `x / 0` in the terrain fade is not portable WGSL.
- **Grass streaming.** With `--grass`, ordinary Terrain Fly scenes cache
  1.5 m cells within 97 m, including bare cells. The worker samples cells
  entering the disc and drops those outside the new bounding box. Shared
  cells keep their placement. A seed, biome or world rebuild starts a fresh
  cache. The GPU fades blades into the [shaded turf](vegetation-architecture.md#moving-through-a-procedural-forest)
  over 12–42 m from the eye, including altitude.
- **Rule placement.** `render::placement` places objects (trees, boulders,
  trunks, flower patches, buildings) from rules on jittered grids. Each
  object has a stable `id` from its grid cell and seed, the same on every
  machine and for any area asked. Terrain Fly places all regional
  trees first, including edited positions and a margin at the disc edge.
  `placement::place_after` can then check shrub exclusion against the
  whole set of trunks. Pinned plants take precedence.
- **Overrides.** `render::overrides` keys artist edits (remove, replace
  with a pinned object, add) on those ids, saved as plain text. CPU only
  for now.

## Light on the land

- Far mountain shadows are baked once per sun direction
  (`procedural_terrain::sun_heightfield` into `Scene::terrain_sun`). The
  heights beside it are kept `FAR_LAND` metres down: real coarse heights
  black out pixels in GI and transmittance. Only the mirror of water and
  other glossy surfaces adds them back (`land_opens` in `shade.wgsl`), so a
  mountain behind a lake hides the sky in its reflection.
- `render::terrain_trace` answers camera-independent visibility queries
  against a min/max hierarchy of the heightfield
  ([shared terrain visibility](terrain-world-visibility.md)).

## Not built yet

GPU placement (with a GPU id table for overrides) is the next step of the
constrained-generation roadmap. The far forest uses a shared palette and
density across regions. It still ignores zones and overrides. Sideways and
SpaceRacer do not use regions yet. See [status](status.md) for the latest.
