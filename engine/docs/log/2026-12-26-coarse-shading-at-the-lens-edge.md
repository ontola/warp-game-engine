# Coarse shading at the edge of a headset's view, 26 December

A flat picture spends more pixels on each degree towards its edge: at 40
degrees from the axis 1.7 times as many as in the middle along the radius, 1.3
times across it. In Chopper Duo's gunner camera half of all pixels lie past
40 degrees, and shade is over half of the GPU frame.

`Renderer::set_edge_shading(gpu, degrees)`: past that angle the compact shade
runs once for a block of 2 x 2 pixels (`shade_compact_edge`). Pixels of a
block that show another object, material or distance are shaded on their own,
so outlines stay sharp. `shade_compact` leaves those tiles of 16 x 16 pixels
alone. Geometry, trees' alpha, people and the HUD keep every pixel. Chopper
Duo uses 40 degrees in the headset; `RW_EDGE=0` turns it off for a comparison.

Software renderer, the village through the camera, 900 x 900 an eye: inside
the circle no pixel changes; outside it rock and grass lose their finest
relief, because textures are filtered for the block.

RTX 5070 Ti (Mancave, 697d7663), headless, two eyes of 1822 x 1962 native, no
scaling, 1,800 frames, mean of two runs, GPU ms, off | 40 degrees:

| Scene | p50 | p95 | Shade, both dispatches |
| --- | --- | --- | --- |
| Gunner's camera, The Pass | 9.10 \| 8.39 | 10.83 \| 10.08 | 5.36 \| 4.37 |
| Gunner's camera, road to the village | 9.13 \| 8.11 | 10.06 \| 9.12 | 5.65 \| 4.67 |
| Gunner's camera, city | 6.92 \| 6.65 | 7.87 \| 7.50 | 2.53 \| 2.28 |
| Pilot, The Pass (one run) | 6.84 \| 6.49 | 8.00 \| 7.75 | |

On The Pass 32 to 53 of 1,800 frames took over 11.1 ms, now 4 to 6. At 30
degrees The Pass falls to 7.79 / 9.41, shade 3.81.

Enlarged, shadow edges and kerbs past the circle show steps of two pixels and
a zebra crossing loses its stripes. Whether that shows through the lenses is
still open.

The Quest 2's lenses hide 9.1% of each picture (52 triangles an eye, Virtual
Desktop's runtime, first read on 26 December). `Renderer::set_lens_mask`
leaves those pixels out of every pass; its gain is not measured yet.
