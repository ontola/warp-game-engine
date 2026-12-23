# Swiss cliffs, distant forest and cloud shape

23 December 2026 on Mancave (Windows, Ryzen 9 5900X, RTX 5070 Ti,
Vulkan). Compare the desktop build `d8b43a30` with `b2e9f78d` including
`f0070f69`. Both use the optimized dev profile and byte-identical cooked
woodland assets. The final rerun includes the other main changes up to
`6cf9c522`. Between the capture and desktop builds the only shader
change was the encoding of a comment about the crown integral.

## Reproduction

Use the [arboretum F4 procedure](2026-12-23-arboretum-edge.md) with
Swiss 115 and the four captures below. Replay with `--from`, one view,
`--size 2738x1440 --upscale native --taa 0 --no-hud --fly 70 --stationary`,
`--fly-shot` and `--fly-times`. One visibility sample, four grass
coverage samples. Wind and streaming continue. Compare the final PNG
at the same coordinates. Compute luma from the 8-bit RGB values using
weights 0.299, 0.587 and 0.114. Crop ranges exclude their upper bounds.

## Iterations

- In 1798035060855 the centre cloud read as one smooth lens. Varying
  the column height and retaining gaps in the 3D noise separated the
  billows. For x = 1175..1535, y = 211..274 the standard deviation of
  horizontal luma differences eight pixels apart rose from 0.85 to
  4.56. The ridge camera 1798035131393 also sees gaps above the peaks.
- In 1798034995071 the carved cliff carried green vertical streaks.
  Using its mesh normal to expose the stone revealed trees on that face.
  A second pass bent the beds and checked the slope over 12 m for both
  streamed trees and the adjustable projection. On the wall at
  x = 2130..2340, y = 115..217, standard deviations of five-pixel luma
  differences horizontally and vertically changed from 12.39 and 4.83
  to 9.04 and 15.45. Changing just the rock pigment left bright
  outlines on shallow ground. In the final pass, gravel, grass and
  litter follow the same soil pockets. At x = 2380..2670, y = 335..491,
  the share of pale pixels (red above 115 and red minus blue below 15)
  fell from 22.85% to 10.94%. This is a colour proxy in one sunlit
  patch. Some angular outlines remain on the coarser mesh.
- For a CPU check on that view, project the natural trees from cells
  i = -400..29, j = -460..39 inclusive with the F4 eye, a 1247 px
  focal length, at least 900 m forward and at most 3350 m from the eye.
  Use Swiss 115, `forest_slopes = 0`, density 0.62, terrain cut 0.05.
  Of 11,792 candidate roots projecting inside the frame, 680 exceeded
  a centred gradient of 1.2. This ignores occlusion. The projection
  test checks heights and presence against the placement rule at three
  densities including a window on this cliff.
- At grazing sun angles the projection filters long shadow strips
  earlier. The distant stand uses tapered profiles until the footprint
  filters them away. At the longest ranges, forest is still a surface
  effect that cannot break the skyline. The 637 of 651 CPU estimate
  in the [earlier experiment](2026-12-23-distant-forest.md) used the
  Swiss slope setting of 1. The desktop arboretum overrides it to 0.
  That estimate does not describe the number of visible crowns here.
- In 1798034932792 the 2.4 m grass tufts repeated a word of 32 blade
  groups. At x = 2180..2520, y = 777..860, subtract the mean of the
  two luma samples six columns either side, dropping the edge columns.
  Correlation of that signal with itself six rows away fell from
  0.476 to 0.079 with 0.62 m tufts. The signal's standard deviation
  went from 18.56 to 14.33. This measures stripes in a still image.
  Camera motion and temporal stability need a separate comparison.

## GPU measurements

The table compares the desktop baseline with the intermediate build
`57819a07` after the rebase on `6cf9c522`. Median timestamp coverage in
ms, frames 30 through 68 inclusive (39 per run, excluding startup,
warmup and final readback). The two pass columns are individual medians.
They do not sum to frame time.

| F4 capture | View | Before | Trial | Terrain before / trial | Sky before / trial |
| --- | --- | ---: | ---: | ---: | ---: |
| 1798034932792 | Grass | 20.02 | 19.31 | 3.27 / 3.25 | 0.33 / 0.32 |
| 1798034995071 | Wall | 24.27 | 22.72 | 11.71 / 10.14 | 0.27 / 0.27 |
| 1798035060855 | Valley | 19.82 | 19.27 | 6.39 / 6.04 | 0.41 / 0.41 |
| 1798035131393 | Ridge | 15.89 | 15.90 | 5.16 / 5.19 | 0.64 / 0.61 |

These are separate runs of whole builds. Other headless replays started
during the final capture series. Its timings were discarded. There is
no isolated final performance comparison.

The focused renderer and shader checks passed 50 tests, the separate
forest CPU/GPU comparison passed and Terrain Fly passed 18 tests.
Both the desktop starting pose and the cliff replay loaded 24 forms
and 255 meshes in world validation.
