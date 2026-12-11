# Forest crown coverage and stable near needles on Mancave

During a native Terrain Fly playtest on 11 December, the RTX 5070 Ti rendered the Swiss biome at seed 1 with Norway spruce and grass. The original fullscreen output was 3840 × 2160. The comparison used the F4 poses at 2560 × 1440, with wind disabled. Saved images, pose files, cut traces and the pixel measurement scripts are in the Mancave folder `C:/dev/perf/2026-12-11-terrain-lod`.

## Distant crowns

At x 130.79, z −311.63, 139.61 m above ground, the valley floor showed through tall crowns along the opposite slope. The compute pass reduces the number of subpixel splats and increases each survivor's coverage weight. The vertex shader enlarged the footprint, then divided opacity by that same weight. Commit `e5b2c84c` preserves the compensation. In the rocky hillside crop, 15,230 pixels were at least 24 luma levels darker than the control without trees. The corrected image had 22,455 such pixels. The nearer crop changed from 126,176 to 126,760 at the same threshold. These counts include the effect of shadows.

## Near needles

The six F4 captures at x −2795.34, z 688.03, 14.1 m above ground keep the camera orientation fixed. Frame 9720 draws large voxel discs in the patch of needles that appears in frames 9699 and 9754. On replay, source work reached the limit of 2,097,152 cluster visits and individual trees kept gaining and losing the budget with zero page evictions. Assigning every intersecting branch the depth of its full radius produced stable discs in that patch. Ranking branches by their physical distance from the eye kept the fine needles visible at the marked position. Across 40 stationary frames after a 360-frame warmup, the control logged 65 on-screen geometry changes and the corrected cut logged zero. The corrected view used 1,907,201 of 2,097,152 source cluster visits. All ten saved images retained the detailed needles in the marked crop. The conservative traversal and resource costs still apply.

The local regression fixture `gpu_source_cut_inside_crown_respects_error_and_budget` exercises both source admission and a complete voxel fallback with the camera inside a branch bound. The replay separates a fixed camera warmed for 360 frames from a moving camera. No throughput figure is inferred from these captures.
