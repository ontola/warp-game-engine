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

The gain on the RTX and the look through the lenses are still open.
