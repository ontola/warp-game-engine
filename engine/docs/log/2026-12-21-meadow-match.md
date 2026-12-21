# Meadow colour and tree detail on approach, 21 December 2026

Compared with `473c6352` on Mancave, Windows, RTX 5070 Ti, Vulkan.
Headless arboretum, Swiss seed 115, one camera at 3840 x 2019, native
TAA with one sample per pixel, desktop automatic detail, mixed species
and ages, 62% density, 40% wind and 1100 m tree range. Replayed F4
cameras in the optimized dev build. All colour measurements use the
displayed 8-bit RGB values.

## Grass

In F4 1797856544599, the camera was about 191 m above the meadow.
Planar range checks still admitted a disc of blades and changed the
turf directly below it. The new fade includes height. The turf uses
the mean pigment of the triangular blade with the same patch tints.
Filtering the tints as individual blades disappear softens the blocks
of dry and green grass from above.

For the overhead view, sample every third pixel in the window from
(1460, 780) to (2410, 1530) about (1920, 1133). Keep G > 50, G > R
and G > B + 12 to suppress shadows and rock. The slope measurements
are 96 x 96 windows at the player's two marks in F4 1797856376788 and
1797856380267. Each stationary run had 18 frames.

| Region | Baseline RGB | New RGB |
| --- | --- | --- |
| Overhead, radius below 160 px | 93.3, 112.1, 64.6 | 86.1, 98.4, 58.5 |
| Overhead, radius 335 to 400 px | 72.4, 97.0, 45.3 | 88.5, 99.9, 59.7 |
| Slope, distant | 69.1, 90.6, 41.0 | 73.4, 85.9, 51.1 |
| Slope, close | 82.9, 96.2, 63.3 | 77.5, 90.8, 59.9 |

The green difference across the disc fell from 15.1 to 1.5. The slope
windows include different plants and angles. Blue still differs by 8.8
between the marks, down from 22.3.

## Row of trees

F4 1797856446012 and 1797856448830 frame the row at about 173 and 103 m.
From the first view fly forward at 120 m/s for 41 frames after 18 warmup
frames. Log the cut every frame and save a PNG every fourth frame.
Follow root 8653. Measure a projected 8 x 7 m box centred 8.5 m above
its base, including any visible background.

The baseline swapped 63 groups in one step between frames 9 and 10.
Using the same per-level shadow offset for virtual leaves and voxels
alone reduced the mean green drop from 10.7 to 7.2 over frames 8 to 12.
With staggered source selection, the largest one-frame change is six
groups. The same 8 m interval goes from 96.5 to 96.0. All 64 groups
draw source geometry by frame 23. The largest green change between
successive saved frames across the full approach fell from 10.7 to 2.1.
