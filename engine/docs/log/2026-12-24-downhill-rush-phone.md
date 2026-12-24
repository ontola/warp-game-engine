# Downhill Rush on a phone: 45 to 60 fps, 24 December

Xiaomi 15 (Snapdragon 8 Elite, Adreno 830, Android 17, 60 Hz), Android host
from main 90398b99, low tier (`forward_lit`), one player, output 2670x1200,
`bench=1` (20 s per height, medians), charging. The game ran at about 45 fps.

## The GPU, not the CPU

The host's log line said "encode 16 to 18 ms", which looks like CPU time. It
is not: that figure includes waiting for the GPU. The `BENCH` line keeps them
apart: 5 to 7 ms of CPU, 11.2 ms of GPU at 540 lines and 30.0 at 1080, all in
`minimum_geometry`.

`SURFACE_LOW_DETAIL` only cut octaves, so a pixel of ground still paid for
each material's own noise and two searches through nine cells. The low tier
now has its own ground (`dr_blend_low`): all materials share three look-ups
(tens of metres, a hand, a finger) and bare ground gets one layer of stones
from the four nearest cells. Boulders use two look-ups instead of 3D noise.
Desktop is unchanged.

Same phone, same APK with only `surface.wgsl` swapped, one run each, three
minutes of cool-down before the second (battery 41.7 to 43.0 and 40.9 to
41.2 degrees, thermal status 0):

| 3D lines | GPU before | GPU after | Frame before | Frame after |
| --- | --- | --- | --- | --- |
| 540 | 13.4 ms | 3.9 ms | 20.1 ms | 16.7 ms |
| 1080 | 37.2 ms | 6.8 ms | 44.9 ms | 16.6 ms (p95 17.4) |

A cold phone ran the old ground 15 to 20% faster than the table (11.2 and
30.0 ms).

## Resolution climbed while frames were late

Adaptive quality went from 722 up to 1026 lines at 24 to 31 ms a frame. A slow
frame whose GPU work fits the budget was counted as on time, so 24 of them
looked like room to spare. It now counts as neither slow nor calm. Unit test
only; not run on the phone yet.

## Also measured (old ground)

- Five minutes of play: no upward trend in frame time, thermal status 0,
  battery 40.1 to 44.4 degrees. Memory 1548 MB after 30 s, 1198 MB after 5 min.
- Cold start 11.3 s: files 2.1, scripts and init 3.6, renderer 4.4.
- The medium tier (`KERN_FORWARD=0`) is not usable here: 43.7 ms of GPU at 270
  lines, 39 ms of it fixed (shadow raster, skinning), cold start 31.9 s.
- The display stays at 60 Hz for this app, also with `fps=120`.
- The `BENCH` line's `tier` names the graphics level, not the renderer that ran.
