# Rock movement on approach, 22 December 2026

Mancave, RTX 5070 Ti, Vulkan. The reference is `794e6b9d` and the
candidate is this commit. The Swiss 115 meadow outcrop in the
[earlier flight](2026-12-22-meadow-rocks.md) seemed to grow as the
camera approached. The small change in average brightness between
successive frames missed the movement.

## Compare the same ground

For x = 1432 + i / 8, z = −1543 + j / 8, sample 192 × 128 points
at each cut. Use points whose rock weight at 0.0625 m is at least
0.5 in the build being measured. Compare each height with its
0.0625 m height. The reference has 9,655 points, the revision 9,721.

| Cell size | Reference mean signed difference | Revised | Reference p95 absolute difference | Revised |
| --- | ---: | ---: | ---: | ---: |
| 1 m | −36.7 cm | −12.2 cm | 59.2 cm | 29.0 cm |
| 0.5 m | −20.1 cm | 0.0 cm | 33.3 cm | 0.0 cm |
| 0.25 m | −9.9 cm | 0.0 cm | 17.6 cm | 0.0 cm |
| 0.125 m | −3.7 cm | 0.0 cm | 8.3 cm | 0.0 cm |

On each split, the last signed noise band turned into a folded
one with positive mean while a new band appeared. The raised surface
moved the shaded face. Keeping joint depth and width fixed near the
camera, filtering the height at 0.5 m on exposed shelves, and adding
the expected remaining rise once kept the sampled points in place.
The fine bands still contribute to the normals. Interpolation across
triangles and the outer levels can still change the image.

## Selection

Sampling stable heights is only part of the fix. The grid must also
resolve the edge before it fills much of the screen. A minimum error
of 18 cm on 0.25 to 1 m cells with up above 0.8 resolved the edge,
but the existing 30° turn test needed up to 3,965 new patches against
4,041 in its offscreen comparison, missing its 10% saving. Limiting
the extra refinement to 0.5 and 1 m cells left 54 of 90 probes in
0.5 m cells at the start of the approach. With a 14 cm floor on
0.25 to 1 m cells on shallow outcrops (up above 0.96), the turn
test needed 2,099 against 2,571. All 90 probes were in cells of
0.25 m or less from the start. The test samples the crest after
0, 14, 28 and 42 m of flight.

## Replay

Headless `terrain_fly --arboretum`, optimized dev build, mixed forest
with automatic detail, 1600 × 842 native TAA, one view and one sample
per pixel. Start at (1393.572, 91.529, −1549.1415), yaw −106°,
pitch −6.8°, vertical FOV 60°. Warm 18 frames, fly 180 ticks at
14 m/s, keep every second frame. The synchronized crops show the
near side already in shade at the start of the new clip.

All 22 focused terrain and shader tests passed. In a separate
1280 × 720 Swiss 115 `rock-close` capture, CPU and GPU positions
agreed for all 489,412 vertices. No patches overflowed.
