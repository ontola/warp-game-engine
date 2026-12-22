# Native vegetation without TAA, 22 December 2026

Compared 7c73b186 with the change containing this note. Mancave, Ryzen
5900X, RTX 5070 Ti, Vulkan 621.47, optimized dev build of `terrain_fly`.
One headless 1280 × 720 view at native resolution, no upscaling. The old
meadow had one sample, the new one has four coverage samples with TAA
off. Both use a single sample for the rest of the scene and for the
meadow with TAA on.

## Flight

Arboretum, Swiss seed 115, camera (1393.572, 91.529, -1549.141),
pitch -6.8°, yaw -106°, 60° vertical field of view, trees 62%, grass
68%, shrubs 70%. Normal lighting (`KERN_SIMPLE_LIGHTING=0`). The light
tree run uses `--profile low` with that lighting override. The automatic
tree run omits the profile. Fly at 14 m/s for 150 frames at 60 Hz with
`--upscale native` and explicit `--taa 0` or `--taa 1`. Record the
GPU pass times from `--fly-times` after the first 30 frames. Exclude
capture sequences, CPU time and readback. Each row covers 120 frames.

| Trees | TAA | Variant | GPU median / p95 (ms) | Meadow render median (ms) | Allocated MiB |
| --- | --- | --- | ---: | ---: | ---: |
| Light | Off | Baseline | 3.919 / 4.013 | 0.180 | 1028 |
| Light | Off | Linear pigment blend | 4.100 / 4.419 | 0.366 | 1073 |
| Light | Off | Final | 4.101 / 4.194 | 0.370 | 1073 |
| Light | On | Baseline | 3.995 / 4.097 | 0.180 | 1054 |
| Light | On | Final | 4.000 / 4.093 | 0.180 | 1054 |
| Automatic | Off | Baseline | 14.666 / 16.731 | 0.187 | 3463 |
| Automatic | Off | Final | 14.836 / 16.870 | 0.378 | 3508 |

The multisampled D32 and RGBA16F attachments require 48 bytes per
pixel before alignment, about 42 MiB at 720p or 380 MiB at 3840 × 2160.
Only 720p was timed. With TAA on, the last frame of the two light-tree
runs differed by a mean absolute 0.023 per 8-bit RGB channel.

## Camera motion

With TAA off, use `--stationary --wind 0 --fly 65 --fly-yaws`. For
zero-based frame i, set yaw in radians to
`-1.850049 + 0.0007 * max(0, i - 25)`. Use PNGs 26 through 64.
Convert to 8-bit luminance (Pillow L). Take the root mean square of
consecutive differences at the same screen pixels, across 38 frame
pairs. Bounds below are half-open, from the top left. This also measures
real camera motion and contrast. It cannot isolate flicker or ghosting.

| Trees | Region | Bounds | Baseline | Final |
| --- | --- | --- | ---: | ---: |
| Light | Meadow | (110,460)–(1030,698) | 44.50 | 23.84 |
| Light | Middle grass | (290,450)–(615,546) | 54.96 | 23.42 |
| Light | Distant grass | (90,365)–(376,416) | 55.01 | 21.43 |
| Light | Crowns | (728,280)–(1210,351) | 16.25 | 14.83 |
| Automatic | Meadow | (110,460)–(1030,698) | 44.50 | 23.84 |
| Automatic | Distant grass | (90,365)–(376,416) | 55.03 | 21.45 |
| Automatic | Crowns | (728,280)–(1210,351) | 22.59 | 12.91 |
| Automatic | Left trees | (215,187)–(492,276) | 13.54 | 7.58 |

The first linear blend raised mean meadow luminance from 75.56 to
81.03. Mixing in square-root space brought it to 78.77 while reducing
the RMS change from 26.93 to 23.84. The blade shape stays intact and
centroid interpolation keeps the colour inside the blade.

In a separate light-tree flight with wind and fixed yaw, PNGs 30 through
109 at 14 m/s gave 47.90 to 28.51 in (20,490)–(1260,707), and 13.50
to 12.69 in the tree line (194,199)–(1120,306). The light-tree
sequences were captured after the pigment and cutout changes, before
the automatic forest filter.

The cutout filter alone left the automatic crown measurement at 22.59.
Filtering just the voxel hits and their neighbours brought it to 21.91.
Including the virtual mesh branches in the same resolve brought it to
12.91. Mean crown luminance moved from 76.09 to 76.35. Tone mapping
went from 0.015 to 0.029 ms median in the automatic flight. Each
pixel pair uses symmetric weights to keep pinholes from washing out
the crown. Sparse edges can still shimmer. No history is used.

Two serial GPU fixtures exercise subpixel mask visibility, partial grass
coverage, opaque occlusion, switching TAA and resizing to odd dimensions.
