# Grass and trunk feedback, 23 December 2026

Compared 43fe2e7f with 445cbdef on Mancave (Ryzen 5900X, RTX 5070 Ti,
Vulkan). Release `terrain_fly`, Swiss seed 115, high vegetation quality,
normal lighting, grass, 420 m tree radius, one native view, one sample
per pixel, TAA off and wind zero. The headless stills match the
2738 × 1440 render size from the playtest log. The window presented
3840 × 2019. Headless runs kept the default LOD scale. The live trunk
view showed 1.10.

Replay with `--from terrain-fly-<id>.json --style swiss --seed 115 --grass
--tree-radius 420 --upscale native --taa 0 --wind 0 --size 2738x1440
--stationary --fly 125 --fly-times timing.json --fly-shot view.png`.
The original F4 pairs and comparison images are on Mancave under
`C:/dev/perf/2026-12-23-grass-flight`. For the descent use the first
camera, remove `--stationary` and set `--fly 150 --speed 190.735 --size
1600x841`.

| View | F4 id | GPU p50 before → after (ms) | GPU p95 before → after (ms) |
| --- | --- | --- | --- |
| 55 m above the meadow | 1798013514550 | 11.21 → 9.63 | 12.53 → 10.38 |
| Looking down from 1.7 m | 1798013546112 | 8.43 → 8.51 | 9.08 → 9.37 |
| Forest trunk on a 23° slope | 1798013615236 | 16.65 → 15.62 | 18.08 → 16.97 |
| Descent at 190.735 m/s | 1798013514550 | 11.47 → 8.48 | 14.55 → 9.82 |

Each row pools the last 75 GPU timestamp intervals (`covered_ms`) from
two runs per version. This excludes startup, warmup and CPU readback.
The descent measures its final 75 samples, which include low flight.
A separate untimed run saved every tenth frame to inspect the approach.
None of these cases consistently meets the 8.33 ms target.

## Image checks

- The streaming worker thinned entire cells at its moving edge. The new
  shader retains coverage at overlapping roots and fades them by eye
  distance. The terrain carries the colour and tuft lighting from above.
  The two 110 × 50 strips across the first mark (x 913–1022, y 724–773
  and 774–823) had median 8-bit luma 127 and 59 before, 74 and 70 after.
- A first terrain match left the backlit field pale at grazing angles.
  At `--at 1880.3,-127.54,2.4,3.729,-0.13` and 1600 × 841 the median
  RGB in two strips (x 320–749, y 290–299 and 350–359) was (81,91,54)
  and (50,83,20). With transmitted pigment and less surface glare those
  medians are (53,83,25) and (49,82,19). Also inspected the reverse yaw.
- The near black lattice came from opaque grass shadow volumes. Replacing
  them with directional tuft occlusion reduced the share of luma below
  22 in the 360 × 360 region starting at (980,350) from 44.91% to 0.18%.
  The tree shadow at left remains. A grass-only run confirmed it disappears
  when removing trees. The tuft estimate cannot trace each moving blade.
- The central trunk used a plain, flat-shaded primitive. Shared side
  normals, root flare, procedural bark and the bark receiver bias removed
  its repeated triangular bands. The lower stem stays closed and fits
  the cluster limit. Fine leaf and blade edges can still shimmer.

The focused release checks passed (63 renderer including the composed
shaders, one explicit GPU selector fixture and 18 Terrain Fly tests).
The GPU fixture varies only camera height and verifies the absence of a
second grass shadow caster.
