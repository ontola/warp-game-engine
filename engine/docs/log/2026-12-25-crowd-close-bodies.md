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

## On the RTX

RTX 5070 Ti, 3840x2160, headless, `growing-guns bench --seed 52 --frames 300`,
old e6d70d54 against new 11a65e9e, alternating, GPU milliseconds. Every run:

| Players | Run | Median | p95 | Warp humans, mean | Warp humans, extra in the slowest frames |
|---|---|---|---|---|---|
| 4 | old 1 | 9.63 | 19.30 | 2.21 | +7.52 |
| 4 | new 1 | 9.37 | 11.10 | 0.92 | +1.59 |
| 4 | old 2 | 9.62 | 19.05 | 2.21 | +7.51 |
| 4 | new 2 (disturbed) | 9.76 | 11.49 | 0.93 | +0.57 |
| 4 | old 3 | 9.63 | 18.84 | 2.20 | +7.47 |
| 4 | new 3 | 9.44 | 10.73 | 0.92 | +1.36 |
| 1 | old 1 | 7.03 | 10.66 | 1.45 | +3.45 |
| 1 | new 1 | 6.94 | 8.17 | 0.93 | +0.84 |
| 1 | old 2 | 7.01 | 10.75 | 1.44 | +3.44 |
| 1 | new 2 | 6.99 | 8.19 | 0.94 | +0.76 |

The medians and p95s of both versions are somewhat too high: at these commits
the transparency pass, when it drew nothing, read back the time of an earlier
pass. The fall in "warp humans" does not depend on that. In the second new run
something else used the card for a moment (shade +1.68 ms in frames 230 to
246). CPU times of this session are not usable.
