# Lighting without TAA in rooms and the jungle, 22 December 2026

Mancave, Windows, RTX 5070 Ti, Vulkan, optimized dev build, one headless
view, native resolution, no TAA or upscaler. Room baseline `7d14dfa2`
with only the measurement harness added for the pulse and GPU timings.
The lighting change `e60a69d0` follows the integration of `7fe95df5` in `8e20addb`.

## What changed

The fog and moving lamp bounce each kept 90% history even with TAA
off. That kept the beam visible after switch-off. The spatial path
interleaves samples across neighbouring pixels and fog columns in the
current frame. The first attempt showed bands just under the moving
pendant. Subdividing only the lamp's nearby segments resolved those.
Sun shafts through a narrow opening needed extra depth samples too.

The costliest work in these rooms was shading four displaced probe
lookups per pixel and marching fog along reflection cube rays.
With gradients, the native path can directly evaluate the eight probes
once. The prefiltered cube uses six fog steps per ray. This trades detail
in glossy reflections for speed. Screen-space reflections still have
their own history and cube captures can take several frames to refresh.

## Rooms

Use the `app` example `interior_rooms` with `ROOMS_LIGHT=taa=0`,
`ROOMS_HOLD_T=1.0` and
`--at -6.5,1.65,-13.5 --yaw 1.5708 --pitch -0.05 --off 0,1,2,3 --flashlight --fog`.
The GPU interval comes from `--bench 120 --size WxH`, 120 samples after
30 warmup frames, excluding CPU bake, startup and readback.

| Output | Before median / p95 (ms) | Spatial median / p95 (ms) |
|---|---:|---:|
| 1920×1080 | 22.065 / 22.213 | 9.182 / 9.354 |
| 3840×2160 | 51.064 / 51.310 | 18.483 / 20.698 |

At 1080p the median main shade pass fell from 8.644 to 1.964 ms
and probe capture shade from 7.431 to 2.942 ms. Fog injection went
from 0.722 to 0.752 ms. With only one sun test in the native room
volume, the median frame took 9.088 ms but the light through the door
in `r1_fog_door` showed bands.

At 1280×720 with the camera and pendant still, `--frames 180 --flicker 12`
measured absolute changes of display luma between consecutive frames.
The three shots are the flashlight in room 4, the pendant at
`--at -2.5,1.65,-5.0 --yaw -0.79 --pitch 0.05 --fog` and the flashlight
on the white block in room 3 at
`--at 0,1.65,-11.9 --yaw 0 --pitch -0.17 --off 0,1,2,3 --flashlight`.

| Scene | Before mean / p99 | Spatial mean / p99 |
|---|---:|---:|
| Flashlight, fog | 0.455 / 6.07 | 0.028 / 0.93 |
| Pendant, fog | 0.284 / 3.21 | 0.008 / 0.21 |
| White block | 0.104 / 1.00 | 0.054 / 1.00 |

Mean image luminance changed by less than 0.15 steps in each shot.
These numbers measure still-frame noise. A separate 240-frame clip
shows the swinging lamp as the camera turns and returns.

The fixed-EV 5 pulse measures mean display luma on a 0–255 scale in
the rectangle (600,350) to (900,620), excluding the glossy floor and
boxes. The serial GPU test checks both changes against 5% of the range.

| Frame | Before | Spatial |
|---|---:|---:|
| 47 on | 163.11 | 163.18 |
| 48 first off | 98.16 | 0.00 |
| 95 off | 0.21 | 0.00 |
| 96 first on | 141.79 | 163.17 |
| 127 on | 162.57 | 163.18 |

## Closed jungle

Same main plus jungle source before tuning, then with the spatial changes
and bounded canopy allocation. `KERN_VEGETATION_QUALITY=high`,
`terrain_fly --seed 1 --style jungle --grown --no-hud --at 0,0,1.7,0,0.05 --stationary --size 1280x720 --fly 220 --fly-yaws 4.71 --upscale native --taa 0 --wind 0`.
The camera is stationary while pages stream. Of 219 GPU intervals, the
119 after the first 100 had median/p95 13.47/14.82 ms before and
13.63/16.10 ms after. These are single runs on a shared machine.
The spatial edge filter raised tonemap from 0.015 to 0.029 ms. Fog
injection went from 0.104 to 0.085 ms. Live sun bounce took 0.012 ms
in both. The subsequent doorway refinement applies to room fog only.
Mean display luma went from 44.77 to 54.83 with the extra adaptation
and cool mist. This dense view still exceeds 8.33 ms. The reduced storage fallback
has not been timed on a lower-tier GPU.
