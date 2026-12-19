# Distant tree coverage and lighting, 19 December 2026

Compared the arboretum at `57a2c7d4` with the changes in this commit.
Mancave, Windows, RTX 5070 Ti, Vulkan driver 621.47, optimized dev
build. The [overhead and oblique views](2026-12-19-forest-projections.md#overhead-projection)
use Swiss seed 115, one camera at 1600 x 1000 native with TAA and one
sample per pixel. The mixed forest has 62% density, 40% wind and 1100 m
reach. Each run uses `--from FILE --stationary --upscale native --fly 21`
with `--fly-times PREFIX --fly-shot FILE.png`. The F4 setting `Boom-LOD` forces strips
on every tree (2) or the branch cards that supplied their geometry (4).
The very large strips in the foreground make the worst artifacts visible.

## Fit to the branch cards

Mean absolute error across all 8-bit RGB channels of the last frame
includes the ground and shadows. Both cameras use the same reference
as the preceding run. These figures measure two fixed views against
branch cards. They cannot establish agreement with the full mesh or
temporal stability.

| Variant | Overhead | Oblique |
| --- | ---: | ---: |
| Baseline | 7.325 | 8.842 |
| Height shading, coverage rounding and fitted side depths | 7.162 | 7.715 |
| Also angle-dependent masks | 7.282 | 7.729 |
| Also local occlusion and higher overhead leaf coverage | 7.056 | 7.529 |
| Also reducing the reflected sky to a quarter, rejected | 7.147 | 7.792 |

In the side masks, the previous rounding admitted every half-covered
texel. Distributing the rounding error among those texels helps preserve
the area of the source leaves. A strip leans toward the centre of coverage
in the perpendicular projection. The trunk stays anchored. Neighbouring
bands share depth at their boundary. In each image a nearer sample more
than one output texel in front reduces light on the recessed leaf by 20%
per cardinal neighbour. Overhead leaf coverage uses the square root of
exposure so the lower branches still contribute.

The angle correction thins redundant projections, especially in the
shadow pass. It slightly increased mean absolute error in isolation but
reduced the bright straight lines in overhead views. The fraction of
pixels with green below 45 is a proxy for dark areas including foliage
and shadow. Overhead it changed from 14.10% to 9.89% against 10.05%
in the reference. In the oblique view it changed from 11.17% to 9.67%
against 8.85%. Cutting sky reflections also darkened the foliage and
increased error in both views. The final version retains the existing
foliage reflection model. Flat patches remain on large forced strips.

## Cost and checks

Median sums of GPU pass times in milliseconds exclude startup and
readback. The last 12 frames were measured for forced strips and the
last 40 of 85 for the pine view with automatic detail. The pine view
uses F4 1797456135208, one camera at 2560 x 1346 native with TAA and
one sample per pixel. The automatic desktop path uses mesh and voxel
levels. This run checks the shared renderer with the usual trees.

| View | Baseline | Final |
| --- | ---: | ---: |
| Overhead | 5.865 | 5.856 |
| Oblique | 6.347 | 6.362 |
| Pine with automatic detail | 18.029 | 17.983 |

Single runs do not establish a speed change. The two pine captures
had a mean absolute difference of 0.167 across 8-bit RGB channels.
All 24 focused shader and tree unit tests passed. The three packaged-tree
tests include the GPU handoff. Across 24 phone trees the sum of the
two vertical projected areas stays at 2188.6 square metres including
the crown slopes, 19.2% below the full rectangles. The projected area
test accounts for the slant of the side bands in all three views.
The same atlas sizes and maximum of 24 triangles per tree apply.
