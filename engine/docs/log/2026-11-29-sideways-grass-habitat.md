# Grass growth on the right-hand rally bank

29 November 2026. Native Sideways experiment on `codex/sideways-vegetation-performance`, based on `9dd03e5a`. Data from the one-kilometre, seed 4242 fixed-camera stage in the [forest comparison](2026-11-29-sideways-vegetation-performance.md). The original solo frame was 1920 by 1080 on Mancave (RTX 5070 Ti, Vulkan, native TAA, windswept meadow). The camera was at (41.01, -2.61, -287.34) facing (39.11, -3.76, -296.34). The new measurements are CPU measurements of the same terrain.

![Game image and the old and new slope response at the same roadside bank](../images/sideways-grass-habitat.jpg)

## Why patches followed the terrain mesh

The source tufts already have rounded footprints, individual blade anchors and random yaw. A separate gate in meadow generation compared the supporting face's vertical normal component to 0.7. As the two-metre terrain grid crossed that threshold, every tuft on a face could disappear at once. The central panel reproduces the boundaries of the grass islands in the game image using just that gate.

The new field samples the slopes on both sides of each vertex and interpolates their estimated steepness across the face. A smooth response from 0.56 to 0.82 controls blade growth. In the first trial, a range of 0.62 to 0.86 gave only 9.7% average growth on the photographed bank.

## Same-camera check

The two right panels project the original terrain under the same camera. The crop spans x = 1460..1900 and y = 0..320 in the original image. Of 35,200 sample positions, 26,749 hit terrain at least three metres from the road. These span 82 faces. The mean slope growth factor went from 34.67% to 33.50%. 93.92% of those sites now have an intermediate factor between 10% and 90%. This measures the growth rule before drawing, lighting and plant occlusion.

For each of 89 visible edge midpoints, samples were taken one centimetre either side. 42 edges gave a full 100-percentage-point jump in the old field. The largest change across any of the 89 edges in the revised field was 0.48 percentage points.

In the crop, 233 of 622 candidate roots passed the old slope gate. All 622 can now support a tuft, with shorter blades at marginal sites. Across the full 250 metre circle around the solo camera, using the native and distant terrain and the same three-metre road setback, the count went from 920,430 to 924,199 (+0.41%). Within the camera frusta the increase was 1.4% to 1.6% across the solo and four-player views. In the nearest 100 metres the corresponding frustum counts increased 5.3% to 6.2%. These counts exclude occlusion and LOD selection. The GPU field uses the existing terrain sample and the native photographed-grass path caches one additional float per terrain vertex. The occupied Mancave GPU prevented a new matched render or frame-time measurement.

The rock mesh adds small-scale relief over the surface used to anchor the grass. A separate projection of the detailed source mesh sampled 2,431 positions over formerly eligible faces. Absolute height differences had a median of 8.6 cm and a 95th percentile of 19.9 cm. At 44% of those positions the rock stood more than 10 cm above the supporting surface. This can hide short blades locally even after the habitat boundary is smooth. The measurement excludes plant occlusion and terrain LOD selection.
