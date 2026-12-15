# Branch joints on baked woodland trees, 15 December 2026

Mancave, Windows, NVIDIA GeForce RTX 5070 Ti, optimized dev build.
The reference is the [wind balance capture](2026-12-15-wind-balance.md)
from `4068c747`. The joint capture uses the shared renderer changes on
`3852834e`. No mesh or atlas rebake. The camera script uses one player
in Lido Gardens, seed 1948, 14:00, clouds off and wind strength 0.35.

## Isolating branch motion

Load `street-tree.glb` through the same asset importer and
`Scene::register_tree_wind` as the Luau renderer. The oak at
(−97.5, 0.156, 81.2) has a scale of 1.033705 and yaw of 1.640842 radians.
The mesh shares 13,344 bytes of joint and triangle data across instances.
The inferred hierarchy has seven main branches and five laterals.
All 1,328 full-detail foliage triangles have a wood joint.

Sample `WindState::sample_tree_branch` at ticks 129 through 608 inclusive
(480 samples at 60 Hz). Transform the centres of the wood rings by the
joint and owner transforms, omitting root shear and camera attenuation.
Measure each tip's greatest 3D distance from its windless position.
The trunk stayed fixed. Main branch tips travelled 2.9 to 11.6 cm and
lateral tips 7.8 to 16.9 cm. Main pivots stayed within 0.01 mm of rest.
Lateral pivots travelled up to 2.4 cm with their parent. A separate GPU
fixture checks a two-joint pose against the CPU sampler.

## In-game check

Use root sway and blade flutter in both runs. Native 1280 × 720,
default temporal reconstruction, 120 frames per view at 60 Hz, one
readback per tick. The crown starts at tick 129. Repeat the linked
camera check on the H.264 reference and new PNG sequence, tracking
the same diagonal strip of bark by normalized correlation. Take
medians over ten frames. The crosswise span projects those positions
onto the normal to the strip. Leaf residual is the median local motion
over 50 ms after removing the motion of neighbouring patches.

| Lens | Bark span, px | Crosswise span, px | Leaf residual, px |
| --- | ---: | ---: | ---: |
| Crown, 26° | 4.92 → 5.73 | 1.18 → 5.31 | 0.401 → 0.422 |
| Play distance, 58° | 3.43 → 3.03 | 1.32 → 0.77 | 0.175 → 0.190 |
| Detail, 12° | 16.02 → 21.53 | 6.97 → 17.71 | 1.106 → 1.117 |

The dominant silhouette frequency stayed at 2.5 Hz in all six samples.
Each lens covers a different two seconds of the gust. In the play view,
the tracked strip moved slightly less with the joints enabled.
The image measurements include projection and temporal filtering.
They describe the tracked branch in these three shots.
