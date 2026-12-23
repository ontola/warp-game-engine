# Crown groups beyond the planted grid

23 December 2026 on Mancave (Windows, Ryzen 9 5900X, RTX 5070 Ti).
The comparison is between the renderer in `4169a58e` and `ebcf150d` in
the optimized dev profile. The desktop arboretum uses the same cooked
woodland assets for both.

## Swiss 115 valley

A pixel could resolve the height of a tree after the planted grid had
already given way to average stand cover. The eye and sun now project
the same crown groups through a layer above the terrain. Each finer
band follows the height of the wider groups. The ray offset is bounded
to 30% of that band's width at grazing angles. No extra roots are loaded.

For F4 capture `1798035060855`, trace CPU rays on the 3840 × 2019
camera at x = 10..3826 every 24 pixels and y = 280..1096 every 12.
Include column 1798 and row 907. Estimate the terrain cut as the power
of two below 0.004 times forward depth in metres. Use the local tangent
plane to estimate pixel sizes at 1440 lines. Keep horizontal distances
from 3350 m, sites passing `grows` and estimated stand density of at
least 0.30 with the 0.62 density multiplier.

- 651 such hits. A representative 15 m tree spans a median 4.04 pixels
  by the focal length estimate.
- The median group filter footprint was 5.65 m. It takes the larger of
  the geometric mean of the two pixel axes and 40% of the longer axis.
  637 hits retained at least one group band. The old projection used
  the mean for every hit at that range.
- These are CPU estimates of geometric scale. They exclude visibility,
  atmospheric contrast and reconstruction.

## Coverage check

Run `distant_groups_keep_relief_until_subpixel_without_changing_mean_cover`.
Take 16,384 points at 7.3 × 7.1 m spacing from (4100, 2100), seed 115.
The stand has 40% mean cover and the test ray travels 3 m in X per
metre of height. The last column compares the estimated heights for
that ray and a vertical ray at the same point on the mean layer.

| Footprint (m) | Mean cover | Mean absolute deviation from 40% (percentage points) | Mean absolute height difference (m) |
| ---: | ---: | ---: | ---: |
| 6 | 40.05% | 13.48 | 0.108 |
| 14 | 40.07% | 7.05 | 0 |
| 24 | 40.00% | 0 | 0 |

At 14 m only the 48 m groups contribute. At 24 m all bands have faded.
The projection still requires terrain behind the crown.

37 focused renderer tests including assembled shader validation and 18
Terrain Fly tests passed. CPU world validation loaded 24 forms and 255
meshes for both the desktop start and the valley capture. Other games
were active on this shared machine. GPU parity, visual review in motion
and frame cost remain unmeasured.
