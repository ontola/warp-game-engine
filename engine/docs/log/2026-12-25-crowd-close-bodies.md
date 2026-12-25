# Close spectators: two smaller bodies and a tight view test, 25 December 2026

The slowest Growing Guns frames with four players (seed 52, 4K, RTX 5070 Ti)
spent 7.4 ms more than the middle half in "warp humans", 3.5 ms with one
player (commit 6a89e39). The pass draws the crowd.

**What they hold.** A count on the CPU of the shader's own selection, four
views at 4K: from tick 215 to about 300 of the bench a new round starts and
all four players stand in the stands. Each view then has 134 to 182 people
taller than 170 pixels, 625 together. Every one got the full body of
58,918 triangles: some 37 million. In the ticks before, during the fight, there were none.

| Projected height, first view | People |
|---|---|
| 170 to 300 pixels | 72 |
| 300 to 500 | 37 |
| 500 to 1,000 | 21 |
| Above 1,000 | 52 |

Most of the last group stood beside or behind the camera: the view test let
people through up to four body heights outside the picture, measured in clip
space, which close to the camera is nearly everyone.

**Changes.**

- Two smaller bodies, 9,329 and 21,935 triangles, for 170 to 340 and 340 to
  1,000 pixels (see [Warp Humans](../warp-humans.md)).
- The view test is a sphere of one body height around the middle of the body,
  against the four side planes.
- The largest people are drawn first. The order was farthest first, so a full
  stand shaded nearly everyone behind the front row for nothing.

**Pictures.** Lavapipe, 3840x2160, one view in the stands, without TAA: 0.6%
of the pixels differ by more than 16 of 255, on edges and folds. Plain
simplification was not good enough: it smeared the iris over the eye (black
eyes) and dropped the brows. Texture coordinates now count as error, and eyes
and brows are kept whole.

Not measured yet: the GPU time on the RTX.
