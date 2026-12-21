# Forest lighting and coverage in flight, 21 December 2026

Compared with `23a596ae` on Mancave, Windows, RTX 5070 Ti, Vulkan.
Headless arboretum in the optimized dev build, Swiss seed 115, one
3840 x 2019 view, native TAA, one sample per pixel, mixed species and
ages, automatic desktop cut, 62% density, 40% wind, 1100 m range.
Flights start from F4 state with `--upscale native --speed 120 --dump-warm 18
--dump-forward --dump-cut TRACE.jsonl`. Travel is 2 m per frame. Use
`--dump N DIR --dump-every K` with the counts below. The sampled green
channel is in displayed 8-bit values. Each window includes gaps, sky and
other trees, and the viewing angle changes. These measurements include
aerial perspective and temporal filtering.

## Tree row

F4 1797856446012, position (1053.7954, 38.7180, -373.0038), yaw 378.9082
degrees, pitch 1.1574 degrees. N = 69 and K = 4. Track the same root IDs
for 136 m. Select initial distances 140 to 240 m, at least ten pieces at
each end, roots approaching by over 102 m with the stem inside the 200 px
margin on the left, right and top. Sample a projected 8 m wide window
from 5 to 12 m above the stem.

The old 8 m check missed a sustained change. Even the 36 roots with
fewer than five source draws of net change lost 12.7 green levels on
average. Disabling GI in the baseline reduced the mean loss over all
71 roots from 14.1 to 7.9. Disabling shadows instead reduced it to 8.5.
Disabling both and removing aerial perspective still left 5.0. These
deltas overlap.

The early candidate with integrated sun lobes and local sky sampling
alone lost 13.4. The fine sky grid resolves occlusion inside crowns.
Coarse cells model gaps between trees. At leaves a half chord supplies
the missing extinction while that grid blends in. The near shadow
lookup also limits the cell offset and avoids stacking a triangle bias
on top. The measured mean loss is 6.8. The largest
mean change over a 32 m window fell from 5.22 to 2.28. Root 8653
still loses 16.0 over the whole flight, down from 24.2. Some individual
windows can still change visibly. This was measured before the distant
terrain edits, inside the range where projected crowns are off.

## Valley

F4 1797848987164, position (1420.5067, 560.6381, 2086.7756), yaw
588.9090 degrees, pitch -25.3133 degrees. The short flight used
N = 129 and K = 8. Use the baseline trace of roots marked `Appear` beyond
1 km, reproject the points 8 m above the roots at each sample and average
8 x 8 pixels. Sample again 6 m to either side. Use the same points across
builds. A new root record at the outer edge carries very little coverage.
As the camera approaches, many individually faded layers can fill the
pixel together well before the corresponding projected crown fades.

For the 406 sites visible 208 m later the mean green loss was 15.5.
Using the measured form pigments and revised voxel lighting gave 11.4.
Pairing the pixel decisions at ground depth gave 6.5. Comparing at root
depth and accounting for projected leaf area in the painted sun term
gave 5.2, with a 5.0 loss on both flanks.

The longer pass covers 576 m with N = 289, K = 16. The 32 m
step statistics use appearances in the first 64 frames. The cumulative
change uses all sites still in frame after each distance. The
first paired build still lost 21.1 over 416 m (476 sites), compared
with 22.9 on the baseline. This motivated a separate fixed-camera
comparison. A reduction in the first 200 m alone could be a shift
along the flight.

For the fixed comparison stop at frame 208 (1705.2794, 381.9135,
2335.1162). Hold the original yaw and pitch. Use 30 stationary frames
at each of 600 and 1100 m forest reach. Measure the same 1156 windows
over the valley. The bright winding line is water. This replay runs without
`--track`. Moving crowns above gravel and rock and adding a sky half
chord still left a nearly unbroken highlight across the valley. The
terrain rejected all crowns on pixels whose ground could not grow a
tree, then applied the reflective water film on top.

The final pass projects the planted cells from the completed disc over
all terrain layers. This allows a tree on the bank to obscure the water
behind it and attenuates the water highlight under the silhouette.
For the 423 windows at horizontal distances of 700 to 800 m, the mean
absolute difference fell from 22.3 to 14.1 between these two trials.

Mean absolute difference in green for the two reach settings

| Build | 8 x 8 px | 40 x 40 px | 120 x 120 px |
| --- | ---: | ---: | ---: |
| Baseline | 19.64 | 15.60 | 12.38 |
| Paired | 13.51 | 10.68 | 8.44 |
| Sky chord and gravel order | 13.81 | 10.84 | 8.06 |
| Planted cells and canopy above water | 10.05 | 7.82 | 5.40 |

Over 416 m, the 476 windows still in frame lost 15.2 on average,
compared with 22.9 on the baseline. The sun, viewing angle, aerial
perspective and foreground occlusion contribute to that change. For
appearances in the first 64 frames the 95th percentile of the absolute
32 m steps fell from 8.15 to 6.87, the 99th from 15.70 to 11.97.
Subtracting the mean of the two flanks gives 7.73 and 7.72 at the
95th percentile. Local contrast changes remain visible.

The projection is still a slope approximation. At grazing angles a
terrain hit can lie behind a different ridge, and a projected silhouette
cannot extend above a skyline. Subpixel stands and projected shadows
continue to use continuous coverage. No draw range increase.
