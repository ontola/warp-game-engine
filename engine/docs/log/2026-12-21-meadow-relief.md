# Meadow relief past the live blades, 21 December 2026

Compared with `8442ef75` on Mancave (Windows, RTX 5070 Ti, Vulkan).
Arboretum, Swiss seed 115, one 3840 × 2019 view, native TAA, one
sample per pixel, automatic tree detail. Both runs use optimized dev
builds. The intervening commits through `f714ff9d` leave the render
crate unchanged.

## Grazing view

F4 1797866571034, position (1393.572, 91.529, -1549.141), yaw
-88.236 degrees, pitch -8.296 degrees, vertical FOV 60 degrees.
Replay with `--from CAMERA.json --upscale native --size 3840x2019
--fly 30 --stationary --fly-shot SHOT.png`. Repeat with
`--light shadow_strength=0` to separate occlusion from directional
diffuse shading. The ground behind the blades retained the large
shadows of the trees. The open slope showed very little local shadow
contrast. Filtering a flat pigment and fine grain lost the small shadow
gaps that are still visible inside the blade field.

The first version used gradients at three scales and a sample towards
the sun to check whether the next tuft blocks it. It still
showed horizontal streaks near the horizon. Periodic strokes across
the view read as rows of crops. Using irregular groups of blades
centred on fixed tufts broke up those rows. The last version filters
each group by its projected width and reduces contrast overhead.

Measure displayed luma with weights 0.2126, 0.7152 and 0.0722 on
8-bit RGB. In each window starting at (x, y) the top of column i is
y + floor(i × slope). Local contrast is the mean standard deviation
inside non-overlapping 8 × 8 blocks in the straightened window.

| Window | Origin | Size | Slope | Mean before / after | Contrast before / after |
| --- | --- | --- | ---: | ---: | ---: |
| Ridge | 1480, 758 | 544 × 64 | 0.125 | 99.3 / 98.16 | 3.65 / 8.47 |
| Slope | 1420, 828 | 608 × 64 | 0.135 | 100.18 / 99.04 | 5.37 / 11.14 |
| Middle | 2120, 997 | 800 × 80 | 0.134 | 97.35 / 96.05 | 6.29 / 12.06 |
| Live blades | 1550, 1340 | 632 × 96 | 0.115 | 75.87 / 75.87 | 18.31 / 18.31 |

Enabling shadows darkened 6.03% of the slope by at least 8 luma
levels, up from 1.60%. In the middle window that fraction rose from
4.67% to 10.20%. The nearby blades kept the same mean and local
contrast to two decimal places.

Median GPU time over the last 20 timed frames went from 8.68 to
8.73 ms for terrain shading and from 31.43 to 31.03 ms for all
timed passes together. These are single runs on a shared machine.
The differences are small relative to frame-to-frame variation.

## Overhead

For F4 1797856544599 use 18 stationary frames and the same two
[overhead samples](2026-12-21-meadow-match.md#grass) as the grass
colour check. The inner and outer green means went from 98.43
and 99.85 to 97.59 and 99.05. The gap changed by 0.04 levels.

For a moving check, start at the grazing camera and use
`--dump-forward --speed 36 --dump-warm 18 --dump-every 8` with
49 frames. The start, midpoint and end of the sequence show the
tuft detail giving way to blades without a visible band of colour.
The sparse captures cannot rule out shimmer between frames.
