# Baked woodland shadows across camera levels

16 December 2026, Mancave, Windows, RTX 5070 Ti, Vulkan. Base
`2821d1d3` and the renderer changes in this commit. Source captures
are the two Boom-LOD feedback shots marked at (2312, 1609) and
(1654, 1062). The native 3840 × 2019 replay uses a single view, no
upscaling, a 35 degree vertical field of view, default temporal
antialiasing and the last of 16 frames per pose. Wind phase uses the
recorded uptime because the playtest did not record its simulation tick.

## Reproduction

The test starts with 3,189 slots containing one cluster apiece, using
the same 24 phone forms and slope as the `tree_strips` example. It adds
three sparse rows in front of the dense forest. The first shot swaps to
automatic LOD *after* creating the renderer. The second forces strips.
Lighting uses a normalized sun direction of (−0.74, 0.52, 0.42), fog
from 145 to 1060 m and wind strength 0.30.

| Shot | Camera position (m) | Target (m) | Mark distance (m) |
| --- | --- | --- | ---: |
| Auto | (−27.294, −6.294, −36.030) | (−24.674, −29.994, −136.030) | 119.7 |
| Strips | (−27.294, 7.947, −6.360) | (−24.674, −15.753, −106.360) | 189.4 |

In the first view the per-level list reserved space for 4,156 clusters
based on the initial strip meshes. The automatic cut could overflow that
budget. The lifted shared-map sample also dropped out when a sun level
went from full to partial coverage. The mark falls near the 86.4 m
boundary in the sun plane (45% of 192 m). Reserve room for mesh changes
and carry the same blocker through the blend.

In the second view the mark is at 86% of shared-map extent. A coarse
visibility query with no tree blockers returned full sun. A fitted
2048-square rest-pose layer now keeps the planted trees in that query
after the near shadows fade. Moving the camera reuses the same map.

## Comparison

For each pose move the camera and target together by −2 m and +2 m on X.
Intersect pixel rays from the centre pose with the slope
`y = −105 − 0.35z` and bilinearly sample the same ground points in both
offset shots. Use the same lighting phase throughout. Compare absolute
differences in 8-bit luma for the first mark and mean centre-frame luma
for the second. A smaller difference at the first mark indicates less
popping. The second rectangle covers the tree shadow that washed out.

| Pixel rectangle, inclusive | Metric (0–255) | Before | After |
| --- | --- | ---: | ---: |
| x 2294–2401, y 1540–1634 | Mean absolute difference, 10,260 samples | 26.24 | 0.38 |
| Same region | 95th percentile absolute difference | 67.62 | 0.85 |
| x 1594–1703, y 1060–1109 | Mean centre luma, 5,500 samples | 132.4 | 88.6 |
| Same region | Mean absolute difference | 1.29 | 0.48 |

The hard diagonal no longer cuts the foreground shadow. The distant row
now casts recognizable shadows in the same direction as the near row.
Individual edges still vary with projection and filtering.

These are local image checks, not whole-frame performance numbers. The
render tests cover slot capacity, tree-only cache ownership and reuse as
well as the original explicit stage cache. Run the GPU cache tests
serially with `cargo test --locked -p render --lib far_sun::tests -- --include-ignored --test-threads=1`.
