# Voxel forest against baked card trees

24 December 2026. Joep: trees between about 20 and 60 m look like balls, the
forest should be sharp and fast.

## Branch cards on top of the voxels: rejected

A card tier between branch voxels and needles in the GPU forest (commit
c57ec76d, taken out in 61803437). Better near spruces, but hardly faster, and
in the arboretum its cards took 2114 pages where about 300 fit the source
cache: near pines stayed brown clouds with loose sticks for a trunk.

## What each kind of tree costs

RTX 5070 Ti, `terrain_fly --arboretum` at c57ec76d, Swiss, seed 115, 2560x1440
native, one view, camera still, 20 runs. GPU p50 in ms, two rounds, the second
in reverse order.

| Trees | Start | Above no forest | Low over the forest | Above no forest |
|---|---|---|---|---|
| none | 9.60, 9.74 | | 8.67, 8.61 | |
| voxel forest | 19.53, 19.87 | 10.0 | 20.02, 20.36 | 11.5 |
| voxels with branch cards | 18.87, 19.39 | 9.5 | 20.49, 20.35 | 11.8 |
| baked cards | 10.98, 11.06 | 1.4 | 13.03, 13.06 | 4.4 |
| strips only | 8.96, 9.04 | -0.7 | 9.57, 9.64 | 1.0 |

The voxel passes also ran, for about 2.1 ms, in the rows that draw no voxel
tree, and "none" kept one live tree, so all true costs are a little higher.
Shadows of the baked trees were cached in the measured frames. Motion was not
measured.

Up close the voxel forest looked best, with real needles; further away it was
dark, blurred and lumpy. Baked cards were sharp with clear trunks at every
distance, but their needles closed up into flat leaves.

## Result

The streaming forest can now draw baked cards without a GPU forest
(`KERN_FOREST_CARDS=1`), and halftoned mips keep the needles loose. Checked in
pictures on lavapipe only; GPU time of this mode is not measured yet.
