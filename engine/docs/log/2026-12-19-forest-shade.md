# Backlit crowns and streaming in the arboretum valley, 19 December 2026

Compared the standalone arboretum at `0f7f71c1` with this change on
`ea6939f9`. Mancave, Windows, RTX 5070 Ti, Vulkan, optimized dev build,
one camera, Swiss seed 115, mixed stand, density 62%, wind 40%, reach
1100 m, native resolution, TAA and one sample per pixel. Both replays
used the same baked trees. The F4 screenshots were 3840 x 2019.

## F4 1797712731755, automatic detail

At (1058.416, 39.644, -534.614), yaw 590.170 degrees, pitch -1.364 degrees, the
player marked the shaded pine at (1967, 1072). Replay with
`--from FILE --stationary --size 1920x1010 --upscale native --fly 35`.
In the 200 x 110 crop at (830, 460), the median displayed RGB was
(1, 4, 2). 86.1% of pixels had green below 10 out of 255. Disabling GI
lifted the median to (25, 45, 25). Disabling only contact occlusion
left it at (2, 9, 3).

Estimating reflected skylight from the surrounding canopy raised the
median to (2, 8, 2), still 64.1% below the green threshold. The final
mesh path also samples half the optical depth of the coarse canopy for
leaf diffuse light and leaves local occlusion to the brush and world
contact terms. This gave a median of (12, 28, 11) and 0.22% below the
same threshold. The test measures green as a proxy for lost detail in
dark needles. It does not impose a display brightness floor.

## F4 1797712923673, forced strips

Position (2319.659, 252.909, -1097.773), yaw -90.132 degrees, pitch -10.302 degrees,
player point (1596, 826). In the placement test, moving the centre 33 m
along +X switched 619 of 11837 eligible trees in the new 682-1100 m
overlap. The new strip population retains all of them. The 64 m margin
allows a further 32 m for population work after requesting the next disc.
An unusually slow job or a long jump can exhaust this margin.

Replay with `--from FILE --upscale native --size 1280x674 --speed 120
--fly 55 --fly-yaws LIST --fly-shot PREFIX`. LIST repeats the same yaw
in radians (-1.57309371) 55 times to obtain one PNG per tick. The pilot
advances at 60 Hz. In the 540 x 60 strip starting at (290, 250) around
the mark, count pixels with an absolute 8-bit grey change of at least
18 from the previous frame. Use FFmpeg `crop=540:60:290:250,format=gray`.
Report frame indices 6-54. The camera moves throughout, so some change
is expected.

| Build | Frame 17 | Frame 34 | Frame 51 | Median count | Peak mean absolute change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 1222 | 2105 | 2319 | 65 | 4.77 |
| Camera fade alone, ordered mask | 1457 | 2177 | 2052 | 36 | 4.76 |
| Retained slots and staggered mask | 6 | 24 | 95 | 16 | 1.45 |

The intermediate build still cleared the slots. Repopulation recycled
the same slots for different trees and rejected motion history across
the stand. Its regular mask also showed a grid on the hillside. In the
final build only departing trees release slots. One world position per
root determines the fade and all planes of a crown share their pixel
mask. Individual plants can still show fine grain during a fade. Other
tree cuts retain the population-based distance threshold.

## Validation

Nine arboretum tests and 27 focused render tests passed, including
the full-pool slot swap, the valley overlap, material linking, both
textured renderers and the brick lighting shader. The flight records
an image and diagnostics per frame. Its wall time includes PNG encoding,
and another game started during capture. The fixed-camera replays also overlapped
other games, including a retry. The pine crop repeated at the same
median with 49 of 22000 pixels below threshold. We exclude the shared
GPU timings from performance comparisons.
