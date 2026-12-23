# Distant canopy shape and moving shadows, 23 December 2026

Compared 964e398d and 8141ee5c on Mancave (Ryzen 5900X, RTX 5070 Ti).
Optimized dev build of `terrain_fly`, Vulkan, one headless 1280 × 720
view, native resolution, one sample, TAA off, no meadow, zero wind,
no HUD, normal lighting and high vegetation quality.

## Matching detailed trees

Use the [Swiss route](2026-12-23-terrain-ecotone.md) at the initial
position and a second view with
`--at 1393.572,-1549.141,740,-1.850049,-1.21`. Both use seed 115.
Shortening the radius to 420 m makes the transition large on screen.
The reference uses the same camera at 1,400 m tree radius in 964e398d.
The detailed renderer itself has sparse pixels. Compare brightness over
a small neighbourhood so one leaf moving a pixel has limited influence.

Measure the difference of the two 8-bit Pillow L arrays over columns
0–1129 and the rows below, endpoints included. Convolve the difference
in each axis with a normalized seven-tap Gaussian (sigma 1.3 pixels,
zero padding), then take RMS. A smaller value means closer to the
reference. The two fixed crops cover the distant forest.

| View | 964e398d | New |
|---|---:|---:|
| Valley, rows 264–369 | 14.8 | 10.8 |
| Overhead, rows 25–304 | 7.6 | 4.3 |

Drawing a smooth tapered solid for every species gave the long pointed
shadows. Integrating the tree volumes along two axes gives broadleaf and
conifer crowns separate profiles. Keeping the alpha-test adjustment at
every mip filled in the gaps. A continuous mip chain followed by a sharp
threshold matched the stills closely but flickered in flight. A partial second layer reduced movement but left the valley
light. Combining two layers as `a * (2 - a)` retained contrast without
thresholding the filtered opacity.
The detailed cut still carries more contrast than the projected trees.
Local planes cannot reproduce a crown crossing a skyline.

## In flight

Run 201 frames with `--speed 60` and 201 copies of −1.850049 as
`--fly-yaws`. Count pixels that changed by more than 25 levels in
Pillow L between consecutive frames over rows 190–424, full width.
These counts include camera motion. The worker replaced 455 roots
around frame 159. Neither accepted run had its largest change there.

| Version | Frame 158 | Frame 159 | Frame 160 | Median 120–200 | Maximum |
|---|---:|---:|---:|---:|---:|
| 964e398d | 6,945 | 7,107 | 7,076 | 7,107 | 9,512 |
| Sharpened edges | 9,214 | 9,446 | 9,413 | 9,424 | 11,788 |
| Partial overlap | 5,321 | 5,502 | 5,467 | 5,502 | 8,283 |
| New | 6,011 | 6,181 | 6,195 | 6,195 | 8,834 |

## GPU time

Median / 95th percentile in ms, using the last 120 GPU timestamp
samples (`covered_ms`) of 161 frames per case. These are separate
runs without the per-frame PNG sequence. Exclude startup and readback.

| Scene | 964e398d | New |
|---|---:|---:|
| Swiss valley, stationary, 420 m | 4.199 / 4.678 | 3.799 / 4.278 |
| Swiss overhead, stationary, 420 m | 4.364 / 4.822 | 3.819 / 4.327 |
| Swiss 115, `1393.572,-1549.141,120,-1.850049,-0.33`, 35 m/s, 2500 m | 5.189 / 7.000 | 5.163 / 6.947 |
| Alpine 3, `-21,-116,200,0.4,-0.25`, stationary, 620 m | 3.531 / 3.783 | 3.436 / 3.698 |

Before caching, the overhead median reached 4.895 ms. Caching the
minimum growth site at each jittered trunk takes 4 MiB plus three
header words per recipe forest. Both the sun and the eye can reject
empty cells before sampling the masks. The 8192 m cache is centred on
the initial camera. Timings refer to the cached area. Outside the table
the shader evaluates the original stand and hedgerow functions. The
ordinary 2500 m flight changed little. No lower-end GPU was measured.
