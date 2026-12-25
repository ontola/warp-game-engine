# Sideways with four players at 4K, 25 December 2026

Mancave, RTX 5070 Ti, Vulkan, commit fe5cc5ced (#230), four views, 3840x2160,
headless, a moving race of 600 frames, GPU ms without warmup and readback.

## Still sun map drawn ahead in strips

`KERN_STILL_SUN_STRIPS` 4 (default) against 1 (whole map in one frame), two
runs each.

| | 1 strip | 4 strips |
|---|---|---|
| p50 | 15.83 / 15.97 | 15.90 / 15.90 |
| p95 | 18.7 / 18.8 | 18.7 / 18.7 |
| frames over 2 ms above their neighbours | 16 | 1 |

A strip costs about 1.1 ms with its cull, in 49 of the 600 frames. The one
hitch left is where the map's size changes: that still draws at once. The frame
that starts a map also costs about 2.8 ms extra CPU, as it did before.

## Native against temporal upscaling

| | native | `temporal-quality` |
|---|---|---|
| p50 | 15.93 / 15.99 | 10.68 / 10.82 |
| p95 | 18.67 / 18.80 | 13.04 / 13.29 |
| frames over 16.7 ms | 41% / 40% | 0% / 0% |
| frames over 8.33 ms | 100% | 100% |

The four large shade passes go from 6.6 to 2.7 ms and the upscaler costs 0.33.
Shadow maps cost the same. In the still pictures far trees are softer, grass
blades have rougher edges and a thin roadside post nearly disappears. Shimmer
in motion was not judged. DLSS was not tested (not compiled in).

## What the grass costs

Mean over frames 480 to 599, the heaviest grass, one run each.

| Setting | meadow render | frame |
|---|---|---|
| as played | 4.99 | 18.68 |
| a quarter of the pixels | 3.71 | 10.09 |
| three times the blades | 14.23 | 27.52 |
| half the density | 2.65 | 16.03 |
| blade size 1.0 instead of 2.0 | 3.39 | 16.74 |
| distance 0.5 | 1.87 | 15.01 |
| radius 100 m | 1.33 | 14.50 |

The cost follows the number of blades, most of them far away, and pixels much
less. No setting is free: distance 0.5 turns the far hillside from red-brown
grass into bare yellow ground, half the density thins the verge.

## What the resolution controller aimed at

Replaying the measured frame times through `adaptive_quality.rs`: on a 144 Hz
display it aimed at 120 fps, spent 96% of the time on the bottom rung (half
resolution) and still missed 8.33 ms in 17% of those frames. Aimed at 60 it
stays at 90 to 100% of the resolution. Three and four players now aim at 60, to a
whole number of refreshes (72 on 144 Hz). This is a model, not a played race.
