# Water

`terrain_fly --arboretum` enables water optics. In Swiss seed 115, **F7**
jumps to a river and **F8** to a lake. Both shortcuts return to free flight
in the forest layout. Aim at the surface and press **R** to throw a stone.
It follows a ballistic arc. The first intersection with wet ground releases
spray and an expanding wave. A dry bank or an exposed rock stops the stone.
Use `--light water=0` for the simpler glossy surface.
In other scenes use `Lighting::water`, the light setting `water=1`, or
`KERN_WATER=1` for the engine default. The debug menu also provides
**Water optics** under Light.

For a headless view, run `terrain_fly` with these arguments and the
[arboretum assets](vegetation-architecture.md) installed.

```sh
--arboretum --style swiss --seed 115 --at 472,1760,3.8,2.39,-0.16 --upscale native --taa 0 --dump-warm 48 --throw-at 6 --dump 180 river
--arboretum --style swiss --seed 115 --at -772,208,2.3,-0.376,-0.195 --upscale native --taa 0 --dump-warm 48 --throw-at 6 --dump 180 lake
```

## Bed and current

The [terrain field](terrain.md#water-at-every-distance) carves the bed.
`Sample::pos.y` is the surface elevation, `Sample::water` is depth in
metres and `Sample::current` is a horizontal velocity in m/s. Swiss
valleys widen near the elevations of glacial basins. A level bench
extends beyond the wet part so water stays horizontal into the shallows.
Lakes, ponds, ditches and dry ground have zero current.

For flowing water the field differentiates the channel through its bends.
The component of the downhill gradient along its tangent gives the sign
and magnitude of the fall. Speed rises with the square root of the grade,
up to 5.8 m/s, and drops near the banks. This is a local visual model.
It does not route catchment runoff, conserve discharge or simulate floods.

`procedural_terrain.wgsl` stitches velocity with the surface. While ground
slides after a change of detail, its velocity is already the new patch's.
In resolved channels it refines the fall using the water mesh normal.
Only moving corners use negative UVs. Their low 24 bits hold the material
fields, with signed square-root velocity in the high byte of each
component (zero at 191). Wetness uses six bits on those corners. The
other two encode the influence of the rocky river bed. This keeps the
same vertex stride.
The surface shader decodes each corner before interpolation. Portable
rendering decodes the materials and keeps its simple water shading.

## Waves and reflections

The terrain and surface use the same boulder centres and radii from
`river_obstacle.wgsl`. In the rocky channel, the local current defines
the upstream face and the wake. Water rises at the face, accelerates
around the shoulders and sheds alternating crests and broken foam in
the lee. `water_motion.wgsl` also supplies wind waves and swells carried
by the current.

The GPU retains the resting heights of fine wet patches. Before the
views and shadows, a compute pass displaces their vertices from rest
at `Lighting::time`, even when no new terrain loads. Displacement fades
in shallow water and between 0.125 and 0.5 m grid spacing. Shared edges
use the coarser spacing and stitched midpoints. Larger waves still tilt
reflections where the mesh is too coarse to follow their height.

### Object contacts

Call `water::Wakes::disturb(source, point, seconds, energy)` at a water
contact, once for an impact or at successive ticks with a stable source
ID for a trail. Use the surface height at the contact and energy in
0..1. Call `Renderer::set_water_wakes` before drawing the views, with
the interpolated simulation time. Expire old samples and clear on reset.
Upload the empty list too so the last contact disappears. The terrain
and transparent meshes share the same 32-segment input. The wave spreads
from the contact and drifts with the local current. Overlap
uses the strongest response. The stroke fades out in 0.9 seconds.

### Game water

Sideways uses [blended water meshes](rendering.md) over the actual road
and stream bed. The surface grid near a crossing has 20 cells across the
channel and rows every 40 cm. The current runs along connected wet spans,
slows near the banks and accelerates with the square root of the local
drop per metre, up to 5 m/s. The renderer moves vertices and shades smaller
waves with the same current and boulder positions. Wheel contact follows
the simulation's resting water level.

A lake or pond in a game surface can call `warp_water`
([materials.md](materials.md#the-warp_-library)), which runs on every
tier, the phone tier included.

Collateral Damage shades an opaque sea plane. Its surface shader projects swell
along the view ray and uses the same wave slopes, breakers and foam as the
streams. Fine waves fade with the pixel footprint. The plane itself stays
at y = −3.5 m. The game's `harbor` module supplies hull wash, rotor wash
and impacts through [`fx.water`](warp-cli.md). The game surface uses
`water_breaker` for each nearby rock, `water_response` for swell and
contacts, and `water_waves` for finer detail in the full shading path. The
low tier (`forward_surface.wgsl`) has cheap versions of both under the same
names, without contacts, so one surface compiles on every tier.

### Optical detail

`terrain_surface.wgsl` combines wind waves of different lengths. On
rivers it carries short overlapping wave patterns downstream, fading
each out before its coordinates wrap. A long-running scene therefore
does not stretch the pattern indefinitely at a bend. Fast reaches have
rougher reflections and broken patches of foam. Small ripples fade as
their footprint falls below a pixel.

The water surface is part of the terrain mesh. The shader estimates the
submerged bed from the ground material and fine gravel. The eye and sun
rays refract at the surface. Absorption along both paths removes red
first and scattering contributes blue-green light. The packed depth
saturates at 2.55 m. In sunlit shallows the refracted point also drives
moving caustics, which fade with depth and distance. Fresnel reduces
the bed contribution at grazing angles.

[Traced reflections](dynamic-gi.md) use the previous frame, including
the history kept at native resolution with TAA disabled. Give the
renderer warmup frames. A single shot or the first frame after resize
can only show the environment where there is no history. Off-screen
objects and missed rays fall back to the environment.

## Limits

- The terrain optics setting applies to procedural terrain. Games with
  their own water meshes keep their own materials.
- The terrain bed is implicit. Objects below that surface are hidden, and the
  caustics do not detect individual tree shadows.
- The optical coefficients and wind direction are shared between regions.
  Displacement is visual. Collision uses the resting surface. The response
  approximates flow around boulders and supplied contacts. There is no
  automatic scan of arbitrary meshes or feedback force on objects.
