# Sunlit fog: four shadow samples by opacity instead of eight by metres, 25 December 2026

`apply_distance_fog` asks per pixel how much of the air on the way is in the
sun. It took eight samples evenly spaced to the surface. In a Growing Guns fog
round (0.055 per metre) most of those lie where the air already hides
everything. The samples now each stand for an equal share of the fog's own
light (`fog_distance` inverts `fog_column`), so all weigh the same, and there
are four.

Growing Guns, 640x360, lavapipe, one frame without temporal filtering, against
the 32 even samples of a picture without TAA (itself an approximation). Error in steps of 255: RMS per pixel, and RMS after
averaging blocks of 8x8 pixels, which shows a wrong level that no filter
removes.

| Scene | 8 even (before) | 4 even | 4 by opacity (now) | 8 by opacity |
|---|---|---|---|---|
| Fog round, on the ground | 0.65 / 0.08 | 1.64 / 0.30 | 0.94 / 0.06 | 0.48 / 0.05 |
| Fog round, from 8 m up | 0.44 / 0.04 | 0.92 / 0.13 | 0.96 / 0.05 | 0.50 / 0.04 |
| Mist, on the ground | 0.46 / 0.04 | not run | 0.72 / 0.05 | 0.42 / 0.03 |
| Mist, from 8 m up | 0.42 / 0.03 | not run | 0.78 / 0.04 | 0.46 / 0.03 |
| Haze, on the ground | 0.20 / 0.01 | not run | 0.34 / 0.02 | 0.20 / 0.01 |
| Haze, from 8 m up | 0.21 / 0.01 | not run | 0.35 / 0.02 | 0.21 / 0.02 |

So four samples have more noise in a single frame, still under one step, and
no wrong level in the thick fog. Halving the even samples does shift the
level there. With 32 samples both ways, the two spacings differ by 0.14 to
0.20 RMS (fog and mist), so they agree on the picture.

## On the RTX

RTX 5070 Ti, 4K, one view, native resolution with TAA on, commit 6a89e39,
GPU milliseconds:

| | Eight by metres | Four by opacity |
|---|---|---|
| Fog step inside shade, fog round | 0.486 | 0.366 |
| Shade, fog round | base | -0.12 |
| Shade, mist | base | -0.11 |

Warp Humans did not change. In a clear round the fog step costs 0.026 ms.
While walking, the noise between frames went from 0.30 to 0.38 RMS of 255;
no grain is visible in stills.

**This corrects [the night's measurements](2026-12-25-night-games-gpu.md).**
Those give the fog round +1.32 ms in shade and +0.60 in Warp Humans. That run
had TAA off, because Growing Guns scripts and captures turn it off, and then
the fog takes 32 samples. As played, with TAA, a fog round costs about 0.47 ms
in shade and 0.04 in Warp Humans over a clear one. Add the script command
`light taa=1` to measure what a player gets.

## Without TAA

With TAA off, 32 samples by opacity were slower than 32 even ones (fog step
1.34 to 1.68 ms): each sample now also needs `fog_distance`. So that path
takes 16. Against the same reference pictures, on lavapipe:

| Scene | 32 by opacity | 16 by opacity |
|---|---|---|
| Fog round, on the ground | 0.29 / 0.10 | 0.34 / 0.12 |
| Fog round, from 8 m up | 0.29 / 0.08 | 0.34 / 0.13 |
| Mist, on the ground | 0.34 / 0.11 | 0.37 / 0.12 |
| Mist, from 8 m up | 0.39 / 0.12 | 0.42 / 0.14 |

The GPU time of 16 samples was not measured.
