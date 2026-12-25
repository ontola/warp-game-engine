# Trees as light near as far, and terrain that slides

2026-12-25, after a headset playtest of Chopper Duo: trees turned darker
between about 300 and 100 m, and the ground was seen to morph with distance.
Cloud container, lavapipe; no frame times on a real GPU yet.

## Trees

One tree group in Terrain Fly (seed 1), mean brightness of its green pixels
from 80, 160, 320 and 600 m, compact shading. Compare within a row only; the
rows come from different probe builds:

| | 80 | 160 | 320 | 600 |
| --- | --- | --- | --- | --- |
| before | 63.8 | 61.5 | 68.9 | 95.5 |
| compact leaf light only | 49.9 | 47.7 | 53.7 | 74.0 |

Two causes. The second row fixes a fault of the compact path alone (leaves
let no light through and took their sun shadow without the near detail) and
does not by itself close the gap. The gap is the strips' normals, which all
point up: they sent back 1.13 to 1.5 times the model's light. `light_on` in
`card_forest.rs` works out that ratio for the scene's sun height and takes it
out of the strips and the painted canopy; the total light is then 0.93 to
1.01 of the model's from the three directions measured (full shading).

## Terrain

Before, a patch slid from its parent's or children's cut in 0.35 s. Corners
and edges beside patches that did not slide jumped, and a patch replaced in
mid slide jumped too. Now every patch starts from the ground on screen
(terrain.md).

Vertices read back over 269 frames at 60 Hz, swiss style, seed 1, headset
settings (36 px cells, 700 px a radian), 60 m/s forward. 6000 fixed points at
60 to 4000 m; how many move further than this in one frame, on average:

| | 0.25 px | 0.5 px | 1 px | 2 px | largest |
| --- | --- | --- | --- | --- | --- |
| ahead, before | 0.14 | 0.09 | 0.04 | 0.01 | 5.96 px |
| ahead, now | 0.04 | 0.01 | 0.00 | 0.00 | 1.40 px |
| behind, before | 3.29 | 1.39 | 0.55 | 0.14 | 6.17 px |
| behind, now | 2.36 | 1.06 | 0.39 | 0.06 | 4.28 px |

The total movement is the same (0.064 and 0.065 px/s): it is spread, not
gone. Behind the camera ground gets coarser, and what lies between the new
patch's points goes at the swap. Sliding the fine patches down before they
are replaced would remove that; not done.

A finer mesh is no way out: showing at most 1 px of error needs 65,000
patches there, and the pool holds 24,576.
