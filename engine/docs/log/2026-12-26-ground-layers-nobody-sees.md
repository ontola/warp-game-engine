# Ground layers nobody sees, 26 December

Corrects the split in
[the gunner's camera](2026-12-26-chopper-duo-gunner-camera.md): the sun
shadow does not cost as much as the ground.

## The probe was wrong

The step that stops the compact shade after the material (`SHADE_PROBE` 8)
wrote the colour but not the normal. The compiler then dropped everything that
only made the normal, and the next step, the sun shadow, was charged for it.
The probe now uses the normal too.

Measured again with a probe per layer: version 22 (0df6c20b), Mancave (RTX
5070 Ti), headless, two eyes of 1822 x 1962 at native resolution, 6,000
frames, two runs. Mean ms for both eyes, within 0.1 (The Pass) and 0.2
(village):

| Step | The Pass | Village |
| --- | --- | --- |
| Far forest and its sun | 0.84 | 0.93 |
| Grass, moor, soil | 0.69 | 0.44 |
| Bedrock | 0.69 | 0.41 |
| Relief finer than the mesh | 0.52 | 0.19 |
| Rock edge, stands | 0.36 | 0.20 |
| Road | 0.31 | 0.32 |
| Loose stone | 0.27 | 0.15 |
| Everything else in the ground | 0.82 | 0.26 |
| **Ground in all** | **4.5** | **2.9** |
| Sun shadow | 0.85 | about 0.2 |
| Whole shade pass | 5.85 | 4.2 |

## What changed

In `field_surface`, for every game with this terrain:

- Grass, moor and soil are not made under solid rock or a full layer of loose
  stone, nor loose stone under solid rock. The result is the same.
- A bump map is not read once a pixel spans a quarter of its repeat; it fades
  from an eighth. Its mip levels average to flat ground there.
- Moss on rock is read only where there is moss.
- The fine relief stops before its first noise when no band lies between the
  mesh and the pixel. The result is the same.
- A layer on a steep face no longer reads the flat mapping it replaces.

Software renderer, before against after: the village through the gunner's
camera from 120 m, and The Pass from the front seat (two eyes of 900 x 900),
plus four cockpit views at 1280 x 720. The mean difference is 0.003 to 0.018
of 255, and 99% of the values differ by at most 1.

On the RTX, 3029c950 against f1f82a03, gunner's camera, headless, 1822 x 1962
an eye, four runs of 1,800 frames each in turn, ms:

| View | Frame p50 | Frame p95 | Shade, mean |
| --- | --- | --- | --- |
| The Pass, widest | 9.32 to 9.19 | 11.06 to 11.00 | 5.54 to 5.20 |
| Road to the village | 9.27 to 8.65 | 10.46 to 10.01 | 5.28 to 4.76 |
| The Pass, zoomed x2 | 6.54 to 6.53 | 7.38 to 7.42 | 3.75 to 3.75 |

Shade gains well beyond the spread between equal runs (0.04). On The Pass the
frame gains no more than that spread, and its slowest frames stay at the
11.1 ms limit. In stills of those three views 99.9% of the values differ by at
most 1 of 255, the largest by 8. Not yet looked at in motion.

Tried and taken out again: leaving out the samples of the hexagon tiling and
the three-plane mapping that weigh under 2 to 3%. The pictures were equal, but
shade rose by 0.33 ms on the road to the village and by 0.16 above the city
(two runs of 1,800 frames each). Why the skipped reads cost more than they
save is not known.

## Version 24 cost the processor more than version 22

On Mancave the game took 0.5 to 0.6 ms more CPU a frame in Hold Fire and Road
Home (p50 5.6 to 6.1 and 6.3 to 6.9 ms, 700 frames, two runs). In Road Home
the escort asked for the exact height of the land under every parked vehicle,
every tick; 40 m from the aircraft and further no height is remembered. A
vehicle that hasn't moved now stays where it was.

Road Home without a picture, seed 1, 88 seconds of play in the cloud
container, per tick: version 22 1.2 ms, version 24 2.4 ms, now 0.8 ms. The
state after each of the first 60 seconds is the same as before. Why Hold Fire
costs more is not explained yet.
