# Forest crown coverage and stable near needles on Mancave

During a native Terrain Fly playtest on 11 December, the RTX 5070 Ti rendered the Swiss biome at seed 1 with Norway spruce and grass. The original fullscreen output was 3840 × 2160. The comparison used the F4 poses at 2560 × 1440, with wind disabled. Saved images, pose files, cut traces and the pixel measurement scripts are in the Mancave folder `C:/dev/perf/2026-12-11-terrain-lod`.

## Distant crowns

At x 130.79, z −311.63, 139.61 m above ground, the valley floor showed through tall crowns along the opposite slope. The compute pass reduces the number of subpixel splats and increases each survivor's coverage weight. The vertex shader enlarged the footprint, then divided opacity by that same weight. Commit `e5b2c84c` preserves the compensation. In the rocky hillside crop, 15,230 pixels were at least 24 luma levels darker than the control without trees. The corrected image had 22,455 such pixels. The nearer crop changed from 126,176 to 126,760 at the same threshold. These counts include the effect of shadows. After integrating the sky and camera changes, the Cargo release retained 20,096 pixels above the 24-level contrast threshold on the rocky slope, 32% above the original. This is a contrast measurement and includes both coverage and lighting.

## Near needles

The six F4 captures at x −2795.34, z 688.03, 14.1 m above ground keep the camera orientation fixed. Frame 9720 draws large voxel discs in the patch of needles that appears in frames 9699 and 9754. On replay, source work reached the limit of 2,097,152 cluster visits and individual trees kept gaining and losing the budget with zero page evictions. Assigning every intersecting branch the depth of its full radius produced stable discs in that patch. Ranking branches by their physical distance from the eye kept the fine needles visible at the marked position. Across 40 stationary frames after a 360-frame warmup, the control logged 65 on-screen geometry changes and the corrected cut logged zero. The corrected view used 1,907,201 of 2,097,152 source cluster visits. All ten saved images retained the detailed needles in the marked crop. The conservative traversal and resource costs still apply.

The local regression fixture `gpu_source_cut_inside_crown_respects_error_and_budget` exercises both source admission and a complete voxel fallback with the camera inside a branch bound. The replay separates a fixed camera warmed for 360 frames from a moving camera. No throughput figure is inferred from these captures.

After the same 360-frame warmup, a matched forward flight moved 3.254 m in 40 frames. Among the 14 tracked spruces within 35 m, changes in admitted mesh parts fell from 74 to 8. Spruce 27715 retained its complete mesh for all 40 frames, compared with 30 in the control. The corrected run recorded zero source reservation refusals.

## Bright spruce near the left screen edge

At x −2400.30, z 755.10, the player marked pixel (874,1796) on a 3840 × 2160 frame. The camera was rotated about the same eye to center that location. Reprojecting the rays of a 1,494-pixel patch inside the shoot isolates the same foliage in either pose. At the edge the geometry diagnostic classified 1,473 samples as mesh needles. In the center the voxel representation covered about 86% of the patch. A control frame without trees kept the same background to within a single code value. Disabling indirect light and sun shadows separately preserved the discrepancy.

The mesh rasterizer widens needle bases by 0.6 px. A diagnostic isolated 359 edge pixels whose winning triangles extended more than five physical base edges, but bounding widening to those five edges gave other needles the same pixels. Mean luma of the edge shoot went from 29.33 to 29.40 out of 255, compared with 20.42 in the centered view. The experiment was discarded.

Four matched 2560 × 1440 runs used identical sky lighting, camera positions and spruce seed. The control measured a mean luma difference of 8.316 out of 255 between edge and center. Ranking camera detail by angular size at the same physical eye distance reduced the magnitude to 0.216. The median RGB of the same shoot was (9,24,20) in both poses. The median shift in its left outline between poses was one pixel of the original 4K capture. A separate replay of the near F4 after the camera-angle change kept the three nearest tracked spruces on exactly the same mesh parts, with zero changes in all 20 recorded frames and 1,907,201 source cluster visits.

## Black upper branches

With the camera at x 78.94, z −387.35, 40.57 m above ground, the upper branches of a spruce sampled a coarse canopy that hid almost the entire sky, even where individual needle shoots were exposed. The voxel shader retains the local sky light and also samples the sky above the branch. Up to four intervals in the branch volume estimate how much of that light reaches the needles. The path is fixed in world space.

On the matched 1440p forest capture the dark patch went from RGB (0,1,1) to (7,21,14). The lower branch went from (3,10,6) to (3,11,7). Rock and grass kept their original values. Across 98 warmed frames per variant on the RTX 5070 Ti, the median combined time of the voxel surface and shade passes went from 1.252 ms to 1.340 ms. Across the complete frames the median was 20.852 ms and 21.318 ms respectively. The separate pair with nearly equal peak VRAM (7,226 and 7,227 MiB) showed a 0.13 ms increase in the affected passes. This measurement compares only the sky fix on this forest view.
