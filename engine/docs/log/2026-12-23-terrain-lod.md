# Tree silhouettes across rocky slopes, 23 December 2026

Compared 3bbe5359 and 6a2000f3 on Mancave (Ryzen 5900X, RTX 5070 Ti,
Vulkan). Optimized dev build of `terrain_fly`, Swiss seed 115, one native
view, one sample, no TAA, high vegetation quality, full lighting, grass,
zero wind and a 420 m tree radius. The two F4 captures are 1798020124130
(hillside, marked pixel 1921,702) and 1798020130950 (forest edge,
1906,984) at 3840 × 2019. Replay with `--from` and the settings above.
The stationary replays let terrain LOD settle instead of reproducing the
live flight's adaptive patch selection frame by frame.

## Matching the detailed population

The distant shader tested the ground behind the crown for an acceptable
growing site. On loose rock it clipped many crowns at once and packed
others into dark islands. The new projection uses the actual planted
elevation for the camera and the sun. Using two layers of opacity made
the result too dark. The final version uses the integrated opacity once
and estimates the direct light on the visible half of a brush.

At 1600 × 841, take the last frame of 80 stationary frames. The detailed
references use 3bbe5359 at radii of 2000 m and 1500 m respectively.
Measure RMS of the 8-bit Pillow L difference after a normalized seven-tap
Gaussian in each direction (sigma 1.3, valid pixels only). The crops
around the marks span columns 600–999 and rows 202–381 or 320–499.

| Crop | 3bbe5359 | Root heights, double opacity | Single opacity | 6a2000f3 |
|---|---:|---:|---:|---:|
| Hillside | 18.24 | 10.60 | 8.70 | 7.98 |
| Forest edge | 12.61 | 9.75 | 7.72 | 6.98 |

Across the larger slope (columns 360–1299, rows 200–524) the same
errors fell from 15.88 to 7.56 and from 16.09 to 7.42. The projections
still need terrain behind the crown. They cannot extend above a skyline.

## Cost and motion

Median / p95 GPU milliseconds from the last 75 timestamp samples of
105 stationary frames at 2738 × 1440 (`covered_ms`, no CPU or readback).
Scanning every empty cell on rock cost up to 1.22 ms extra at the median.
Column and row occupancy masks let the shader jump to the next root.

| View | 3bbe5359 | Single opacity, full cell walk | 6a2000f3 |
|---|---:|---:|---:|
| Hillside | 12.00 / 12.83 | 12.69 / 13.67 | 11.89 / 12.96 |
| Forest edge | 11.82 / 13.16 | 13.04 / 13.88 | 12.30 / 13.12 |

Fly from the second capture at 372.529 m/s, yaw 5.810349 radians,
960 × 505, one PNG per frame via `--fly-yaws`. The 140-frame flight
reaches the ground before the distant grid moves. Repeat for 122 frames
from the same XZ at Y 920 m and pitch −16° to keep the slope in view.
Count pixels in rows 113–397 changing by more than 25 levels in Pillow L
from the previous frame. Around the 512 m shift (frames 80–105,
zero-based), the elevated flight's median fell from 34,834 to 32,512.
Both peaks occurred at frame 105 (45,114 and 45,148). These counts
include camera motion. The grid test independently checks that retained
and newly sampled cells together equal a fresh grid after each move.
