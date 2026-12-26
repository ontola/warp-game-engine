# Chopper Duo: the gunner's camera is the dear view, 26 December

Commit 0df6c20b, Mancave (RTX 5070 Ti, Windows), headset settings: two eyes
of 1822 x 1962 at native resolution, compact shade, card trees.

In the headset (version 22, 13:39 to 14:02): Hold Fire 87.5 fps on average,
Road Home 86.5, The Pass 83.6, no stutters after loading.

Headless, the computer pilot flying, 700 frames a case, each twice; GPU
p50/p95 in ms, the headset leaves 11.1:

| View | The Pass | Road to the village |
| --- | --- | --- |
| Gunner's camera | 8.7/10.2 | 9.0/10.5 |
| Bare eyes | 7.5/9.1 | 8.0/9.8 |
| Camera, no card trees | 7.85/9.0 | not run |
| Pilot's seat, hovering at the start | 6.7/7.7 | 6.6/7.5 |

No cockpit covers the camera's picture, so nearly every pixel is landscape:
shade takes 5.1 ms against 2.75 from the pilot's seat, every other pass at
most 0.7. Of shade in the camera on The Pass, 2.44 ms is the ground's
material and 2.32 ms the sun shadow; every other step is at most 0.26. The
card trees cost about 0.85 ms in all.
