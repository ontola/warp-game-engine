# Swiss meadow rocks and distant slopes, 22 December 2026

Rock geometry `3a8e92ad` and the material in this commit compared with
`f5007b17` on Mancave (Windows, RTX 5070 Ti, Vulkan).
The comparison uses optimized dev builds and the same woodland bake,
native TAA, one view and one sample per pixel. The terrain is Swiss
seed 115, with automatic detail in the mixed forest.

## Shapes

Compare the rock attribute with the same ground with boulders turned
off. For each cut, sum the positive difference over 360 by 360
samples at (1300 + 0.75 i, -1660 + 0.75 j) metres. These sums count
equivalent fully covered sample points. They do not measure screen
area or projected brightness.

| Cell size (m) | Original | Revised |
| ---: | ---: | ---: |
| 0.05 | 254.9 | 262.2 |
| 0.25 | 256.3 | 263.7 |
| 0.5 | 309.5 | 270.6 |
| 1 | 595.9 | 270.4 |
| 2 | 1284.5 | 225.9 |
| 4 | 1863.4 | 136.5 |

The original cap got wider to remain sampled. Its material kept the
same opacity across that wider area and also switched the underlying
soil to cliff relief. Keeping the two heights additive and weighting
stone coverage by the area ratio limits the change.

The main shelf in the flight view is a larger outcrop. Deriving its
exposure directly from the stepped height made the visible area grow
between 1 and 2 m cells as the terracing faded. Using the rise before
terracing with a separate cut for joints keeps the main shelf while
opening gaps at its edges.

## Material

The bare stone normal was turned against the sampled texture.
Turning it with the texture, accounting for the inverted vertical
normal component, matches the other triplanar projections. The
first material trial ran out of memory compiling on the shared machine.
The next version used the scanned stone's own mineral pattern for
weathering. A grazing view still showed a stripe of stretched grass at
the foot. Loose stone now meets the grass at its growth threshold.

With just the thin seams the rock still looked like one smooth shelf
from above the grass. The final material keeps larger tilted blocks
visible once those seams filter out.

## Distance

The mesh can drop 32 to 128 m folds while pixels still resolve them.
The original material started at 16 m and stopped at a footprint of
4 m along either screen axis. Extending the same warped gradient noise
and filtering by both axes gave the sunlit slopes more structure.
The shadow side still looked flat. The final pass also uses the broad
folds' heights for tone, with darker hollows and lighter ridges.

The 3840 × 2019 flight view uses feedback 1797866571034. The table
compares that view after the rock changes alone, after adding the
distant normals and pasture variation, and with the final tone and
stronger normals. Local contrast is the median standard deviation of
8-bit luma in non-overlapping 8 × 8 blocks. Use RGB weights
(0.2126, 0.7152, 0.0722) on the native PNG. Coordinates are x, y,
width, height from top left.

| Crop | Rock changes | First slope pass | Final | Initial → final mean |
| --- | ---: | ---: | ---: | ---: |
| Sunlit ridge (2300,318,160,64) | 7.03 | 11.01 | 12.06 | 120.78 → 120.03 |
| Mountain shade (2610,370,192,64) | 0.47 | 0.58 | 1.02 | 127.11 → 127.43 |
| Near pasture (1570,869,240,55) | 10.73 | 10.74 | 10.74 | 98.26 → 98.49 |

The meadow rock crop (2090,855,775,185) had 17,113 bright neutral
pixels on the original build and 4,086 in the final render. Count
pixels with R > 0.88 G, B > 0.79 G and luma > 155. This is a check
on pale highlights in that view. It includes anything else that
passes the colour threshold.

## Checks

Headless `terrain_fly` as `arboretum`, 30 stationary frames for the
flight view. Also checked 22 frames each at 2560 × 1346 for the valley
(1797848987164), overhead (1797856544599) and the outcrop from
(1434, 86.75, -1539), yaw −106°, pitch −10°. These are visual checks.
A 1600 × 842 approach from the flight position at yaw −106° and pitch
−6.8° used 18 warmup frames and 180 forward ticks at 14 m/s. Saving
every second frame gave 90 views across 42 m. On the recorded H.264
clip, the largest step in mean grayscale level in the central crop
(680,368,240,80) was 2.32 or less on a 0 to 255 scale. This crop
includes grass and the rock occupies more of it as the camera moves.
Other jobs on the machine make the short captures unsuitable for
timing comparisons.

The terrain field, procedural terrain and shader chain filters passed
20 tests on one test thread. The Swiss seed 115 `rock-close` dump at
1280 × 720 had 9,709 patches, zero overflow and zero CPU/GPU differences
in 475,741 vertices.
