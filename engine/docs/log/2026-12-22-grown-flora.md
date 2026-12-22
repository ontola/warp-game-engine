# Grown floras and the closed jungle, 22 December

Follow-up to [Jungle floor and lianas](2026-12-22-jungle-floor-and-lianas.md),
same branch, machine and views (Mancave, RTX 5070 Ti, 2560x1440, seed 1).
The jungle's species list, placement and cooking lived in the terrain_fly
example. They are now engine data any game can use (`render::grown_flora`,
`Flora::grown`, `Lands::grown_rules`, Luau `plants.*`).

## Why the jungle was mostly clearing

The previous entry said the litter could not follow the forest stands because
the grown forest does not feed the stand field. That was wrong: both read
`forest_field::site`. The jungle style had `forest_slopes` 1, which keeps
forest off gentle ground, so most of the jungle was pasture with loose trees,
and the litter was right to be absent there. `Style::forest_cover` closes the
canopy in that shared function. The litter follows the stands again and the
moor layer is back to 0.1.

With closed stands and `tree_density` 1.0 the GPU forest ran out of branch
owner ids (`GPU branch owners exceed virtual ID encoding`, 2^19). The jungle
uses 0.6, about 90 canopy trees a hectare, which is also the density the far
forest paints.

## Flaws found close up

- Every bark was the pine's: black cracks on grey plates, on palms and kapoks
  too. `Look::bark` adds smooth and ringed bark.
- A dark ring near the foot of thick trunks: the lower root-flare ring ended
  7 % wider than the ring it stands on, a ledge. `flare` now computes both.
- Lianas ended 0.2 to 1.7 m above the ground. They now root 1 to 2 m below.
- Banana leaves were diamonds growing from single points on the rib.
  `Look::joined` makes them strips that share edges, at the same triangles.
- In Luau, brushes were cached by six of the look's fields, so two looks that
  differed only in leaf, flat, pinnate or twigs got the same brush. The key is
  now the whole look.

## Cost

GPU ms and median frame ms, second half of each run, both builds run back to
back on an otherwise idle GPU. High is four directions, the rest two, so rows
compare across and not down. The open jungle is the previous entry's build.

| quality | open, GPU | closed, GPU | open, frame | closed, frame |
|---|---|---|---|---|
| high | 15.8 | 21.1 | 27.7 | 32.5 |
| medium | 14.5 | 19.3 | 23.7 | 30.3 |
| low | 12.7 | 17.7 | 21.8 | 28.8 |

The largest single addition is the sun's voxel clipmap (`voxel sun clipmap
splat raster`, 1.5 to 2.0 ms). From 60 m up, high takes 27.5 ms of GPU. The
temperate biome with its grown flora takes 15.8 ms on the ground.

## Open

- `--profile low` draws clouds over trees and bare sand for ground. The
  previous build does the same, and so does swiss with recipe trees, so its
  times (10.2 ms closed, 10.0 open) say little about a correct picture.
- Bare crowns show among the canopy, from the ground and from above.
- A banana leaf's end is cut off square.
