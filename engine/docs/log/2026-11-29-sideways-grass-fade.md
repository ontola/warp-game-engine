# Grass transitions from the Sideways chase camera

The comparison starts from `4f2f014b` on `codex/sideways-vegetation-performance`. It uses the native Mancave RTX 5070 Ti, Vulkan, and the camera from F4 `sideways-1795986949867` on stage seed 4242. Grass and trunk lighting in the original scene are described in the [sunset capture](2026-11-29-sideways-sunset-verge.md).

## Comparing the moving edge

The camera moved forward 7.5 m in 0.5 m increments. Each pose used the same wind phase, seed, 2-degree sun and exposure. The comparison used the effective grass budget from the revised quality floor, an 80 m authored field reduced to 24 m, 19.25% effective patch count and the earlier F4's 200% plant size. The native output and internal render were both 1920 x 1080, one view, 1x raster, with temporal reconstruction off. The later interactive playtest uses the player's 90% plant size and 100% patch count request.

For each of the 16 poses, a paired grass-off image isolates the meadow's contribution. Track a 0.4 m wide region at a fixed ground point and take its largest change in mean 8-bit grass contrast over any adjacent camera positions. Of 159 projected terrain and road samples crossing the transition neighbourhood, 84 contained measurable grass. Low values mean a smoother transition.

| Largest local contrast change | Authored 20% | New 45% |
| --- | ---: | ---: |
| Median | 4.05 | 3.13 |
| 75th percentile | 4.81 | 4.15 |
| 90th percentile | 5.58 | 5.88 |
| Maximum | 8.06 | 7.64 |

The largest local change fell at 64 of the 84 sites. The 90th percentile still increased, especially relevant when looking for individual tufts that stand out. These short, camera-only steps isolate the distance fade at a fixed budget. A separate CPU test tracks the actual interpolated distance and density during automatic quality changes over 0.6 seconds.

![The same verge over the final two metres, sampled every half metre. Original above and revised below.](../images/sideways-grass-fade-steps.jpg)

The median sum of the GPU meadow passes over the 16 poses was 0.214 ms before and 0.204 ms after. The 95th percentile was 0.216 and 0.610 ms. This short replay establishes the typical cost for this camera. It does not establish sustained frame rate or tail cost in a complete rally.
