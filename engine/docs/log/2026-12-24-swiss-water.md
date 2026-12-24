# Swiss river currents and lake basins, 24 December 2026

Compared `10006ee7` with `5333d420` on Mancave (Windows, Ryzen 9 5900X,
RTX 5070 Ti, Vulkan, optimized dev build). The arboretum ran headless
in Swiss seed 115, native resolution, TAA off, HUD hidden. No timing
claim on a shared machine.

## Views

| View | `--at` camera | Local grade | Field velocity |
| --- | --- | ---: | ---: |
| F7 river | `472,1760,3.8,2.39,-0.16` | 26.8% | 3.84 m/s |
| Gentler reach | `2352,2496,2.8,-0.02,-0.19` | 7.9% | 2.04 m/s |
| F8 lake | `-772,208,2.3,-0.376,-0.095` | level | 0 m/s |

Grade here is the drop over one metre centred at the camera's ground
position along the field velocity. Both river views look upstream.
The lake surface is at 112 m and the bed under the camera is 4.15 m
lower. The centre of the basin stays level on a 210 × 110 m test area
with sampling cuts from 0 to 32 m.

## Iterations

At 1920 × 1080 the two original river views showed nearly straight,
even banks and no downstream cues. The first moving version varied the
banks and exposed stone caps. Its foam read as round islands. Increasing
the amount of foam on contours produced conspicuous closed outlines.
The final shader samples across overlapping time windows and stretches
the fine foam along the local current. Wind ripples remain on still water.

## Checks

- 33 focused render tests including terrain selection, shorelines, grade,
  projected forest and shader specialization. 20 terrain flight tests
  including both shortcuts. Three GPU comparisons for terrain, world
  constraints and forest. The terrain check compares the Swiss field at
  4,096 positions at each of two cuts, including both velocity components.
- The Swiss 115 stream dump at 1280 × 720 reported 0 differences
  out of 253,624 interior vertices with the probe’s height, rock and
  slope tolerances. The 5,176 patches fit without overflow.
- The existing desktop pine capture validated with 24 forms and 255 meshes.
- The 1600 × 900 clips use the same water code at `1fbd4e86`, before
  rebasing onto the character shading change. They use 48 warmup
  frames, then 180 ticks at 60 Hz with every second frame saved. Each
  three-second clip contains 90 frames. For a motion check, project
  a 1 cm grid onto the water at 6.6 m, 7.4 m and 9 m along the three
  camera axes respectively. Average normalized image correlation over
  23 adjacent frame pairs per view. Downstream displacement at the peak
  is 13 cm for the rapids, 4 cm for the gentler reach, and 0 cm for the
  lake. These are pattern displacements. Reflections, wind and foam
  breakup all affect the peak, especially in the gentler reach.

The currents are visual estimates. There is no global drainage simulation.
Objects below water remain hidden. Reflections outside the screen fall
back to the environment.
