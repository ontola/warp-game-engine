# Directional forest detail and overhead tree projections, 19 December 2026

Compared the arboretum at `04c183cb` with the changes in this commit
(base `21a8d22a`, intervening change to Donut Patrol docs). Mancave,
Windows, RTX 5070 Ti, Vulkan driver 621.47, optimized dev profile.
All runs used Terrain Fly, Swiss seed 115, one camera, native resolution,
one sample per pixel, TAA, default mixed ages and species, 62% density,
40% wind and 1100 m forest radius.

The design draws on van Antwerpen et al.,
[NVIDIA's forest demo](https://github.com/NVIDIA-RTX/Whitepapers/blob/main/blogs_demos/forest_blog/README.md)
and [ommlod](https://github.com/nvpro-samples/vk_forest_ray_tracing/blob/main/libs/ommlod/IMPLEMENTATION_NOTES.md).
Warp implements motion detail and masked projections in its existing
raster pipelines. The joint fade keeps the skeleton and slot count.
The directional voxel footprint uses Warp's thirteen baked areas.
The implementations use Rust and WGSL with the existing Warp assets.

## Camera motion and projected cells

For each F4 view run `--from FILE --size 2560x1346 --upscale native
--stationary --fly N --fly-times PREFIX --fly-shot FILE.png`.
The camera stays fixed while the wind advances. Median GPU pass sums
from the final 40 frames exclude startup, warmup and readback.

| F4 capture | N | Before (ms) | Directional cells and motion fade (ms) |
| --- | ---: | ---: | ---: |
| Pine 1797456135208 | 85 | 18.145 | 18.075 |
| Birch 1797459202794 | 65 | 18.401 | 18.389 |

The changes near ground level were subtle. These single runs establish
no speedup. The GPU pose oracle tests inherited motion, a joint in the
fade band and a second camera restoring full motion for both views.
It covers the pose cache and the serial path used on hash overflow.

## Overhead projection

The phone asset fixture projects all 24 forms onto two orthogonal
vertical planes. It sums the unsigned area of every triangle in those
views, including both slopes of the crown. With full rectangles that
sum is 2707.7 square metres. Lifting the middle of the overhead mask
from the median cross section to the upper tip cost 3061.2 square
metres and failed the fill budget. Placing the rim one third of the
way through the projected mass and capping the rise at one sixth of
the tree height gave 2188.6 square metres, 19.2% below the full
rectangles. The added projection does cost fill compared with two
fitted sides alone. The six-form side masks remain byte-identical.
All forms fit the same atlas size and 24-triangle limit.

For a view comparison, force strips on every tree and render frame 21
of a stationary 1600 x 1000 flight. Use F4 1797456048297 with yaw
252.6 degrees, X = 951.20715 and Z = 444.30472. The overhead view uses
Y = 208.5694 and pitch -86 degrees. The oblique view uses Y = 136
and pitch -19 degrees. For the reference, use the same camera and
force the branch cards (arboretum detail 4). They supply the geometry
of these strips. This comparison does not measure error against the
articulated full mesh.

| View | Two sides | Flat extra mask | Raised mask | Raised mask with depth weighting |
| --- | ---: | ---: | ---: | ---: |
| Overhead | 7.894 | 7.590 | 7.944 | 7.325 |
| Oblique | 9.555 | n/a | 8.949 | 8.842 |

Values are mean absolute errors across all 8-bit RGB channels of the
whole image, including terrain and shadows. Forcing the lowest detail
even on large nearby trees exposes the crossed planes. The third mask
fills in more of the crown. Raising it reduces the hard shadow across
its middle. Giving deep hits less light and opacity improved agreement
with the branch cards in both views. The approximation can still show
lines and overly solid shadows.

## Approach to the birch

Repeated the [150-frame birch approach](2026-12-16-vegetation-flicker.md)
with 65 warm frames at 1826 x 960 reconstructed to 2739 x 1440
(temporal quality, one view and one sample). Read back the selection
each frame for roots in the near list within 140 m. Both runs had zero
one-frame reversals and 19 changes of at least 20 source parts.
Birch 23689 kept all 64 source parts throughout. These counts track
the representation selected. They cannot detect every shading artifact.
