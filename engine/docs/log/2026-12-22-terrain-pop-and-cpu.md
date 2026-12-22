# Terrain pop-in and CPU time, 22 December

Mancave (RTX 5070 Ti), `terrain_fly --no-trees --size 2560x1440 --fly 300
--speed 80`, alpine (`--seed 3 --style alpine --at -21,-116,60,0.4,0`) and
lowland (`--seed 1 --style lowland --at -21,-116,30,0.4,0`). Pop-in: the
alpine flight at 1080p and 40 m/s with a picture every frame, counting pixels
that change by more than 15 levels in one frame more than they did in the
frame before (a sudden change, not motion).

## Pop-in

- Far patches never slid: `morph_max_cell` was 2 m. Their geometry moves
  about a pixel, but snow, rock and water come from the patch's vertices, so a
  far slope's snow line jumped when its detail changed. The worst frame of the
  main build (3,600 pixels) is that.
- Nothing but the position slid on any patch: the surface attributes swapped
  at once. The build shader now starts them where the old patch had them (the
  coarse parent's points and its triangles, or the finer cut) and mixes them
  with `morph_t`, like the position.
- `morph_max_cell` is unlimited by default and `morph_max_patches` 4096
  (was 768): the patch build pass goes from 0.10 to 0.34 ms in the alpine
  flight.

Worst frame 3,601 to 1,806 pixels. The four worst frames of main (3,601,
2,394, 2,005 and 1,257) are 194, 851, 424 and 1,123 here.

## Fewer patches on rock

`Sample::error` counted the strata ledges on every rock surface, but
`eval` only pushes them out of steep faces (`up` below 0.8). Within about
100 m of an alpine camera all rock asked for the finest (6 cm) cells. The
ledge term now uses the same steepness, from `up` 0.9 down. The worst new
patches per 30 degree turn in `turns_change_far_fewer_patches_than_with_eightfold_offscreen`
(default style, 5K view) fell from 4,991 to 1,993.

Alpine at 1440p still wants about twice the pool (24,576 patches) when the
camera skims a slope, mostly 6 and 12 cm patches near it: the error bound of
the large shapes also grows with the cell, so the error test asks for cells
of a pixel or two there. Not changed here.

## Patch choice on a thread

`ProceduralTerrain::select_in_background` moves the selection (quadtree,
balance, stitches, sample cache) onto a worker thread. A frame plans from the
last finished selection and asks for the next one, so the shown patches trail
the camera by a frame or two; the first selection is waited for. Inline on the
web. `background_selection_matches_the_inline_one` checks that it ends on the
inline selection and shows nothing in between. Terrain Fly turns it on.

## Result, main / this change

| | alpine | lowland |
| --- | --- | --- |
| terrain CPU ms, p50 | 5.34 / 1.37 | 1.32 / 0.30 |
| terrain CPU ms, p90 | 8.82 / 3.91 | 1.62 / 0.37 |
| terrain CPU ms, max | 12.0 / 6.8 | 2.2 / 0.6 |
| headless frame ms, p50 | 17.1 / 13.1 | 9.9 / 8.2 |
| GPU ms | 6.26 / 6.41 | 3.32 / 3.28 |

What is left on the frame is `plan`: swapping instances when a selection
lands. Alpine shading (`shade terrain`, 2.7 ms of 6.3 GPU ms) is the next
cost.
