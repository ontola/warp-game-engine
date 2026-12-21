# Cheaper forest passes: shadow damage marks and wide crown families, 21 December

Mancave (RTX 5070 Ti), `terrain_fly --seed 1 --style lowland --at -21,-116,6,0.4,0
--size 2560x1440 --fly 300 --stationary`, one forest per run (`--oak-forest` and
so on, or the biome trees), `KERN_VEGETATION_QUALITY` high, medium and low at
1440p, and low-end: `--profile low` (720p, simple lighting) with quality low.

Two passes cost the same at every quality level, so they weighed most on the
low ones: sun shadow damage (oak 2.5 ms) and the forest selection (2.3 ms).

## Shadow damage

With wind every limb's caster changes each frame, and `mark` set its tiles one
atomic at a time in every clipmap level (levels 0 to 4 were wholly dirty,
4096 tiles each). It now ORs each 32-tile word of a row once. Oak high:
`shadow tile damage and clear` 2.54 to 0.31 ms. The marked tiles are the same
(`dirty_bounds_match_brute_force_tiles`).

## Forest selection

Timed inside the error cut: the fourth of its eight rounds took 1.26 ms (oak)
and 2.5 ms (spruce) for 3,000 to 6,000 tasks, against 0.45 ms for a round of
18,000. Those tasks are the grown crowns' group nodes: 32 children (spruce,
pine, birch), up to 16 (oak). One thread judged every child twice, and judging
one walks its chain of levels and projects each into every consumer, so a few
thousand threads ran long and alone on the GPU.

`fast_round_wave` now judges the children of all 64 lanes' tasks together
(up to 32 per task, 2048 per workgroup in workgroup memory), then each lane
finishes its own task with those choices, and keeps each child's consumer mask
for its second walk. That round: oak 1.26 to 0.40 ms, spruce 2.5 to 0.75 ms.
The task counts per round and the pictures are the same as before (mean
difference 0.00 to 0.06 except oak high, 0.7, from the faster frame's budget
feedback).

## Large trees' camera splats

The low-end gap was the splat passes still running after their end
timestamp: `terrain_fly` now writes each root pass's start and end (`spans`
in the gpu json), and the hole sat between `voxel splats` and its raster
(1.9 ms) and the sun map splats and theirs (2 ms). One workgroup makes each
tree's splats; at low quality 512 branch slots leave the near trees whole, so
64 of 7,300 trees made 43% of the splats (the largest 28,700) and those
workgroups ran long and alone.

`voxel_splat_tree_list` now gives a tree one worklist entry per 256 bricks
(at most 64, the last takes the rest) and each workgroup takes its share of
the brick loop. Same splats (the stored count moves with the budget feedback
only), pictures equal to main.

Tried for the sun map splats as four workgroups per tree, each taking every
fourth run of cells: low-end gained 0.3 ms but high lost 1.8 ms, since every
far tree paid the setup four times. That needs a list of the large casters
first, as the camera pass has; not in this change.

## Frame GPU ms, main / shadow and selection / with the splat split

| forest | high | medium | low | low-end |
| --- | --- | --- | --- | --- |
| oak | 19.9 / 16.5 / 16.8 | 19.6 / 17.3 / 16.2 | 17.6 / 15.1 / 14.1 | 11.2 / 11.3 / 9.1 |
| spruce | 19.0 / 18.0 / 15.9 | 18.4 / 16.2 / 15.1 | 16.3 / 14.1 / 13.2 | 9.8 / 8.9 / 7.8 |
| birch | 21.1 / 18.6 / 18.8 | 20.3 / 17.8 / 17.7 | 15.9 / 14.8 / 14.7 | 10.2 / 9.5 / 8.3 |
| pine | 21.4 / 19.1 / 19.0 | 19.5 / 17.2 / 16.9 | 15.8 / 13.7 / 13.6 | 10.2 / 9.6 / 8.2 |
| biome trees | 11.4 / 11.4 / 11.6 | 11.3 / 11.2 / 11.4 | 10.4 / 10.4 / 10.5 | 5.7 / 5.5 / 5.6 |

Runs vary by about 0.3 ms; the biome trees have no grown crowns and do not
change.
