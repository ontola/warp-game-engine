# CPU peaks when terrain changes detail

The slides of [25 December](2026-12-25-tree-brightness-and-terrain-slides.md)
swap patches at most four times a second, so each swap is larger.

**On Mancave** (RTX 5070 Ti, driver 621.47, card forest, seed 1, 2560x1440
native, 900 frames at 80 m/s with a frame a tick, two runs, first 200 frames
left out), in ms:

| | GPU p50 | terrain build p50 | CPU p50 / p95 / largest | terrain on the CPU, largest |
| --- | --- | --- | --- | --- |
| 1a5230fc, before the slides | 6.45 / 6.47 | 0.43 | 3.4 / 6.0 / 7.6 and 8.8 | 4.9 and 5.4 |
| 11798ed6, with them | 6.11 / 6.07 | 0.06 | 2.3 / 6.4 / 11.9 and 11.5 | 9.5 and 9.0 |

Standing still the GPU costs 5.8 to 5.9 ms in both. Timers in the update put
90 % of a slow one in `ProceduralTerrain::plan`, about 0.57 us a changed patch;
the uploads take 0.13 ms.

That flight is harder than play: it renders some 150 frames a second and moves
1.33 m in each, so a quarter of a second holds up to 50 m, and it ends up
skimming the ground at 1.7 m. Up to 19,000 of 24,576 instances change per swap.

**Changed.** The old ground under new patches goes into one list instead of
one allocation a patch, and one map is gone. A pool that slowly fills now
coarsens the ground by 2 % at a time, not 10 %. The same flight simulated
without a GPU in the cloud, three runs, `plan` in ms:

| | p99 | largest |
| --- | --- | --- |
| skimming, before | 8.8 to 9.0 | 14.1 to 15.8 |
| skimming, now | 6.7 to 7.3 | 8.8 to 11.7 |
| 60 m above the ground, before | 4.3 to 5.7 | 9.9 to 23.9 |
| 60 m above the ground, now | 4.0 to 4.1 | 8.0 to 9.9 |

As many patches change per swap as before.

**Mancave again**, same flight, 87d284bc against 08405943 (which also holds
other merges of main), p50 / p95 / p99 / largest in ms:

| | CPU frame | terrain on the CPU |
| --- | --- | --- |
| 80 m/s, before | 2.2 / 6.1 / 9.2 / 12.7 | 0.1 / 4.0 / 7.0 / 10.1 |
| 80 m/s, now | 2.2 / 5.4 / 7.7 / 10.0 | 0.1 / 3.0 / 5.4 / 6.8 |
| 30 m/s, before | 2.0 / 3.4 / 6.1 / 7.4 | 0.1 / 1.1 / 4.0 / 4.8 |
| 30 m/s, now | 2.1 / 3.5 / 6.0 / 7.5 | 0.1 / 0.9 / 3.6 / 4.4 |

30 m/s here is about 75 m/s by the wall clock, close to play (one run each):
there it makes no difference to the frame. GPU time is the same.

**Rejected.** `Sample::error` counts 0.86 of a cell for the ledges of steep
rock. Measured square to the face the 90th percentile is 0.21 (1 m cells) to
0.51 (6 cm). At 0.55 instead of 1.2 the pool overflows less (all ground at most
1.64 times coarser instead of 2.27 near a cliff), but the rock in the
foreground was visibly less crisp at 720p, also where the pool had room.

## Correction, the same day

`changed` was also sorted with `sort_unstable`, because it looked free. A slot
that a swap lets go of and takes again is in that list twice, hidden first and
shown second. The unstable sort sometimes turned the two round, and the patch
stayed hidden: square holes in the ground that showed grey, found in Chopper
Duo after a restart of Ridge Watch (a30eb4db). The sort is stable again, and
`every_patch_of_a_swap_is_there_after_it` checks what is uploaded.
