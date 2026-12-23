# Filtering gaps in moving crowns

23 December 2026. Mancave, RTX 5070 Ti, Vulkan, Ryzen 9 5900X.
Compared `a81ac8ff` with `3ef5e51a` in optimized dev builds of
`terrain_fly`. The latter adapts the native forest filter to the local
brightness gradient and checks for thin lines in four directions.
It uses only the current frame. The wind animation is unchanged.

## Capture

Repeated the [Swiss seed 115 capture](2026-12-23-tree-motion.md#capture)
with one view, high vegetation quality, full lighting, grass, native
resolution, one visibility sample per pixel and TAA off. After 200 warmup
frames, saved 32 frames at 1280×720 and 24 at 2738×1440. The stationary
grove (F4) and row had wind 0.4. The row flight used wind 0 and 7 m/s.
Camera coordinates matched on every frame. There were no blocked pages
or stationary on-screen cut changes. Flight cut changes were 218 in both
720p runs and 148 versus 152 at 1440p. Streaming can therefore contribute
to differences in the latter pair.

Used the [same crop bounds](2026-12-23-tree-motion.md#motion), scaled
by width and height independently and rounded to the nearest pixel.
Measured 8-bit Pillow greyscale on the original PNGs. RMS is across
consecutive frames. D2 is the RMS of the difference between successive
changes, which emphasizes rapid reversals. Large changes count the
fraction of pixel pairs differing by more than 25 levels. These measures
include real motion. They do not measure shimmer in isolation.

| View | RMS before → after | D2 | Large changes | Mean grey |
|---|---:|---:|---:|---:|
| 720p grove, wind | 6.61 → 4.28 | 10.17 → 6.61 | 1.207% → 0.122% | 50.92 → 50.94 |
| 720p row, wind | 2.25 → 1.49 | 3.33 → 2.22 | 0.037% → 0.001% | 69.83 → 69.90 |
| 720p row, flight | 10.40 → 7.74 | 16.63 → 11.95 | 3.494% → 0.790% | 67.80 → 68.13 |
| 1440p grove, wind | 7.80 → 5.10 | 12.37 → 8.13 | 2.052% → 0.350% | 46.78 → 46.99 |
| 1440p row, wind | 3.22 → 2.08 | 4.95 → 3.22 | 0.133% → 0.004% | 70.31 → 70.49 |
| 1440p row, flight | 12.69 → 10.28 | 20.08 → 15.57 | 5.685% → 2.468% | 69.04 → 69.09 |

Fine leaves look softer, especially against bright mountains. Some
shimmer remains in flight. The GPU fixture
`gpu_native_forest_resolve_preserves_edges_and_suppresses_speckles`
checks isolated points, lines, steps, unmasked pixels and agreement
between the tiled and direct paths.

## Other trials

At 720p, disabling shadows still gave grove and row RMS of 7.60 and
2.64 over 16 wind frames. Disabling fine flutter alone gave 6.02 and
2.27. Neither explained most of the changes. A prototype with four
visibility samples and one lighting sample gave 6.01 and 1.89 over
32 frames. It needed 33 extra bytes per input pixel and left the grove's
fine detail RMS at 3.00 versus 2.85 in the baseline. A gradient test
alone softened twigs, so the final filter also checks whether the four
neighbours along a line agree with the centre.

## GPU cost

Row flight with wind 0.4 at 7 m/s and native 2738×1440.
Used `--fly 230 --speed 7 --fly-times times.json --fly-shot last.png`.
GPU timestamps over the last 100 frames in each run, excluding startup
and readback. All values in milliseconds.

| Build | Median tone mapping | Median covered GPU time | p95 covered GPU time |
|---|---:|---:|---:|
| Baseline 1 | 0.127 | 10.965 | 11.916 |
| Filter 1 | 0.276 | 11.778 | 12.939 |
| Baseline 2 | 0.127 | 11.976 | 13.279 |
| Filter 2 | 0.275 | 12.172 | 13.108 |

The tone mapping increase was consistent at about 0.15 ms. The total
varied more between runs. This scene remains over the 8.33 ms target.
