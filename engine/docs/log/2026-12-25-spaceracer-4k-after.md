# Space Racer at 4K after the night's fixes (25 December 2026)

RTX 5070 Ti, Vulkan, native 3840 × 2160, no upscaling, seed 35, `--bench`,
default graphics. GPU time in ms, warmup left out.

| Scene | Commit | p50 | p95 | p50 before |
| --- | --- | --- | --- | --- |
| City, one player | eb0bea2c | 8.47 | 9.35 | 16.63 |
| City, four | eb0bea2c | 11.90 | 14.04 | 20.30 |
| Forest, one | 15790013 | 7.56 | 7.90 | 12.18 |
| Forest, four | 15790013 | 12.93 | 14.05 | 17.60 |
| Cell, one | b781c43f | 7.52 | | 11.40 |
| Desert, one | b781c43f | 6.40 | | 6.61 |
| Ocean, one | b781c43f | 6.01 | | 6.17 |

"Before" is 7ddee00d for city and forest and 4fc5882f for the other three.
Cell, desert and ocean are one run each. Their difference holds both the
renderer's gains and the new road and seabed surfaces, so it does not price
those surfaces.

## Near sun map in the forest: not the tree cards

With four players the near map's raster costs 1.18 ms for about 17,000
triangles per view. Test: leave alpha-tested casters out of it (a local edit
of `cull_cluster`), order A B B A, 360 frames a run, commit 15790013.

| Four players | Frame p50 | Near raster p50 |
| --- | --- | --- |
| All casters | 12.93, 12.92, 12.92 | 1.18 |
| No alpha-tested casters | 12.73, 12.77 | 0.97, 0.99 |
| `KERN_NEAR_SHADOW_LOD=4` | 12.92 | 1.18 |

Not adopted: it saves 0.2 ms and drops tree shadows near the ship (lavapipe
captures differ by up to 1 of 255 on average; not judged by eye). What
the other 1 ms is (fill of solid casters or a fixed cost per pass) is open; a
run with an empty near map would separate them.

Largest passes with four players in the forest: sky volume 1.45, Warp Humans
1.33, shade terms 1.32, outer shadow raster 1.27, shade 1.22, near shadow
raster 1.18.
