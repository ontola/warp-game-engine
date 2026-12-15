# Woodland growth and shared foliage, 15 December 2026

Mancave, Windows, release build based on `c93459fb`. The comparison
uses the current Sideways executable in both tree modes. Each shot starts
from a fresh process with `SIDEWAYS_TREE_SPECIES` set to `reference` or
`cards`. Both files have byte-identical shot metadata, including the cars,
camera, clear weather, lighting and simulation tick 399.

```sh
sideways shot OUT.png --seed 4242 --km 1 --at 150 --frames 400 --views 1 --size 1920x1080 --taa 24 --weather clear --wind 0.3 --wind-time 4
```

This is one native 1920 x 1080 view with 24 TAA frames. Reference uses
three authored evergreens. The mixed species in the new forest make
individual stems more distinct, but the roadside canopy is still denser.
The first pine on the left had needles almost down to the verge in our
initial bake. Growing the six pines around age 36 instead of 22, then
fitting the same 10.95 m height, exposed more trunk without moving roots.
Spruces retain a low skirt. Close to the camera some needle groups still
look soft, especially across a branch seen edge-on.

## Budgets

The two arrangements of 15 trees use all 18 conifer and birch forms
between them. Street beds and slopes cover the six oak forms. Each
species uses a single atlas per quality level. Triangle counts are per
placed group including its ground plants or planter where applicable.

| Warp Theft Auto | Standard | Phone |
| --- | ---: | ---: |
| Either stand | 14,174 | 1,679 |
| Trail | 3,022 | 448 |
| Street oak | 1,838 | 228 |
| Hillside oak | 1,800 | 190 |

Total tree asset sizes in bytes, excluding shrub beds, compared with
the base commit. Each row for the racing games describes one copy.

| Bundle | Base | Six forms |
| --- | ---: | ---: |
| City, standard | 7,935,651 | 8,802,307 |
| City, phone | 2,577,907 | 3,044,853 |
| Racing, standard | 7,892,824 | 8,550,544 |
| Racing, phone | 2,554,108 | 2,823,244 |

The shared rebuild check reproduced all three games' files byte for byte.
The [city route](../../../games/warp-theft-auto/scripts/vegetation.json)
used one seat, seed 1948 and ten 1600 x 900 views with 24 frames
per stop. Both desktop and native `WARP_PHONE=1` completed 630 ticks
without game errors at the same ten capture ticks. The final trees
passed the placement, wind selection and triangle checks under both
presets. The phone preset was exercised on Windows. These checks do
not measure frame rates on mobile hardware.
