# Downhill Rush at 4K: what helps and what does not, 25 December

Mancave (RTX 5070 Ti, Windows 11, Vulkan), 3840x2160 native, one shared view,
600 frames after 240 of warmup, readback left out. GPU ms a frame, first pass
start to last pass end. Target 8.33.

## A road in every game

The surface kernel compiled every kind of material for every game, also those
no material of the scene has. When Sideways' road got loose stones (#208),
Downhill Rush's surface pass went from 2.90 to 3.26 ms in autumn without one
road pixel. `FEATURE_ROAD`, `FEATURE_BARK` and `FEATURE_TRIPLANAR` now leave
those paths out where no material needs them. One build (aab8e804), the paths
compiled in with `KERN_SHADE_FEATURES=+road,+bark,+triplanar` against without,
order in, out, out, in; repeats within 0.01 ms:

| Landscape | compiled in | left out | surface pass |
| --- | ---: | ---: | --- |
| autumn | 10.51 | 10.13 | 3.26 to 2.88 |
| alpine | 9.55 | 9.17 | 3.10 to 2.72 |
| forest | 10.47 | 10.09 | 3.34 to 2.97 |

How the 0.38 ms divides over the three paths was not measured.

## Switches tried

At 2ec3fda8, against the base run directly before and after, median of the
frame by frame difference (autumn, alpine, forest):

| Switch | Difference | |
| --- | --- | --- |
| `KERN_HALF_AO=1` | -0.58, -0.51, -0.54 | on by default since #211 |
| `KERN_SHADOW_REACH=96` | shadow raster +0.24, +0.20, +0.24 | sharper shadows, but the same trees fill more texels |
| `KERN_SPLIT_GAME_SURFACE=1` | -0.12, -0.02, -0.08 | not turned on: small, and for every game |

The totals of the shadow reach run say nothing: the shade passes changed speed
by themselves during it.

## Where the rest goes

`warp costs`, one standing forest scene, 8.58 ms: material and textures
2.47, of which the game's own ground is most; ambient occlusion and contact 0.85
(before half resolution); shadow raster 0.55; sun shadow lookup 0.55; tone
mapping 0.38; motion vectors 0.35; fog 0.33. In a race the shadow raster is 0.9
to 1.4.

## The ground: count the noise look-ups

Variants of `games/downhill-rush/surface.wgsl` on build aab8e804, surface pass
in ms, mean of two runs (one for the flat ones):

| Variant | autumn | alpine |
| --- | ---: | ---: |
| as it was | 2.88 | 2.73 |
| rock and ice compiled once instead of three and two times | 2.90 | 2.75 |
| the same with six noise octaves fewer in broad patches | 2.73 | 2.57 |
| water drawn flat | 2.87 | 2.72 |
| ground drawn flat | 1.08 | 1.06 |

The ground's look costs 1.7 to 1.8 ms. Copies of a function cost nothing here,
look-ups do: roughly 0.025 ms each. The game now has the shorter patches
without the restructuring, and also fewer octaves in the soil, the edges
between materials, rock grain, snow and litter. Pictures of four landscapes
differ by 0.9 to 1.6 of 255 on average, and side by side I see no change. The
final version was not timed.
