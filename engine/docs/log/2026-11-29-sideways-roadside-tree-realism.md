# Roadside trees grown for the native Sideways forest

29 November 2026. Windows release build on Mancave, NVIDIA GeForce RTX 5070 Ti with the Vulkan backend. Development branch `codex/sideways-vegetation-performance`, base `ae38af2f`.

## Approach

The inexpensive forest builds one opaque crown per species. From the driving camera, the upper ridge showed several rows of smooth pointed crowns. The earlier open-spray experiment retained the look of a single shoot near the camera, then switched to the same opaque crowns while individual boughs were still visible.

The new cooker groups neighbouring shoots from one limb, including their supporting twig. Four samples at different heights share one texture per species. Each open mesh fits groups from its own specimen. The two specimens per species fit the same world placement and use the same four species textures on the road and horizon. A screen-space error sets the handoff between open and opaque crowns. References for the growth habit were Oregon State University's photographs of [Jeffrey pine](https://landscapeplants.oregonstate.edu/plants/pinus-jeffreyi) and [Norway spruce](https://landscapeplants.oregonstate.edu/plants/picea-abies).

## Capture and timing

The 1 km stage used seed 4242 and fixed cameras at road chainages of 150, 300 and 525 metres. These distances are along the route. The fixed solo measurement uses a 1920 x 1080 native image, 12 warm-up frames and 30 measured frames with shadow invalidation. It sums instrumented GPU passes and excludes simulation and presentation.

The moving [forest chase](../../../games/sideways/scenarios/forest-chase.toml) used the 2 km stage with seed 4242, four players and an 80 m windswept GPU meadow. Temporal Quality renders each view at 639 x 359 for a 1920 x 1080 combined output. GPU intervals exclude warm-up and the last capture, leaving 134 frames.

The first group bake replaced the distant cones but produced solid, serrated wedges near the driver. Spacing the fine shoots far apart in the second trial brought daylight back between them. The wooded slope then resembled a winter forest. In a fixed 450 x 152 pixel crop at chainage 300 m, the fraction of green pixels fell from 79% to 32%. The inexpensive and imported forests give 86% and 88% in this crop. This is a scene-specific colour check measuring the visible result of geometry and shading together.

The third bake estimates the union of covered shoot pixels for each branch window and adjusts individual shoot footprints during the bake. At the shipping 512-pixel atlas size, the base coverage over the four windows ranged from 27% to 30% for Jeffrey pine, 31% to 32% for spruce and about 33% for both deciduous species. A separate test of all 16 windows at a 32-pixel atlas mip measured 23% to 34%. The cost of calibrating the branch samples is paid while making the four shared textures. Near wood now retains the bends and changes of radius with the greatest deviation from a straight, uniformly tapering stem. Lateral branches in one whorl divide the cross-sectional area available at their joint. The crown shading uses an authored outward normal that stays fixed as the camera turns.

Trimming transparent UV borders alone brought the ridge crop back to 71% green pixels. Density calibration produced 81%. Thin needles still merged in the nearest boughs. A final bake fits the source into the occupied window and rasterizes the original needle and leaf shapes again at that scale. All 16 windows now use 246 to 251 texels along their longer axis in the 512-pixel atlas, keeping a gutter between windows. Triangle budgets, material count and texture allocation stay the same. The 256-pixel test bake measured 25% to 42% coverage over the 16 windows at its 32-pixel mip.

The moving tests also cover one player at 3840 x 2160 native and four players at 3840 x 2160 using Temporal Quality. All moving results use the GPU interval between the first and last timestamp from the same rendered frame. They join completed GPU records to the 134 eligible gameplay frame IDs in the offscreen diagnostic replay. They do not include presentation latency.

## Results

Milliseconds of GPU time, median / p95. The fixed and moving tests measure different intervals as described above.

| Forest | Fixed solo 1080p | Moving four-player 1080p Temporal Quality | Moving solo native 4K | Moving four-player 4K Temporal Quality |
| --- | ---: | ---: | ---: | ---: |
| Imported evergreen assets | 7.06 / 9.49 | 10.88 / 13.97 | 12.38 / 13.15 | 15.48 / 18.74 |
| Minimum, opaque | 4.84 / 5.52 | 8.85 / 10.59 | 10.60 / 11.24 | 12.76 / 14.59 |
| Earlier open sprays | 5.51 / 6.23 | 9.78 / 11.12 | not measured | not measured |
| First grouped shoots | 5.90 / 7.02 | 9.77 / 11.98 | not measured | not measured |
| Spaced shoots, padded UV | 5.92 / 6.97 | 9.90 / 11.88 | not measured | not measured |
| Calibrated density | 5.78 / 6.92 | 9.69 / 11.89 | 11.82 / 12.41 | 14.00 / 16.21 |
| Final, full-resolution branch windows | 5.87 / 6.85 | 9.62 / 11.78 | 11.73 / 12.34 | 13.99 / 16.21 |

The final ridge crop measured 80.7% green pixels after the last rebake, versus 81.0% before it. The final windows show slightly better-defined edges from the car. Individual nearest boughs can still read as flat when seen side-on. The offscreen 4K replay exceeded the 8.33 ms target in both configurations on this machine.

![Minimum forest, first grouped-shoot trial and final forest in the same two cameras](../images/sideways-roadside-trees.jpg)
