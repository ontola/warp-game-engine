# Sideways with four players at 4K, 25 December 2026

Mancave, RTX 5070 Ti, Vulkan, four views, 3840x2160, headless, a moving race of
600 frames, GPU ms without warmup and readback. Each section names its commit:
compare within a section, not between them. Raw data: `series3/` on the branch
`claude/render-refactor-data`.

## Still sun map drawn ahead in strips

`KERN_STILL_SUN_STRIPS` 4 (default) against 1 (whole map in one frame), two
runs each, commit fe5cc5ced (#230).

| | 1 strip | 4 strips |
|---|---|---|
| p50 | 15.83 / 15.97 | 15.90 / 15.90 |
| p95 | 18.7 / 18.8 | 18.7 / 18.7 |
| frames over 2 ms above their neighbours | 16 | 1 |

A strip costs about 1.1 ms with its cull, in 49 of the 600 frames. The one
hitch left is where the map's size changes: that still draws at once. The frame
that starts a map also costs about 2.8 ms extra CPU, as it did before.

## Native against temporal upscaling

Commit ccc36218.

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

Mean over frames 480 to 599, the heaviest grass, one run each, commit
ccc36218.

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

## Fewer, wider far blades

Commit f4d96df63, `KERN_MEADOW_FAR_BLADES=0` against the default, order A B B A.

| | every blade | default |
|---|---|---|
| p50 | 17.03 / 17.11 | 16.61 / 16.79 |
| p95 | 20.70 / 20.53 | 18.76 / 18.90 |
| meadow render, whole race | 2.30 / 2.29 | 1.48 / 1.50 |
| meadow render, frames 480 to 599 | 5.16 / 5.15 | 3.07 / 3.04 |
| frame, frames 480 to 599 | 20.08 / 19.60 | 17.56 / 17.90 |

One view at 4K gains 0.3 ms of meadow render in the heavy part. At frame 850,
2.40% of the pixels differ by more than 8 and 0.13% by more than 32; the far
hillside keeps its colour and density and is slightly grainier. Over eight
frames it flickers 6 to 7% more (second difference of brightness), the verge
not. A start at 1.5 pixels instead of 0.75 was tried first: visibly coarse.

The old path measured about 1 ms slower here than the same race that morning,
mostly in the shade passes. It is not the newer code: ccc36218 and 6f4d10356
alternated later that day gave p50 16.07 / 15.98 against 16.10 / 16.04. One default run had a single frame of 27.71 ms, with 10.7 ms
extra in "shade terrain surface"; cause unknown.

## What the resolution controller aimed at

Replaying the measured frame times through `adaptive_quality.rs`: on a 144 Hz
display it aimed at 120 fps, spent 96% of the time on the bottom rung (half
resolution) and still missed 8.33 ms in 17% of those frames. Aimed at 60 it
stays at 90 to 100% of the resolution. Three and four players now aim at 60, to a
whole number of refreshes (72 on 144 Hz). This is a model, not a played race.

## Growing Guns: a slow rhythm that was a timer

With four views Growing Guns seemed to spend 2 to 4 ms more on transparency in
some of every eight frames. Nothing in that bench is transparent: the pass
reserved two timestamps, drew nothing, and read back a pass of an earlier frame.
How many sun levels a frame draws shifts the slots, hence the rhythm. The pair
is now taken only when the pass draws. Growing Guns totals from before this fix
are too high, also in the other logs of these days; with the stale pairs taken
out (6f4d10356, seed 52, full, 3840x2160):

| | reported p50 / p95 | corrected p50 / p95 |
|---|---|---|
| 4 views, run 1 | 9.60 / 18.50 | 9.11 / 15.83 |
| 4 views, run 2 | 9.65 / 19.18 | 9.15 / 16.41 |
| 1 view | 7.00 / 10.65 | 6.36 / 10.37 |

Open: frame 239 of that bench takes 19 to 25 ms on the CPU in every variant.
