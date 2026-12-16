# Arboretum flight and tree detail, 16 December 2026

Tested changes in `b8e360eb` on Mancave (Windows, GeForce RTX 5070 Ti,
Vulkan 621.47). The local optimized dev build was based on `d2bb6cf1`.
Rebasing picked up an unrelated lobby change. Measurements used headless
Terrain Fly with one view, native resolution, one sample and TAA.
The flight bundle used 24 cooked forms and the matching GLBs. See the
[build and controls](../vegetation-architecture.md#flying-through-the-arboretum).

## Reproductions

- Forced strips, F4 `1797452457981`, 3,189 trees at 3840 x 2019. The
  curved lighting seam through a broadleaf crown came from turning the
  synthetic normals toward the eye within a projection. With fixed
  normals the grayscale step at x=285 between rows 287 and 288 went
  from 64 to 99 in the old draw to 108 to 109 in the new one. Checked
  the marked view and half a metre either side after 16 frames.
- In the forest, swapping complete trees to pruned cards changed the
  visible forks and stem. Automatic desktop detail now selects parts
  of the same cooked plant. The low profile and manual cards still
  simplify branches. Both profiles passed world validation, with 255
  registered meshes on desktop and 127 on low.
- Swiss, seed 115, mixed ages and species, 62% density, 40% wind,
  reach 1,100 m, 60 degree vertical field of view. The birch startup
  case still showed round blobs after all 8,209 voxel pages and six
  source pages were resident. Distant trees could exhaust refinement
  capacity and a rejected mesh step could leave a coarse cell.
  Starting with a conservative cut and retaining the last voxel step
  let near trees refine. Removing sphere lighting and filtering the
  projected area of resolved cells reduced the visible dots.

## Final captures

Each row starts a fresh process. Forest shots use the saved F4 camera at
3840 x 2019. Wind continues in stationary shots. Counts are for the last
frame, with stops from `refinement_budget_stops`. A zero does not establish
a one-pixel error bound. The controller also adjusts detail before admission.

| Capture | Frames | Mesh slots | Camera voxel slots | Stops |
| --- | ---: | ---: | ---: | ---: |
| Birch 1797455970830, preload alone | 8 | 404 | 11,225 | 44,767 |
| Birch 1797455970830, final | 8 | 2,545 | 28,869 | 0 |
| Same start, forward at 7 m/s | 106 | 2,373 | 28,232 | 0 |
| Pine 1797456135208 | 105 | 3,185 | 24,112 | 0 |
| Closer pine 1797456141682 | 42 | 2,914 | 26,473 | 0 |
| Hills 1797456048297 | 53 | 538 | 58,943 | 771 |
| Single old Jeffrey pine, full mesh, 1920 x 1010 | 12 | 64 | 0 | 0 |

For a stationary replay use `arboretum --from <F4.json> --size 3840x2019
--fly 105 --stationary --fly-times den --fly-stats den.json --fly-shot den.png`.
For the moving birch replace `--stationary` with `--speed 7` and use 106 frames.
Median GPU time over the last 60 timestamped frames (`covered_ms`) was
28.88 ms at the stationary pine and 37.56 ms approaching the birches.
These are GPU pass timings with no startup or readback wall time included.

Two earlier diagnostic flights at 120 m/s sampled the cut every tick for
109 ticks per flight. At the pine the camera budget held throughout and
six ticks hit the mesh limit. At the hills 27 ticks hit the camera budget
and none hit the mesh limit. These runs precede the final filtering and
distant canopy tuning. Terrain cover still approximates the horizon and
fast changes in demand can still reduce detail.

Focused checks passed on the final build, including 84 renderer tests
with GPU fixtures run serially, 11 Terrain Fly tests, six baker tests and
five scene tuning tests.
