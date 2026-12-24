# Downhill Rush: ground that is sharp from the race camera, 24 December

Joep, on a picture of the desert: "grond ziet er blurry uit". The race camera
hangs about thirty metres up, where a pixel covers some 3 cm at 1600x900. The
ground's fine detail (pebbles of 3 to 7 cm, grit, needles) faded out there as
it should, and what was left was smooth noise, which reads as blur.

`surface.wgsl` now has detail between a hand and a stride across, with hard
edges: angular stones and drifts of gravel, cracked mud, sand ripples (desert
only, bit 24 of the packed ground), ragged grass tufts, fallen leaves and
broken moss, wind crust on snow. Loose ground on steep faces is looked up from
the side, so it is no longer drawn out down the wall.

Tried and dropped: grass clumps as cells with dark gaps (looked like paving)
and stepped contour lines in the snow (looked like worms). Ripples steeper
than about 38 degrees or taller than 2 cm took over the picture.

Checked with `warp script` on lavapipe, commit of this entry, seed 7, tick
1000, 1600x900, all five landscapes, and the desert with `WARP_PHONE=1`
(phones leave out gravel, cracks and tufts).

## The low tier drew stripes

`KERN_FORWARD=1`, which the Android host picks by itself for this game, drew
the ground in coloured stripes, before this change too: the fragment there has
only the interpolated uv, and the ground packs its colour and weights into it.
Bombing Bugs had the same stripes, Hexstead a slightly wrong ground. The
surfaces now unpack per corner in `game_corner`, which the low tier runs in
its vertex stage. The desert on the high tier stayed the same (mean difference
0.0003 of 255). Without shadows the low tier still looks flatter.

## What it costs

RTX 5070 Ti, high tier, headless, seed 7, clear weather, 1500 frames per
landscape after warmup, two interleaved runs (at 1080p one run before), 2b6feb46
against cfebe1db. GPU frame, median:

| | 4K before | 4K after | 1080p before | 1080p after |
| --- | --- | --- | --- | --- |
| desert | 8.85 ms | 10.41 ms | 3.26 ms | 3.70 ms |
| autumn | 11.66 ms | 12.79 ms | 4.86 ms | 5.28 ms |
| alpine | 10.38 ms | 11.58 ms | 3.99 ms | 4.35 ms |
| snow | 9.94 ms | 10.91 ms | 3.96 ms | 4.20 ms |
| forest | 11.37 ms | 12.65 ms | 4.74 ms | 5.11 ms |

All of it is in "shade surface" (2.5 to 3.2 ms before, 3.7 to 4.3 ms after at
4K). The bump looked the whole ground up two more times, a pixel to either
side. It now takes those heights from the first look-up: noise with its own
slope, cells with their own centres. Pebbles and gravel became one layer. The
picture kept its look; this version has not been timed yet.
