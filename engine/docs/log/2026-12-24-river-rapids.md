# River rocks and contact waves, 24 December 2026

Compared `307f4baf` with `502fb0bd` on Mancave (Windows, Ryzen 9 5900X,
RTX 5070 Ti, Vulkan, optimized dev build). The Swiss arboretum ran headless
with seed 115 at 1600 × 900 native, TAA off. Each view warmed up for 48 ticks
before recording 180 ticks at 60 Hz. Kept every second frame, 90 images per
view at 30 fps. The GPU was shared with other sessions. No timing claims.

## Observations

- At the F7 rapids the first version produced broad, almost continuous
  white collars around the rocks. Breaking up the foam with two smaller
  advected patterns gave the wake visible gaps. The same boulder hash
  feeds both the channel and the displacement pass. The channel mask
  prevents an adjacent stream from picking up the same rocks' turbulence.
- A throw on tick 6 of the recording gives a moving ring and droplets.
  The lake view uses a steeper downward pitch than F8 to bring the
  impact closer. Dry rock hits produce no water disturbance.
- The surface returns to rest when optics are switched off. Repeating
  a time sample after moving the clock gives identical heights. This
  uses the retained rest heights, about 7.8 MiB for 24,576 terrain slots.

## Checks

Measured pattern motion with the [Swiss water probe](2026-12-24-swiss-water.md).
Rectified a narrow strip along the view axis to a 1 cm grid and averaged
normalized image correlation over 23 adjacent frame pairs per view.
Both river views face upstream. This measures the motion of the visible
pattern including reflections and foam, rather than a particle speed.

| Camera (`--at`) | Strip centre | Towards camera per 1/30 s |
| --- | ---: | ---: |
| `472,1760,3.8,2.39,-0.16` | 6.6 m | 12 cm |
| `2352,2496,2.8,-0.02,-0.19` | 7.4 m | 5 cm |
| `-772,208,2.3,-0.376,-0.195` | 9 m | 0 cm |

- 22 terrain flight tests, 37 focused render tests and 34 additional
  shader, portable limit, material map and world constraint tests passed.
- Four GPU tests passed. The terrain, world constraint and forest tests
  compare the CPU and GPU fields. The water mesh test checks time changes,
  an impact, propagation to a point 0.5 m away, expiry, a stitched edge
  and restoring rest heights without rebuilding the patches.
- The Swiss 115 stream dump at 1280 × 720 reported 0 differences out of
  253,624 interior vertices at the probe's height, rock and slope tolerances.
- The Windows launcher prepared a fresh dev build and validated 24 forms
  and 257 meshes against the saved pine view.

The moving surface affects presentation only. Contacts use the still
waterline. Off-screen reflections still fall back to the environment.
