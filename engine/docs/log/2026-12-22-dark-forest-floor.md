# A dark forest floor, 22 December

Joep, on the jungle after the [leaf light](2026-12-22-leaf-light.md) work: the
light is still odd, it should be darker low down, what is Warp missing? Same
scene, card and command as that log.

## Causes

Found by drawing the stored sky light per pixel in steps of one stop, and by
switching haze and automatic exposure off one at a time.

1. **Haze lit as in the open.** Aerial perspective lit the air between the
   trunks with the full sun and sky. Under a canopy that is far brighter than
   anything around it, and it lay as a grey veil over the whole picture. Each
   step of the first kilometre now reads the canopy's stored sky light, the
   same cache the leaves use (`canopy_air_light` in `sky_volume.wgsl`).
2. **Exposure followed the shade in full.** Any light level came out equally
   bright. `AutoExposure::adaptation` is the share the eye follows below
   daylight (EV 14). The default is 1, so games do not change; the jungle in
   `terrain_fly` uses 0.8.
3. **Shade stopped adding up at 2 %.** `foliage()` ended its ray there, so under
   a closed canopy low plants shaded neither each other nor the ground. It now
   goes on to 0.05 %.
4. **No ambient occlusion on leaves in deep shade.** It was scaled by the sky
   light, because a needle spray already absorbs inside itself. A broad leaf
   does not, so it now gets it in full.

## Result

The grey veil is gone, trunks and plants separate by depth, and the floor is
darker than the crowns. Mean image change at one view each, together with the
leaf light work: swiss at most 1.1 %, temperate at most 1.7 % per channel.

Speed, before and after in turns, two runs each of 160 frames in two directions
(GPU ms, median). "Before" already has the leaf veins. Other work ran on the
PC during some of them, which is where the slow runs come from:

| quality | before | after |
| --- | --- | --- |
| high | 21.8, 23.9 | 23.2, 21.8 |
| medium | 19.5, 26.9 | 20.2, 19.4 |
| low | 18.0, 18.9 | 19.9, 17.8 |

The passes that changed cost the same in the quiet runs: `sky volume` 0.21 ms
everywhere, `shade` 1.3 to 1.4 ms, `shade terrain` 1.15 ms. The camera stood
still, so refilling the canopy's sky cache while moving was not measured. The
veins cost nothing measurable either (high: 21.8 and 21.7 without, 21.7 and
21.8 with).

## Sun shafts

Froxel fog already lit air by the sun through its shadow maps, but only indoor
scenes used it. For the jungle it needed four things:

- its ambient light took the open sky at any depth; it now takes the canopy's
  stored share
- `FogBounds::Forest`: damp air under the canopy, none above it
- foliage drawn as voxels ignored the fog, which cut dark patches into it
- `FroxelFog::ambient`. With all its ambient light the air became an even grey
  that hid the shafts. The forest preset keeps 0.15 of it. That is a choice of
  look: real mist does glow like that.

Density is 0.005 per metre. At 0.008 and 0.012 the large gaps turned white.

Speed, without and with shafts in turns, two runs each (GPU ms, median):

| quality | without | with |
| --- | --- | --- |
| high | 23.1, 21.3 | 21.8, 21.5 |
| medium | 19.7, 18.5 | 18.8, 18.9 |
| low | 18.9, 16.8 | 17.5, 16.4 |
| high, moving 6 m/s | 20.5, 20.6 | 20.7, 20.6 |

The fog itself takes 0.12 ms. Moving, the canopy's sky cache takes 0.06 ms.

## What sunlight does to its surroundings

A sun fleck lit nothing around it, see
[sunlit spots](../dynamic-gi.md#light-from-sunlit-spots-lightingsun_bounce).
The first version lit the ground beside a fleck orange: ground cannot light
other level ground, so light from ground and from leaves are now kept apart.

Broad leaves had the roughness of a needle spray (0.8) and never shone. They now
have 0.45. At first whole leaves turned grey: the canopy's cache holds a mean and
a gradient, so a leaf that mirrors the horizon got the mean sky where there is
only forest. `leaf_mirror_sky` lengthens the path through the canopy with the
ray's slant, over the width of the reflection, and adds light from a clearing to
one side. Leaves now shine near openings and stay green deep in the forest.

A Swiss and a default landscape did not change (mean difference below 0.01 of
255).

Speed, without and with the light from sunlit spots in turns, two runs each (GPU
ms, median), both with shafts and shine:

| quality | without | with |
| --- | --- | --- |
| high | 21.1, 20.9 | 21.2, 21.2 |
| medium | 18.3, 18.7 | 19.1, 19.1 |
| low | 16.0, 15.9 | 16.2, 16.2 |
| high, moving 6 m/s | 21.6, 21.3 | 22.0, 21.5 |

So 0.2 to 0.6 ms in the total. The `sun bounce` timer itself reads 0.01 ms, too
little for what the pass does; do not trust it. The shine was not measured
apart. `shade` with it (0.9 to 1.1 ms) is no slower than before it.

## Open

- 0.8 is chosen by eye against photographs of forest interiors, not measured.
