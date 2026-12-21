# Valley tree silhouettes and pine trunk shadows, 21 December 2026

Mancave, Windows, RTX 5070 Ti, Vulkan. The player captured the arboretum
at `9953bac4`. The changes here are based on `d3a19b6c`. The F4 views
use Swiss seed 115, one camera at 3840 x 2019, native TAA, one sample per
pixel, desktop automatic detail, mixed species and ages, 62% density,
40% wind and 1100 m tree range.

## Valley

F4 1797848987164 points to (449, 954). The ground renderer used ellipses
for every tree. The new path uses the side and overhead masks from the
same strip atlas as the inspection modes. A local asset check loaded all
24 desktop cooks and checked 96 masks across the desktop and low GLBs.
Each contained both covered and empty pixels. A CPU check of the shader's
32-bit site hash arithmetic matched the 64-bit placement hash on 100,000
signed cell pairs.

The placement test starts at XZ (1420.5067, 2086.7756) and advances 33 m
along the camera's horizontal heading. Of 10,765 sites in the destination
handover band, 536 changed inclusion under the previous hash decision.
With the guard margin, zero changed inclusion. This CPU test counts sites
in all directions. It does not measure visible pixel changes.

## Trunk

F4 1797849060433 points to (1917, 1153). The sun is behind the camera
on its right. The sun pass passed a zero camera texel size, which also
excluded stems from the narrow strip path. Thinning could drop cells
and expand survivors into round spots. Classify stems independently of
camera thinning and offset the bark receiver by 0.1875 m along the light
ray when the mesh receives a voxel shadow.

The playtest was still active during validation. Headless before and
after captures and GPU timings for these changes remain unverified.
