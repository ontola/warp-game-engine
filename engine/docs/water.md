# Terrain water

`terrain_fly --arboretum` enables water optics. In Swiss seed 115, **F7**
jumps to a river and **F8** to a lake. Both shortcuts return to free flight
in the forest layout. Use `--light water=0` for the simpler glossy surface.
In other scenes use `Lighting::water`, the light setting `water=1`, or
`KERN_WATER=1` for the engine default. The debug menu also provides
**Water optics** under Light.

For a headless view, run `terrain_fly` with these arguments and the
[arboretum assets](vegetation-architecture.md) installed.

```sh
--arboretum --style swiss --seed 115 --at 472,1760,3.8,2.39,-0.16 --upscale native --taa 0 --dump-warm 40 --dump 60 river
--arboretum --style swiss --seed 115 --at -772,208,2.3,-0.376,-0.095 --upscale native --taa 0 --dump-warm 40 --dump 60 lake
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

`procedural_terrain.wgsl` morphs and stitches velocity with the surface.
In resolved channels it refines the fall using the water mesh normal.
Only moving corners use negative UVs. Their low 24 bits hold the original
material fields, with signed square-root velocity in the high byte of
each component (zero at 191). This keeps the same vertex stride.
The surface shader decodes each corner before interpolation. Portable
rendering decodes the materials and keeps its simple water shading.

## Waves and reflections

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

- This applies to procedural terrain. Games with their own water meshes
  keep their own materials.
- The bed is implicit. Objects below the surface are hidden, and the
  caustics do not detect individual tree shadows.
- The optical coefficients and wind direction are shared between regions.
  Ripples change the shading. They do not displace collision geometry.
