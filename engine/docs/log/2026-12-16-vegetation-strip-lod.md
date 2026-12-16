# Fitted strips for distant woodland

16 December 2026. Mancave, Windows, RTX 5070 Ti, Vulkan. Base
`b308a900` with the tree strip changes in this commit. Optimized dev
build. Reproduce with `cargo run --locked -p assets --example tree_strips -- OUT_DIR`
and `cargo test --locked -p assets --test tree_impostor -- --nocapture --test-threads=1`.

## What the silhouette saves

Six shipped phone forms each of spruce, pine, birch and oak, two views
per form. The full-box control fits one padded rectangle tightly around
each view. The strip mesh uses the identical atlas and fits up to six
non-overlapping rectangles to each side. The CPU test checks every
nonzero-alpha texel against the emitted UVs. No covered texels were
lost and no texel was drawn twice within a view.

| Across 24 forms | Full boxes | Strips |
| --- | ---: | ---: |
| Triangles | 96 | 554 |
| Enclosed atlas texels | 541,463 | 346,133 |
| Sum of plane areas (m²) | 2,707.7 | 1,716.0 |

This removes 36.6% of the plane area. It is a proxy for avoided fill.
The two views can still overlap each other and different trees can
occlude one another. The Warp Theft Auto fixture `forest-stand-low.glb`
has 1,679 near triangles and 352 strip triangles for 15 trees.
`street-tree-low.glb` goes from 228 to 62 including 38 unchanged
prop triangles.

The separate `gpu_lit_forward_hands_off_to_tree_strips` test uses a
single Warp Theft Auto oak from `slope-tree-low.gltf` at 256 × 256 native
in lit forward rendering. Two renders with diagnostic tints after the
bake gave 190 triangles and 4,304 red pixels near (about 130 pixels
tall), then 20 triangles and 86 green pixels far (about 18 pixels tall).
Neither frame contained pixels of the other tint. Run this opt-in check
alone with `cargo test --locked -p assets --test tree_impostor gpu_lit_forward -- --ignored --nocapture`.

## GPU cost

One static view of 3,151 trees on a slope with a two-triangle ground
plane. Native 1280 × 720, no upscaling, default full renderer, identical
camera, lighting, positions and orientations. Force the whole hillside
to each representation to isolate its cost. Each of three runs discards
16 warmup frames and takes 31 GPU timestamp samples per representation.
Columns report the three run medians in milliseconds. Raster includes
the occluder and remaining raster passes when split. The sum covers
instrumented GPU passes only. It excludes startup and image readback.

| Forced representation | Triangles | Clusters | Main raster (ms) | GPU pass sum (ms) |
| --- | ---: | ---: | --- | --- |
| Phone meshes | 415,202 | 15,623 | 0.160 / 0.160 / 0.160 | 0.944 / 0.941 / 0.941 |
| Full boxes | 12,606 | 3,152 | 0.076 / 0.077 / 0.077 | 0.620 / 0.619 / 0.618 |
| Fitted strips | 72,720 | 3,152 | 0.060 / 0.061 / 0.060 | 0.613 / 0.612 / 0.611 |

Compared with full boxes, the median raster time falls 22% but the
pass sum falls only 1.1%. Most of the gain over the phone meshes comes
from switching to whole-tree projections. Full boxes and strips have
0.99965 RGB SSIM in this view. The projected crowns look slightly fuller
than the phone geometry. These numbers do not predict mobile performance,
bake time, or frame time in a game where only the farthest trees switch.
