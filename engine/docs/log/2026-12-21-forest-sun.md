# Tree lighting during approach and close broadleaf geometry, 21 December 2026

Compared the standalone arboretum at `ba2f8187` with changes based on
`3793d40e`. Mancave, Windows, RTX 5070 Ti, Vulkan, optimized dev build,
Swiss seed 115, one camera, native TAA, one sample per pixel. Automatic
desktop tree detail, 65,536 branch slots, mixed species and ages, density
62%, wind 40%, tree range 1100 m. All captures use the same tree cooks.

## Pine beside the road

F4 1797808397064 and 1797808408990 are about 19 m apart. The first
camera is at (807.756, 153.340, 1259.420), yaw 519.455 and pitch 2.166
degrees. Replay the approach with `--from FILE --size 3840x2019
--upscale native --dump 46 DIR --dump-warm 25 --dump-forward --dump-every 5
--dump-cut DIR/cut.jsonl`. This includes diagnostic readback. The flight
follows the first view's heading throughout, so the end differs slightly
from the second F4 camera.

The pine at (771.49, 1374.59) in XZ was tree 7046 in the replay. At
113.7 m the first run switched from one mesh and 63 voxel branches to
64 mesh branches. The voxel shader multiplied albedo by a factor
depending on the bounds of each branch. The mesh had no such tint.
Later the pool filled and the tree dropped to two voxel groups at
106.9 m and again at 105.3 m. The selector now gives retained detail
first use of slots at the same depth. It still admits complete families.

The figures below are mean green in 8-bit displayed RGB, a proxy for
the brightness of foliage. The moving crop is 66 by 102 pixels at 120 m,
centred 196 pixels above the projected root. All dimensions scale
inversely with distance. This check only describes the selected patch.

| Frame | 0 | 10 | 15 | 20 | 30 | 45 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline | 48.8 | 48.8 | 64.2 | 64.4 | 50.3 | 64.2 |
| Revised | 60.0 | 60.1 | 61.9 | 62.2 | 62.2 | 62.1 |

The revised pine changed representation once at frame 14, 113.1 m away.
For trees within 140 m, count a reversal when at least 20 mesh records
disappear since the preceding frame and the count rises by at least 20
from that low within the next five frames. The baseline had 174 such
events on 45 trees. Of these, 87 on 36 trees recovered the very next
frame. The revised run had none in these 46 frames. Smaller switches
and changes beyond this distance are outside the check.

## F4 checks on stationary cameras

Replays used `--from FILE --stationary --upscale native --size 1920x1010
--fly 25 --fly-shot FILE.png` with wind and streaming active. These checks
preceded the final close leaf detail pass.

- In F4 1797808214256 (832.052, 427.827, -1507.099), the light crown
  at (988, 488) in a 13 by 9 crop averaged 124 green. Changing only the
  range to 600 m exposed the distant layer at 84. Separating view coverage
  from incident light brought these readings to 126 and 107. The
  remaining difference includes variation by species and the statistical
  crown placement. The distant surface still uses the stand's average
  colour and silhouette.
- F4 1797808463988 (1011.293, 183.655, 1466.578) looks up into a broad
  crown. Median green in a 150 by 114 crop at (856, 376) changed from
  56 to 45. The 10th to 90th percentile range went from 51-60 to 38-50.
  With directional sky access alone the median was 51. Restoring local
  contact in proportion to open sky added contrast.
- In the [backlit pine](2026-12-19-forest-shade.md) the median green
  changed from 29 to 25 in the same 200 by 110 crop used there. The
  fraction below 10 changed from 0.15% to 0.17%.
- F4 1797808343703 (285.240, 180.686, -1930.675) is the young oak,
  form 1. The first conversion matched only the large sprays in tests.
  The actual sapling has nine leaves per brush, reordered triangles
  and one blade longer than 25 cm before fitting. The corrected CPU
  fixture converted all 108 triangles of its three template brushes.

We repeated the four fixed views at 3840 by 2019 after adding the
leaf midrib and side veins. Against the original F4 in the broadleaf
shadow, the median green at (1710, 750) over 300 by 230 pixels changed
from 56 to 44. The central 80% spanned 37-50 instead of 50-60.
In the backlit pine, the 400 by 220 patch at (1660, 920) had a median
of 24 and 0.93% of pixels below 10. Wind and the warmup history differ
from a live F4. The stationary captures illustrate the appearance and
are unsuitable for timing comparisons.
