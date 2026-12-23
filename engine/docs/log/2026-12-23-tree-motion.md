# Moving trees without TAA

Mancave, RTX 5070 Ti, Vulkan, Ryzen 9 5900X. Compared `c1375938` and
`ec015ecb` in the optimized dev build of `terrain_fly`. The latter
includes diagonal neighbours in the native forest filter. It also
enables spatial vegetation AA on Swiss flights with trees and no grass.

## Capture

One view, Swiss seed 115, high vegetation quality, full lighting,
one visibility sample per pixel, no upscaling. The row camera file was

```json
{"pos":[1393.572,115,-1549.141],"yaw_deg":-106.0,"pitch_deg":-9.5,"seed":115,"style":"swiss"}
```

The grove used the player's F4 view at (-2565.70581, 289.53018,
-2431.31226), yaw 93.286°, pitch 0.527127°. Both used
`KERN_SIMPLE_LIGHTING=0` and `KERN_VEGETATION_QUALITY=high`.

```sh
terrain_fly --from row.json --tree-radius 420 --grass --style swiss --seed 115 --upscale native --taa 0 --wind 0.4 --no-hud --size 1280x720 --dump 32 frames --dump-warm 200 --dump-cut cut.jsonl
```

The flight used `--wind 0 --dump-forward --speed 7`. Warming up
matters because early captures included visible streaming changes.
After warmup both builds recorded zero blocked pages and zero on-screen
cut changes in stationary clips. The flight had 218 on-screen changes
in each build.

## Motion

For each crop, take the RMS difference of consecutive 8-bit Pillow
greyscale frames across all pixels and 31 pairs. The fine detail metric
first subtracts the mean of the four adjacent pixels from each pixel,
omitting the outermost row and column on each side. Both metrics include
real motion. Large changes are absolute differences above 25 levels.
Crop bounds exclude the upper end of each range.

| Scene and crop (x, y) | RMS before → after | Fine detail RMS | Large changes | Mean grey |
|---|---:|---:|---:|---:|
| Row, wind (300–465, 387–623) | 3.29 → 2.25 | 2.39 → 1.04 | 0.47% → 0.04% | 69.75 → 69.83 |
| Grove, wind (915–1268, 14–257) | 9.46 → 6.69 | 6.73 → 2.88 | 3.46% → 1.23% | 50.70 → 50.68 |
| Row, flight | 14.53 → 10.40 | 10.99 → 6.15 | 9.51% → 3.49% | 67.96 → 67.80 |
| Distant trees, flight (70–1200, 300–391) | 3.94 → 2.74 | 2.87 → 1.41 | 0.64% → 0.11% | 69.63 → 69.66 |

With the camera and wind still, the grove RMS was below 0.01 in both
builds (18 frames). With grass disabled, the row RMS in wind fell from
6.41 to 2.47 (24 frames). With TAA enabled it stayed at 1.90 (12 frames).
The untiled comparison path also ran for 12 grove frames. Its mean absolute
RGB difference from the tiled capture was 0.33 on a 0–255 scale across
the whole view. Separate captures are not pixel-identical.

The spatial filter softens fine foliage and some shimmer remains. An
additional experiment made thinned one-pixel splats opaque squares of
equal area. It gave 2.25 and 6.66 RMS on the wind clips and 2.61 on
the distant flight crop. We left it out given the small improvement
and the extra footprint variant in the splat producer and rasterizer.

## GPU time

Same row at native 2738×1440, wind 0.4, grass on, TAA off. Replaced
the dump arguments with `--fly 230 --speed 7 --fly-times times.json
--fly-shot last.png`. GPU timestamps for the last 100 frames of each
run, excluding startup and readback. Reversed the order on the second
pair. All times in milliseconds.

| Run | Covered median | Covered p95 | Tonemap median |
|---|---:|---:|---:|
| Before 1 | 10.797 | 11.970 | 0.1212 |
| After 1 | 11.207 | 12.406 | 0.1273 |
| Before 2 | 10.828 | 12.317 | 0.1213 |
| After 2 | 11.008 | 12.009 | 0.1274 |

The changed tone pass added about 0.006 ms. Total covered time rose by
0.18–0.41 ms. Other passes varied too, including voxel splat production
(0.33–0.34 vs 0.42 ms), so the full change cannot be attributed to
the additional neighbour reads.
