# Rock that turned green from afar

2026-12-25, headset playtest of Chopper Duo: a slope with hardly any trees was
plain grey through the zoomed sight and blotched grey-green without zoom.

`field_surface` thinned rock and scree by pixel size (`weather`, from 57819a07,
between 0.21 and 0.81 m a pixel, on slopes with an up of 0.48 or more): to 46 %
low down and 76 % high up, with 13 m pockets of soil. It hid bright triangles
around single exposed vertices. The noise at rock edges (tree-radius log of
the same day) does that without moving the average, so the term is gone.

Terrain Fly, seed 1, swiss, compact shading, lavapipe, slope at (-1100, 0) from
about 350 m, drawn 480 and 1920 pixels wide. Mean colour of the slope:

| | red | green | blue |
| --- | --- | --- | --- |
| 480 wide, before | 135.1 | 131.4 | 107.5 |
| 480 wide, now | 144.3 | 138.5 | 121.0 |
| 1920 wide, now | 143.9 | 138.1 | 120.6 |

1920 wide still had some of the thinning before (135.6, 131.6, 109.1); nearer
than 0.21 m a pixel nothing changed. Far mountains show more bare rock than
they did. Two views of 1 to 5 km showed no bright triangles coming back.
