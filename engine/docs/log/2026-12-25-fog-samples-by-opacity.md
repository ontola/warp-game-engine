# Sunlit fog: four shadow samples by opacity instead of eight by metres, 25 December 2026

`apply_distance_fog` asks per pixel how much of the air on the way is in the
sun. It took eight samples evenly spaced to the surface. In a Growing Guns fog
round (0.055 per metre) most of those lie where the air already hides
everything. The samples now each stand for an equal share of the fog's own
light (`fog_distance` inverts `fog_column`), so all weigh the same, and there
are four.

Growing Guns, 640x360, lavapipe, one frame without temporal filtering, against
128 even samples. Error in steps of 255: RMS per pixel, and RMS after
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
level there. With the 32 samples of a picture without temporal filtering, the
new spacing differs from the 128 even ones by 0.14 to 0.20 RMS (640x360, fog
and mist).

Not measured yet: the GPU time on the RTX, and the noise in motion.
